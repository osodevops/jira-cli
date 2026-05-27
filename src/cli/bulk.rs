use crate::api::pagination::SearchOptions;
use crate::api::{endpoints, JiraClient};
use crate::auth::resolve_auth;
use crate::cache::{CacheNamespace, CacheStore};
use crate::cli::common::{body_from_args, confirm_or_abort, parse_jsonish_set};
use crate::cli::issue::expand_jql_macros;
use crate::cli::GlobalArgs;
use crate::config::AppConfig;
use crate::error::{JiraCliError, Result};
use crate::output::{print_value, ResponseMeta};
use clap::{Args, Subcommand, ValueEnum};
use serde_json::{json, Map, Value};
use std::collections::BTreeSet;
use std::path::PathBuf;
use std::sync::Arc;
use tokio::sync::Semaphore;

#[derive(Debug, Clone, Subcommand)]
pub enum BulkCommands {
    /// Transition many issues
    Transition(BulkTransitionArgs),
    /// Edit fields on many issues
    Edit(BulkEditArgs),
    /// Assign or unassign many issues
    Assign(BulkAssignArgs),
    /// Add the same comment to many issues
    Comment(BulkCommentArgs),
    /// Link many issues to one target issue
    Link(BulkLinkArgs),
    /// Delete many issues
    Delete(BulkDeleteArgs),
}

#[derive(Debug, Clone, Args)]
pub struct BulkInputArgs {
    pub issues: Vec<String>,
    #[arg(long)]
    pub keys: Option<String>,
    #[arg(long)]
    pub file: Option<PathBuf>,
    #[arg(long)]
    pub jsonl: Option<PathBuf>,
    #[arg(long)]
    pub jql: Option<String>,
}

#[derive(Debug, Clone, Args)]
pub struct BulkRunArgs {
    #[arg(long)]
    pub concurrency: Option<usize>,
    #[arg(long)]
    pub stop_on_error: bool,
    #[arg(long)]
    pub progress_jsonl: bool,
}

#[derive(Debug, Clone, Args)]
pub struct BulkTransitionArgs {
    #[command(flatten)]
    pub input: BulkInputArgs,
    #[command(flatten)]
    pub run: BulkRunArgs,
    #[arg(long)]
    pub to: String,
    #[arg(long)]
    pub resolution: Option<String>,
    #[arg(long)]
    pub comment: Option<String>,
    #[arg(long)]
    pub comment_file: Option<PathBuf>,
}

#[derive(Debug, Clone, Args)]
pub struct BulkEditArgs {
    #[command(flatten)]
    pub input: BulkInputArgs,
    #[command(flatten)]
    pub run: BulkRunArgs,
    #[arg(long = "set")]
    pub set_fields: Vec<String>,
}

#[derive(Debug, Clone, Args)]
pub struct BulkAssignArgs {
    #[command(flatten)]
    pub input: BulkInputArgs,
    #[command(flatten)]
    pub run: BulkRunArgs,
    #[arg(long)]
    pub account_id: Option<String>,
    #[arg(long)]
    pub unassign: bool,
}

#[derive(Debug, Clone, Args)]
pub struct BulkCommentArgs {
    #[command(flatten)]
    pub input: BulkInputArgs,
    #[command(flatten)]
    pub run: BulkRunArgs,
    #[arg(long)]
    pub body: Option<String>,
    #[arg(long)]
    pub body_file: Option<PathBuf>,
}

#[derive(Debug, Clone, Args)]
pub struct BulkLinkArgs {
    #[command(flatten)]
    pub input: BulkInputArgs,
    #[command(flatten)]
    pub run: BulkRunArgs,
    #[arg(long = "type")]
    pub link_type: String,
    #[arg(long)]
    pub to: String,
    #[arg(long, value_enum, default_value_t = LinkDirection::Outward)]
    pub direction: LinkDirection,
}

#[derive(Debug, Clone, Args)]
pub struct BulkDeleteArgs {
    #[command(flatten)]
    pub input: BulkInputArgs,
    #[command(flatten)]
    pub run: BulkRunArgs,
    #[arg(long)]
    pub delete_subtasks: bool,
    #[arg(long)]
    pub yes: bool,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum LinkDirection {
    Inward,
    Outward,
}

#[derive(Debug, Clone)]
enum BulkOperation {
    Transition {
        to: String,
        resolution: Option<String>,
        comment: Option<String>,
    },
    Edit {
        fields: Value,
    },
    Assign {
        account_id: Option<String>,
    },
    Comment {
        body: Value,
    },
    Link {
        link_type: String,
        to: String,
        direction: LinkDirection,
    },
    Delete {
        delete_subtasks: bool,
    },
}

pub async fn execute(command: BulkCommands, global: &GlobalArgs) -> Result<()> {
    match command {
        BulkCommands::Transition(args) => transition(args, global).await,
        BulkCommands::Edit(args) => edit(args, global).await,
        BulkCommands::Assign(args) => assign(args, global).await,
        BulkCommands::Comment(args) => comment(args, global).await,
        BulkCommands::Link(args) => link(args, global).await,
        BulkCommands::Delete(args) => delete(args, global).await,
    }
}

async fn transition(args: BulkTransitionArgs, global: &GlobalArgs) -> Result<()> {
    let comment = body_from_args(args.comment, args.comment_file, global.no_input, "comment")?;
    run_bulk(
        "transition",
        args.input,
        args.run,
        BulkOperation::Transition {
            to: args.to,
            resolution: args.resolution,
            comment,
        },
        global,
    )
    .await
}

async fn edit(args: BulkEditArgs, global: &GlobalArgs) -> Result<()> {
    if args.set_fields.is_empty() {
        return Err(JiraCliError::validation(
            "bulk edit requires at least one --set field=value",
        ));
    }
    let fields = resolve_set_fields(&args.set_fields, global)?;
    run_bulk(
        "edit",
        args.input,
        args.run,
        BulkOperation::Edit { fields },
        global,
    )
    .await
}

async fn assign(args: BulkAssignArgs, global: &GlobalArgs) -> Result<()> {
    if args.account_id.is_some() && args.unassign {
        return Err(JiraCliError::validation(
            "use either --account-id or --unassign, not both",
        ));
    }
    let account_id = if args.unassign {
        None
    } else {
        Some(args.account_id.ok_or_else(|| {
            JiraCliError::validation("bulk assign requires --account-id or --unassign")
        })?)
    };
    run_bulk(
        "assign",
        args.input,
        args.run,
        BulkOperation::Assign { account_id },
        global,
    )
    .await
}

async fn comment(args: BulkCommentArgs, global: &GlobalArgs) -> Result<()> {
    let body = body_from_args(args.body, args.body_file, global.no_input, "body")?
        .ok_or_else(|| JiraCliError::validation("bulk comment requires --body or --body-file"))?;
    run_bulk(
        "comment",
        args.input,
        args.run,
        BulkOperation::Comment {
            body: crate::adf::from_markdown(&body),
        },
        global,
    )
    .await
}

async fn link(args: BulkLinkArgs, global: &GlobalArgs) -> Result<()> {
    run_bulk(
        "link",
        args.input,
        args.run,
        BulkOperation::Link {
            link_type: args.link_type,
            to: args.to,
            direction: args.direction,
        },
        global,
    )
    .await
}

async fn delete(args: BulkDeleteArgs, global: &GlobalArgs) -> Result<()> {
    if !global.dry_run {
        confirm_or_abort("Delete issues in bulk", args.yes, global.no_input)?;
    }
    run_bulk(
        "delete",
        args.input,
        args.run,
        BulkOperation::Delete {
            delete_subtasks: args.delete_subtasks,
        },
        global,
    )
    .await
}

async fn run_bulk(
    operation_name: &'static str,
    input: BulkInputArgs,
    run: BulkRunArgs,
    operation: BulkOperation,
    global: &GlobalArgs,
) -> Result<()> {
    let config = AppConfig::load(global.config_path.as_deref())?;
    let auth = resolve_auth(global)?;
    let client = JiraClient::new_with_options(auth, global.debug_curl, global.retry_max)?;
    let issue_keys = collect_issue_keys(input, &client, global).await?;
    let concurrency = run
        .concurrency
        .unwrap_or(config.config_file.bulk.concurrency)
        .max(1);
    let continue_on_error = !run.stop_on_error && config.config_file.bulk.continue_on_error;

    if global.dry_run {
        return print_value(
            &json!({
                "operation": operation_name,
                "dry_run": true,
                "issue_count": issue_keys.len(),
                "issues": issue_keys,
                "concurrency": concurrency,
                "requests": issue_keys.iter().map(|key| planned_request(key, &operation)).collect::<Vec<_>>(),
            }),
            ResponseMeta::from_global(global),
            global,
        );
    }

    let results = execute_many(
        client,
        issue_keys.clone(),
        operation,
        concurrency,
        continue_on_error,
    )
    .await;
    let failed = results
        .iter()
        .filter(|result| !result["ok"].as_bool().unwrap_or(false))
        .count();
    let succeeded = results.len().saturating_sub(failed);
    let data = json!({
        "operation": operation_name,
        "issue_count": issue_keys.len(),
        "succeeded": succeeded,
        "failed": failed,
        "continue_on_error": continue_on_error,
        "results": results,
    });

    if run.progress_jsonl {
        for result in data["results"].as_array().cloned().unwrap_or_default() {
            println!(
                "{}",
                serde_json::to_string(&json!({"event": "finished", "result": result}))?
            );
        }
        println!(
            "{}",
            serde_json::to_string(&json!({"event": "summary", "summary": data}))?
        );
        return if failed == 0 || continue_on_error {
            Ok(())
        } else {
            Err(JiraCliError::validation("bulk operation failed"))
        };
    }

    print_value(&data, ResponseMeta::from_global(global), global)?;
    if failed == 0 || continue_on_error {
        Ok(())
    } else {
        Err(JiraCliError::validation("bulk operation failed"))
    }
}

async fn execute_many(
    client: JiraClient,
    issue_keys: Vec<String>,
    operation: BulkOperation,
    concurrency: usize,
    continue_on_error: bool,
) -> Vec<Value> {
    if !continue_on_error {
        let mut results = Vec::new();
        for key in issue_keys {
            let result = execute_one(client.clone(), key, operation.clone()).await;
            let ok = result["ok"].as_bool().unwrap_or(false);
            results.push(result);
            if !ok {
                break;
            }
        }
        return results;
    }

    let semaphore = Arc::new(Semaphore::new(concurrency));
    let mut tasks = Vec::new();
    for key in issue_keys {
        let client = client.clone();
        let operation = operation.clone();
        let semaphore = semaphore.clone();
        tasks.push(tokio::spawn(async move {
            let _permit = semaphore.acquire_owned().await.expect("semaphore open");
            execute_one(client, key, operation).await
        }));
    }

    let mut results = Vec::new();
    for task in tasks {
        match task.await {
            Ok(result) => results.push(result),
            Err(error) => results.push(json!({
                "ok": false,
                "issue": Value::Null,
                "error": format!("bulk worker failed: {error}"),
            })),
        }
    }
    results
}

async fn execute_one(client: JiraClient, key: String, operation: BulkOperation) -> Value {
    let response = match operation {
        BulkOperation::Transition {
            to,
            resolution,
            comment,
        } => {
            let transition_id = match resolve_transition_id(&client, &key, &to).await {
                Ok(id) => id,
                Err(error) => return failed_result(&key, error),
            };
            let mut body = json!({"transition": {"id": transition_id}});
            if let Some(resolution) = resolution {
                body["fields"] = json!({"resolution": {"name": resolution}});
            }
            if let Some(comment) = comment {
                body["update"] = json!({
                    "comment": [{"add": {"body": crate::adf::from_markdown(&comment)}}]
                });
            }
            endpoints::transition_issue(&client, &key, body).await
        }
        BulkOperation::Edit { fields } => {
            endpoints::edit_issue(&client, &key, json!({"fields": fields})).await
        }
        BulkOperation::Assign { account_id } => {
            endpoints::assign_issue(&client, &key, account_id).await
        }
        BulkOperation::Comment { body } => {
            endpoints::add_comment(&client, &key, json!({"body": body})).await
        }
        BulkOperation::Link {
            link_type,
            to,
            direction,
        } => {
            let (inward, outward) = match direction {
                LinkDirection::Outward => (key.clone(), to),
                LinkDirection::Inward => (to, key.clone()),
            };
            endpoints::create_issue_link(
                &client,
                json!({
                    "type": {"name": link_type},
                    "inwardIssue": {"key": inward},
                    "outwardIssue": {"key": outward},
                }),
            )
            .await
        }
        BulkOperation::Delete { delete_subtasks } => {
            endpoints::delete_issue(&client, &key, delete_subtasks).await
        }
    };

    match response {
        Ok(response) => json!({"ok": true, "issue": key, "response": response}),
        Err(error) => failed_result(&key, error),
    }
}

fn failed_result(key: &str, error: JiraCliError) -> Value {
    json!({
        "ok": false,
        "issue": key,
        "error": {
            "code": error.code(),
            "message": error.to_string(),
        }
    })
}

async fn collect_issue_keys(
    input: BulkInputArgs,
    client: &JiraClient,
    global: &GlobalArgs,
) -> Result<Vec<String>> {
    let mut keys = Vec::new();
    keys.extend(input.issues);

    if let Some(raw) = input.keys {
        keys.extend(
            raw.split([',', '\n', '\t', ' '])
                .map(str::trim)
                .filter(|key| !key.is_empty())
                .map(ToOwned::to_owned),
        );
    }

    if let Some(path) = input.file {
        keys.extend(
            std::fs::read_to_string(path)?
                .lines()
                .map(str::trim)
                .filter(|line| !line.is_empty() && !line.starts_with('#'))
                .map(ToOwned::to_owned),
        );
    }

    if let Some(path) = input.jsonl {
        for line in std::fs::read_to_string(path)?.lines() {
            if line.trim().is_empty() {
                continue;
            }
            let value: Value = serde_json::from_str(line)?;
            let key = value
                .get("key")
                .and_then(Value::as_str)
                .or_else(|| value.get("issue").and_then(Value::as_str))
                .ok_or_else(|| {
                    JiraCliError::validation("JSONL issue rows must include key or issue")
                })?;
            keys.push(key.to_string());
        }
    }

    if let Some(jql) = input.jql {
        let jql = expand_jql_macros(&jql, global, client, None).await?;
        let issues = endpoints::list_issues(
            client,
            SearchOptions {
                jql,
                fields: vec!["key".to_string()],
                page_size: global.page_size,
                max: global.max,
                all: global.all,
            },
        )
        .await?;
        keys.extend(
            issues
                .iter()
                .filter_map(|issue| issue.get("key").and_then(Value::as_str))
                .map(ToOwned::to_owned),
        );
    }

    let mut seen = BTreeSet::new();
    keys.retain(|key| seen.insert(key.clone()));
    if keys.is_empty() {
        return Err(JiraCliError::validation(
            "bulk operation needs issue keys, --keys, --file, --jsonl, or --jql",
        ));
    }
    Ok(keys)
}

fn planned_request(key: &str, operation: &BulkOperation) -> Value {
    match operation {
        BulkOperation::Transition { to, .. } => json!({
            "issue": key,
            "method": "POST",
            "path": format!("/rest/api/3/issue/{key}/transitions"),
            "transition": to,
        }),
        BulkOperation::Edit { fields } => json!({
            "issue": key,
            "method": "PUT",
            "path": format!("/rest/api/3/issue/{key}"),
            "body": {"fields": fields},
        }),
        BulkOperation::Assign { account_id } => json!({
            "issue": key,
            "method": "PUT",
            "path": format!("/rest/api/3/issue/{key}/assignee"),
            "body": account_id.as_ref().map(|id| json!({"accountId": id})).unwrap_or(Value::Null),
        }),
        BulkOperation::Comment { body } => json!({
            "issue": key,
            "method": "POST",
            "path": format!("/rest/api/3/issue/{key}/comment"),
            "body": {"body": body},
        }),
        BulkOperation::Link {
            link_type,
            to,
            direction,
        } => json!({
            "issue": key,
            "method": "POST",
            "path": "/rest/api/3/issueLink",
            "type": link_type,
            "to": to,
            "direction": format!("{direction:?}").to_ascii_lowercase(),
        }),
        BulkOperation::Delete { delete_subtasks } => json!({
            "issue": key,
            "method": "DELETE",
            "path": format!("/rest/api/3/issue/{key}?deleteSubtasks={delete_subtasks}"),
        }),
    }
}

fn resolve_set_fields(set_fields: &[String], global: &GlobalArgs) -> Result<Value> {
    let field_cache = CacheStore::open(global)
        .ok()
        .zip(CacheNamespace::from_global(global).ok())
        .filter(|(_, namespace)| !namespace.site.is_empty());
    let mut fields = Map::new();
    for (key, value) in parse_jsonish_set(set_fields)? {
        let key = if let Some((store, namespace)) = &field_cache {
            store.resolve_field_name(namespace, &key)?
        } else {
            key
        };
        fields.insert(key, value);
    }
    Ok(Value::Object(fields))
}

async fn resolve_transition_id(client: &JiraClient, key: &str, transition: &str) -> Result<String> {
    if transition.chars().all(|ch| ch.is_ascii_digit()) {
        return Ok(transition.to_string());
    }
    let response = endpoints::list_transitions(client, key, false).await?;
    response
        .get("transitions")
        .and_then(Value::as_array)
        .and_then(|transitions| {
            transitions.iter().find_map(|candidate| {
                let name = candidate.get("name").and_then(Value::as_str)?;
                if name.eq_ignore_ascii_case(transition) {
                    candidate
                        .get("id")
                        .and_then(Value::as_str)
                        .map(ToOwned::to_owned)
                } else {
                    None
                }
            })
        })
        .ok_or_else(|| JiraCliError::validation(format!("transition `{transition}` was not found")))
}

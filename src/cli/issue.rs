use crate::api::endpoints;
use crate::api::pagination::SearchOptions;
use crate::api::JiraClient;
use crate::auth::resolve_auth;
use crate::cache::{CacheNamespace, CacheStore};
use crate::cli::bulk::{self, BulkCommands};
use crate::cli::common::{body_from_args, confirm_or_abort, parse_jsonish_set};
use crate::cli::sprint::{resolve_board_id, resolve_sprint, SprintSelector};
use crate::cli::GlobalArgs;
use crate::error::{JiraCliError, Result};
use crate::models::issue::{normalize_issue, normalize_transition};
use crate::output::{parse_fields, print_value, ResponseMeta};
use clap::{Args, Subcommand};
use serde_json::{json, Map, Value};

#[derive(Debug, Clone, Subcommand)]
pub enum IssueCommands {
    /// View one issue by key
    View {
        key: String,
        #[arg(long)]
        raw: bool,
    },
    /// Print issue description/body
    Body {
        key: String,
        #[arg(long)]
        plain: bool,
        #[arg(long)]
        raw: bool,
    },
    /// Search issues with JQL
    List(IssueListArgs),
    /// Create an issue
    Create(IssueCreateArgs),
    /// Edit an issue
    Edit(IssueEditArgs),
    /// Delete an issue
    Delete {
        key: String,
        #[arg(long)]
        delete_subtasks: bool,
        #[arg(long)]
        yes: bool,
    },
    /// Assign an issue by accountId
    Assign {
        key: String,
        #[arg(long)]
        account_id: Option<String>,
        #[arg(long)]
        unassign: bool,
    },
    /// List available transitions
    Transitions {
        key: String,
        #[arg(long)]
        fields: bool,
    },
    /// Transition an issue
    Transition(IssueTransitionArgs),
    /// Create an issue link
    Link(IssueLinkArgs),
    /// Delete an issue link by link id
    Unlink {
        link_id: String,
        #[arg(long)]
        yes: bool,
    },
    /// Transition many issues
    #[command(name = "bulk-transition")]
    BulkTransition(crate::cli::bulk::BulkTransitionArgs),
    /// Edit many issues
    #[command(name = "bulk-edit")]
    BulkEdit(crate::cli::bulk::BulkEditArgs),
    /// Assign many issues
    #[command(name = "bulk-assign")]
    BulkAssign(crate::cli::bulk::BulkAssignArgs),
    /// Comment on many issues
    #[command(name = "bulk-comment")]
    BulkComment(crate::cli::bulk::BulkCommentArgs),
    /// Link many issues
    #[command(name = "bulk-link")]
    BulkLink(crate::cli::bulk::BulkLinkArgs),
    /// Delete many issues
    #[command(name = "bulk-delete")]
    BulkDelete(crate::cli::bulk::BulkDeleteArgs),
}

#[derive(Debug, Clone, Args)]
pub struct IssueListArgs {
    #[arg(long)]
    pub jql: String,
    #[arg(long)]
    pub board: Option<u64>,
}

#[derive(Debug, Clone, Args)]
pub struct IssueCreateArgs {
    #[arg(long)]
    pub project: Option<String>,
    #[arg(long = "type", short = 't')]
    pub issue_type: String,
    #[arg(long, short = 's')]
    pub summary: String,
    #[arg(long)]
    pub description: Option<String>,
    #[arg(long)]
    pub description_file: Option<std::path::PathBuf>,
    #[arg(long)]
    pub priority: Option<String>,
    #[arg(long)]
    pub assignee: Option<String>,
    #[arg(long)]
    pub label: Vec<String>,
    #[arg(long)]
    pub component: Vec<String>,
    #[arg(long = "fix-version")]
    pub fix_version: Vec<String>,
    #[arg(long)]
    pub parent: Option<String>,
    #[arg(long = "set")]
    pub set_fields: Vec<String>,
}

#[derive(Debug, Clone, Args)]
pub struct IssueEditArgs {
    pub key: String,
    #[arg(long, short = 's')]
    pub summary: Option<String>,
    #[arg(long)]
    pub description: Option<String>,
    #[arg(long)]
    pub description_file: Option<std::path::PathBuf>,
    #[arg(long)]
    pub priority: Option<String>,
    #[arg(long)]
    pub assignee: Option<String>,
    #[arg(long)]
    pub label: Vec<String>,
    #[arg(long)]
    pub component: Vec<String>,
    #[arg(long = "fix-version")]
    pub fix_version: Vec<String>,
    #[arg(long = "set")]
    pub set_fields: Vec<String>,
}

#[derive(Debug, Clone, Args)]
pub struct IssueTransitionArgs {
    pub key: String,
    pub transition: String,
    #[arg(long)]
    pub resolution: Option<String>,
    #[arg(long)]
    pub comment: Option<String>,
    #[arg(long)]
    pub comment_file: Option<std::path::PathBuf>,
}

#[derive(Debug, Clone, Args)]
pub struct IssueLinkArgs {
    #[arg(long = "type")]
    pub link_type: String,
    #[arg(long)]
    pub inward: String,
    #[arg(long)]
    pub outward: String,
    #[arg(long)]
    pub comment: Option<String>,
    #[arg(long)]
    pub comment_file: Option<std::path::PathBuf>,
}

pub async fn execute(command: IssueCommands, global: &GlobalArgs) -> Result<()> {
    match command {
        IssueCommands::View { key, raw } => view(&key, raw, global).await,
        IssueCommands::Body { key, plain, raw } => body(&key, plain, raw, global).await,
        IssueCommands::List(args) => list(args, global).await,
        IssueCommands::Create(args) => create(args, global).await,
        IssueCommands::Edit(args) => edit(args, global).await,
        IssueCommands::Delete {
            key,
            delete_subtasks,
            yes,
        } => delete(&key, delete_subtasks, yes, global).await,
        IssueCommands::Assign {
            key,
            account_id,
            unassign,
        } => assign(&key, account_id, unassign, global).await,
        IssueCommands::Transitions { key, fields } => transitions(&key, fields, global).await,
        IssueCommands::Transition(args) => transition(args, global).await,
        IssueCommands::Link(args) => link(args, global).await,
        IssueCommands::Unlink { link_id, yes } => unlink(&link_id, yes, global).await,
        IssueCommands::BulkTransition(args) => {
            bulk::execute(BulkCommands::Transition(args), global).await
        }
        IssueCommands::BulkEdit(args) => bulk::execute(BulkCommands::Edit(args), global).await,
        IssueCommands::BulkAssign(args) => bulk::execute(BulkCommands::Assign(args), global).await,
        IssueCommands::BulkComment(args) => {
            bulk::execute(BulkCommands::Comment(args), global).await
        }
        IssueCommands::BulkLink(args) => bulk::execute(BulkCommands::Link(args), global).await,
        IssueCommands::BulkDelete(args) => bulk::execute(BulkCommands::Delete(args), global).await,
    }
}

async fn client(global: &GlobalArgs) -> Result<JiraClient> {
    JiraClient::new_with_options(resolve_auth(global)?, global.debug_curl, global.retry_max)
}

async fn view(key: &str, raw: bool, global: &GlobalArgs) -> Result<()> {
    let client = client(global).await?;
    let fields = api_fields(global)?;

    let issue = endpoints::get_issue(&client, key, &fields).await?;
    let data = if raw {
        issue
    } else {
        normalize_issue(&issue, client.site())
    };
    print_value(
        &data,
        ResponseMeta::from_global(global).with_request_id(uuid::Uuid::new_v4().to_string()),
        global,
    )
}

async fn body(key: &str, plain: bool, raw: bool, global: &GlobalArgs) -> Result<()> {
    let client = client(global).await?;
    let issue = endpoints::get_issue(&client, key, &["description".to_string()]).await?;
    let description = issue
        .get("fields")
        .and_then(|fields| fields.get("description"))
        .cloned()
        .unwrap_or(Value::Null);

    let data = if raw {
        description
    } else if plain {
        json!(crate::adf::to_plain(&description))
    } else {
        json!(crate::adf::to_markdown(&description))
    };

    print_value(&data, ResponseMeta::from_global(global), global)
}

async fn list(args: IssueListArgs, global: &GlobalArgs) -> Result<()> {
    let client = client(global).await?;
    let fields = api_fields(global)?;
    let jql = expand_jql_macros(&args.jql, global, &client, args.board).await?;

    if global.dry_run {
        let data = json!({
            "method": "POST",
            "path": "/rest/api/3/search/jql",
            "body": {
                "jql": jql,
                "maxResults": global.page_size,
                "fields": fields,
            }
        });
        return print_value(&data, ResponseMeta::from_global(global), global);
    }

    let issues = endpoints::list_issues(
        &client,
        SearchOptions {
            jql,
            fields,
            page_size: global.page_size,
            max: global.max,
            all: global.all,
        },
    )
    .await?;

    let normalized = issues
        .iter()
        .map(|issue| normalize_issue(issue, client.site()))
        .collect::<Vec<_>>();

    print_value(
        &Value::Array(normalized),
        ResponseMeta::from_global(global).with_request_id(uuid::Uuid::new_v4().to_string()),
        global,
    )
}

async fn create(args: IssueCreateArgs, global: &GlobalArgs) -> Result<()> {
    let client = client(global).await?;
    let body = json!({"fields": build_create_fields(&args, global)?});
    if global.dry_run {
        return dry_run("POST", "/rest/api/3/issue", body, global);
    }
    let created = endpoints::create_issue(&client, body).await?;
    print_value(
        &created,
        ResponseMeta::from_global(global).with_request_id(uuid::Uuid::new_v4().to_string()),
        global,
    )
}

async fn edit(args: IssueEditArgs, global: &GlobalArgs) -> Result<()> {
    let client = client(global).await?;
    let body = json!({"fields": build_edit_fields(&args, global)?});
    if body["fields"]
        .as_object()
        .map(Map::is_empty)
        .unwrap_or(true)
    {
        return Err(JiraCliError::validation("no issue fields were provided"));
    }
    let path = format!("/rest/api/3/issue/{}", args.key);
    if global.dry_run {
        return dry_run("PUT", &path, body, global);
    }
    let updated = endpoints::edit_issue(&client, &args.key, body).await?;
    print_value(
        &updated,
        ResponseMeta::from_global(global).with_request_id(uuid::Uuid::new_v4().to_string()),
        global,
    )
}

async fn delete(key: &str, delete_subtasks: bool, yes: bool, global: &GlobalArgs) -> Result<()> {
    let path = format!("/rest/api/3/issue/{key}?deleteSubtasks={delete_subtasks}");
    if global.dry_run {
        return dry_run("DELETE", &path, Value::Null, global);
    }
    confirm_or_abort(&format!("Delete issue {key}"), yes, global.no_input)?;
    let client = client(global).await?;
    let response = endpoints::delete_issue(&client, key, delete_subtasks).await?;
    print_value(
        &json!({"deleted": true, "key": key, "response": response}),
        ResponseMeta::from_global(global),
        global,
    )
}

async fn assign(
    key: &str,
    account_id: Option<String>,
    unassign: bool,
    global: &GlobalArgs,
) -> Result<()> {
    if account_id.is_some() && unassign {
        return Err(JiraCliError::validation(
            "use either --account-id or --unassign, not both",
        ));
    }
    let target = if unassign {
        None
    } else {
        Some(account_id.ok_or_else(|| JiraCliError::validation("--account-id is required"))?)
    };
    let body = target
        .as_ref()
        .map(|account_id| json!({"accountId": account_id}))
        .unwrap_or(Value::Null);
    let path = format!("/rest/api/3/issue/{key}/assignee");
    if global.dry_run {
        return dry_run("PUT", &path, body, global);
    }
    let client = client(global).await?;
    let response = endpoints::assign_issue(&client, key, target).await?;
    print_value(
        &json!({"assigned": true, "key": key, "response": response}),
        ResponseMeta::from_global(global),
        global,
    )
}

async fn transitions(key: &str, expand_fields: bool, global: &GlobalArgs) -> Result<()> {
    let client = client(global).await?;
    let response = endpoints::list_transitions(&client, key, expand_fields).await?;
    let transitions = response
        .get("transitions")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(normalize_transition)
        .collect::<Vec<_>>();
    print_value(
        &Value::Array(transitions),
        ResponseMeta::from_global(global),
        global,
    )
}

async fn transition(args: IssueTransitionArgs, global: &GlobalArgs) -> Result<()> {
    let client = client(global).await?;
    let transition_id = resolve_transition_id(&client, &args.key, &args.transition).await?;
    let mut body = json!({"transition": {"id": transition_id}});

    if let Some(resolution) = args.resolution {
        body["fields"] = json!({"resolution": {"name": resolution}});
    }

    if let Some(comment) =
        body_from_args(args.comment, args.comment_file, global.no_input, "comment")?
    {
        body["update"] = json!({
            "comment": [{"add": {"body": crate::adf::from_markdown(&comment)}}]
        });
    }

    let path = format!("/rest/api/3/issue/{}/transitions", args.key);
    if global.dry_run {
        return dry_run("POST", &path, body, global);
    }
    let response = endpoints::transition_issue(&client, &args.key, body).await?;
    print_value(
        &json!({"transitioned": true, "key": args.key, "response": response}),
        ResponseMeta::from_global(global),
        global,
    )
}

async fn link(args: IssueLinkArgs, global: &GlobalArgs) -> Result<()> {
    let mut body = json!({
        "type": {"name": args.link_type},
        "inwardIssue": {"key": args.inward},
        "outwardIssue": {"key": args.outward},
    });
    if let Some(comment) =
        body_from_args(args.comment, args.comment_file, global.no_input, "comment")?
    {
        body["comment"] = json!({"body": crate::adf::from_markdown(&comment)});
    }
    if global.dry_run {
        return dry_run("POST", "/rest/api/3/issueLink", body, global);
    }
    let client = client(global).await?;
    let response = endpoints::create_issue_link(&client, body).await?;
    print_value(
        &response,
        ResponseMeta::from_global(global).with_request_id(uuid::Uuid::new_v4().to_string()),
        global,
    )
}

async fn unlink(link_id: &str, yes: bool, global: &GlobalArgs) -> Result<()> {
    let path = format!("/rest/api/3/issueLink/{link_id}");
    if global.dry_run {
        return dry_run("DELETE", &path, Value::Null, global);
    }
    confirm_or_abort(
        &format!("Delete issue link {link_id}"),
        yes,
        global.no_input,
    )?;
    let client = client(global).await?;
    let response = endpoints::delete_issue_link(&client, link_id).await?;
    print_value(
        &json!({"deleted": true, "link_id": link_id, "response": response}),
        ResponseMeta::from_global(global),
        global,
    )
}

fn api_fields(global: &GlobalArgs) -> Result<Vec<String>> {
    Ok(parse_fields(&global.fields)?.unwrap_or_else(|| {
        vec![
            "summary".to_string(),
            "status".to_string(),
            "issuetype".to_string(),
            "priority".to_string(),
            "assignee".to_string(),
            "reporter".to_string(),
            "labels".to_string(),
            "components".to_string(),
            "fixVersions".to_string(),
            "created".to_string(),
            "updated".to_string(),
            "description".to_string(),
        ]
    }))
}

pub fn expand_static_jql_macros(jql: &str) -> String {
    jql.replace("@me", "currentUser()")
        .replace("@open", "statusCategory != Done")
        .replace(
            "@mine",
            "(assignee = currentUser() OR reporter = currentUser())",
        )
        .replace("@updated-today", "updated >= startOfDay()")
}

pub async fn expand_jql_macros(
    jql: &str,
    global: &GlobalArgs,
    client: &JiraClient,
    board: Option<u64>,
) -> Result<String> {
    let mut expanded = expand_static_jql_macros(jql);
    for (token, selector) in [
        ("@current-sprint", SprintSelector::Current),
        ("@next-sprint", SprintSelector::Next),
        ("@previous-sprint", SprintSelector::Previous),
    ] {
        if expanded.contains(token) {
            let board_id = resolve_board_id(global, client, board)?;
            let sprint = resolve_sprint(client, board_id, selector).await?;
            let sprint_id = sprint
                .get("id")
                .and_then(Value::as_u64)
                .ok_or_else(|| JiraCliError::validation("resolved sprint did not include an id"))?;
            expanded = expanded.replace(token, &format!("sprint = {sprint_id}"));
        }
    }
    Ok(expanded)
}

pub fn validate_issue_key(key: &str) -> Result<()> {
    if key.contains('-') && key.chars().any(|ch| ch.is_ascii_digit()) {
        Ok(())
    } else {
        Err(JiraCliError::validation("issue key must look like ENG-123"))
    }
}

fn build_create_fields(args: &IssueCreateArgs, global: &GlobalArgs) -> Result<Value> {
    let mut fields = Map::new();
    let project = args.project.clone().or_else(|| default_project(global));
    let project = project.ok_or_else(|| JiraCliError::validation("--project is required"))?;
    fields.insert("project".to_string(), json!({"key": project}));
    fields.insert("issuetype".to_string(), json!({"name": args.issue_type}));
    fields.insert("summary".to_string(), json!(args.summary));
    apply_common_fields(
        &mut fields,
        args.description.clone(),
        args.description_file.clone(),
        args.priority.clone(),
        args.assignee.clone(),
        args.label.clone(),
        args.component.clone(),
        args.fix_version.clone(),
        &args.set_fields,
        global,
    )?;
    if let Some(parent) = &args.parent {
        fields.insert("parent".to_string(), json!({"key": parent}));
    }
    Ok(Value::Object(fields))
}

fn build_edit_fields(args: &IssueEditArgs, global: &GlobalArgs) -> Result<Value> {
    let mut fields = Map::new();
    if let Some(summary) = &args.summary {
        fields.insert("summary".to_string(), json!(summary));
    }
    apply_common_fields(
        &mut fields,
        args.description.clone(),
        args.description_file.clone(),
        args.priority.clone(),
        args.assignee.clone(),
        args.label.clone(),
        args.component.clone(),
        args.fix_version.clone(),
        &args.set_fields,
        global,
    )?;
    Ok(Value::Object(fields))
}

#[allow(clippy::too_many_arguments)]
fn apply_common_fields(
    fields: &mut Map<String, Value>,
    description: Option<String>,
    description_file: Option<std::path::PathBuf>,
    priority: Option<String>,
    assignee: Option<String>,
    labels: Vec<String>,
    components: Vec<String>,
    fix_versions: Vec<String>,
    set_fields: &[String],
    global: &GlobalArgs,
) -> Result<()> {
    if let Some(description) = body_from_args(
        description,
        description_file,
        global.no_input,
        "description",
    )? {
        fields.insert(
            "description".to_string(),
            crate::adf::from_markdown(&description),
        );
    }
    if let Some(priority) = priority {
        fields.insert("priority".to_string(), json!({"name": priority}));
    }
    if let Some(assignee) = assignee {
        fields.insert("assignee".to_string(), json!({"accountId": assignee}));
    }
    if !labels.is_empty() {
        fields.insert("labels".to_string(), json!(labels));
    }
    if !components.is_empty() {
        fields.insert(
            "components".to_string(),
            json!(components
                .into_iter()
                .map(|name| json!({"name": name}))
                .collect::<Vec<_>>()),
        );
    }
    if !fix_versions.is_empty() {
        fields.insert(
            "fixVersions".to_string(),
            json!(fix_versions
                .into_iter()
                .map(|name| json!({"name": name}))
                .collect::<Vec<_>>()),
        );
    }
    let field_cache = CacheStore::open(global)
        .ok()
        .zip(CacheNamespace::from_global(global).ok())
        .filter(|(_, namespace)| !namespace.site.is_empty());
    for (key, value) in parse_jsonish_set(set_fields)? {
        let key = if let Some((store, namespace)) = &field_cache {
            store.resolve_field_name(namespace, &key)?
        } else {
            key
        };
        fields.insert(key, value);
    }
    Ok(())
}

fn default_project(global: &GlobalArgs) -> Option<String> {
    crate::config::AppConfig::load(global.config_path.as_deref())
        .ok()
        .and_then(|config| config.active_profile(global.profile.as_deref()))
        .and_then(|profile| profile.default_project)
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

fn dry_run(method: &str, path: &str, body: Value, global: &GlobalArgs) -> Result<()> {
    print_value(
        &json!({"method": method, "path": path, "body": body}),
        ResponseMeta::from_global(global),
        global,
    )
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn expands_common_macros() {
        assert_eq!(
            expand_static_jql_macros("project = ENG AND @open AND assignee = @me"),
            "project = ENG AND statusCategory != Done AND assignee = currentUser()"
        );
    }
}

use crate::api::endpoints;
use crate::api::JiraClient;
use crate::auth::resolve_auth;
use crate::cli::common::{
    body_from_args, confirm_or_abort, parse_duration_seconds, parse_visibility,
};
use crate::cli::GlobalArgs;
use crate::error::{JiraCliError, Result};
use crate::models::issue::normalize_worklog;
use crate::output::{print_value, ResponseMeta};
use clap::{Args, Subcommand};
use serde_json::{json, Value};

#[derive(Debug, Clone, Subcommand)]
pub enum WorklogCommands {
    /// List worklogs on an issue
    List { key: String },
    /// View one worklog
    View { key: String, id: String },
    /// Add a worklog
    Add(WorklogWriteArgs),
    /// Update a worklog
    Update(WorklogUpdateArgs),
    /// Delete a worklog
    Delete {
        key: String,
        id: String,
        #[arg(long)]
        yes: bool,
    },
    /// Sum issue worklog seconds
    Total { key: String },
}

#[derive(Debug, Clone, Args)]
pub struct WorklogWriteArgs {
    pub key: String,
    #[arg(long)]
    pub time_spent: String,
    #[arg(long)]
    pub started: Option<String>,
    #[arg(long)]
    pub comment: Option<String>,
    #[arg(long)]
    pub comment_file: Option<std::path::PathBuf>,
    #[arg(long)]
    pub visibility: Option<String>,
}

#[derive(Debug, Clone, Args)]
pub struct WorklogUpdateArgs {
    pub key: String,
    pub id: String,
    #[arg(long)]
    pub time_spent: Option<String>,
    #[arg(long)]
    pub started: Option<String>,
    #[arg(long)]
    pub comment: Option<String>,
    #[arg(long)]
    pub comment_file: Option<std::path::PathBuf>,
    #[arg(long)]
    pub visibility: Option<String>,
}

pub async fn execute(command: WorklogCommands, global: &GlobalArgs) -> Result<()> {
    match command {
        WorklogCommands::List { key } => list(&key, global).await,
        WorklogCommands::View { key, id } => view(&key, &id, global).await,
        WorklogCommands::Add(args) => add(args, global).await,
        WorklogCommands::Update(args) => update(args, global).await,
        WorklogCommands::Delete { key, id, yes } => delete(&key, &id, yes, global).await,
        WorklogCommands::Total { key } => total(&key, global).await,
    }
}

fn client(global: &GlobalArgs) -> Result<JiraClient> {
    JiraClient::new_with_options(resolve_auth(global)?, global.debug_curl, global.retry_max)
}

async fn list(key: &str, global: &GlobalArgs) -> Result<()> {
    let client = client(global)?;
    let response = endpoints::list_worklogs(&client, key).await?;
    let worklogs = response
        .get("worklogs")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(normalize_worklog)
        .collect::<Vec<_>>();
    print_value(
        &Value::Array(worklogs),
        ResponseMeta::from_global(global),
        global,
    )
}

async fn view(key: &str, id: &str, global: &GlobalArgs) -> Result<()> {
    let client = client(global)?;
    let worklog = endpoints::get_worklog(&client, key, id).await?;
    print_value(
        &normalize_worklog(&worklog),
        ResponseMeta::from_global(global),
        global,
    )
}

async fn add(args: WorklogWriteArgs, global: &GlobalArgs) -> Result<()> {
    let body = build_worklog_body(
        Some(args.time_spent),
        args.started,
        args.comment,
        args.comment_file,
        args.visibility,
        global,
    )?;
    let path = format!("/rest/api/3/issue/{}/worklog", args.key);
    if global.dry_run {
        return print_value(
            &json!({"method": "POST", "path": path, "body": body}),
            ResponseMeta::from_global(global),
            global,
        );
    }
    let client = client(global)?;
    let worklog = endpoints::add_worklog(&client, &args.key, body).await?;
    print_value(
        &normalize_worklog(&worklog),
        ResponseMeta::from_global(global),
        global,
    )
}

async fn update(args: WorklogUpdateArgs, global: &GlobalArgs) -> Result<()> {
    let body = build_worklog_body(
        args.time_spent,
        args.started,
        args.comment,
        args.comment_file,
        args.visibility,
        global,
    )?;
    let path = format!("/rest/api/3/issue/{}/worklog/{}", args.key, args.id);
    if global.dry_run {
        return print_value(
            &json!({"method": "PUT", "path": path, "body": body}),
            ResponseMeta::from_global(global),
            global,
        );
    }
    let client = client(global)?;
    let worklog = endpoints::update_worklog(&client, &args.key, &args.id, body).await?;
    print_value(
        &normalize_worklog(&worklog),
        ResponseMeta::from_global(global),
        global,
    )
}

async fn delete(key: &str, id: &str, yes: bool, global: &GlobalArgs) -> Result<()> {
    let path = format!("/rest/api/3/issue/{key}/worklog/{id}");
    if global.dry_run {
        return print_value(
            &json!({"method": "DELETE", "path": path, "body": null}),
            ResponseMeta::from_global(global),
            global,
        );
    }
    confirm_or_abort(
        &format!("Delete worklog {id} on {key}"),
        yes,
        global.no_input,
    )?;
    let client = client(global)?;
    let response = endpoints::delete_worklog(&client, key, id).await?;
    print_value(
        &json!({"deleted": true, "key": key, "id": id, "response": response}),
        ResponseMeta::from_global(global),
        global,
    )
}

async fn total(key: &str, global: &GlobalArgs) -> Result<()> {
    let client = client(global)?;
    let response = endpoints::list_worklogs(&client, key).await?;
    let seconds = response
        .get("worklogs")
        .and_then(Value::as_array)
        .map(|worklogs| {
            worklogs
                .iter()
                .filter_map(|worklog| worklog.get("timeSpentSeconds").and_then(Value::as_u64))
                .sum::<u64>()
        })
        .unwrap_or_default();
    print_value(
        &json!({"key": key, "timeSpentSeconds": seconds}),
        ResponseMeta::from_global(global),
        global,
    )
}

fn build_worklog_body(
    time_spent: Option<String>,
    started: Option<String>,
    comment: Option<String>,
    comment_file: Option<std::path::PathBuf>,
    visibility: Option<String>,
    global: &GlobalArgs,
) -> Result<Value> {
    let mut body = serde_json::Map::new();
    if let Some(time_spent) = time_spent {
        body.insert(
            "timeSpentSeconds".to_string(),
            json!(parse_duration_seconds(&time_spent)?),
        );
    }
    if let Some(started) = started {
        body.insert("started".to_string(), json!(started));
    }
    if let Some(comment) = body_from_args(comment, comment_file, global.no_input, "comment")? {
        body.insert("comment".to_string(), crate::adf::from_markdown(&comment));
    }
    if let Some(visibility) = parse_visibility(visibility)? {
        body.insert("visibility".to_string(), visibility);
    }
    if body.is_empty() {
        return Err(JiraCliError::validation("no worklog fields were provided"));
    }
    Ok(Value::Object(body))
}

use crate::api::endpoints;
use crate::api::JiraClient;
use crate::auth::resolve_auth;
use crate::cli::common::{body_from_args, confirm_or_abort, parse_visibility};
use crate::cli::GlobalArgs;
use crate::error::{JiraCliError, Result};
use crate::models::issue::normalize_comment;
use crate::output::{print_value, ResponseMeta};
use clap::Subcommand;
use serde_json::{json, Value};

#[derive(Debug, Clone, Subcommand)]
pub enum CommentCommands {
    /// List comments on an issue
    List { key: String },
    /// View one comment
    View { key: String, id: String },
    /// Add a markdown comment to an issue
    Add {
        key: String,
        #[arg(long)]
        body: Option<String>,
        #[arg(long)]
        body_file: Option<std::path::PathBuf>,
        #[arg(long)]
        visibility: Option<String>,
    },
    /// Update a comment
    Update {
        key: String,
        id: String,
        #[arg(long)]
        body: Option<String>,
        #[arg(long)]
        body_file: Option<std::path::PathBuf>,
        #[arg(long)]
        visibility: Option<String>,
    },
    /// Delete a comment
    Delete {
        key: String,
        id: String,
        #[arg(long)]
        yes: bool,
    },
}

pub async fn execute(command: CommentCommands, global: &GlobalArgs) -> Result<()> {
    match command {
        CommentCommands::List { key } => list(&key, global).await,
        CommentCommands::View { key, id } => view(&key, &id, global).await,
        CommentCommands::Add {
            key,
            body,
            body_file,
            visibility,
        } => add(&key, body, body_file, visibility, global).await,
        CommentCommands::Update {
            key,
            id,
            body,
            body_file,
            visibility,
        } => update(&key, &id, body, body_file, visibility, global).await,
        CommentCommands::Delete { key, id, yes } => delete(&key, &id, yes, global).await,
    }
}

async fn client(global: &GlobalArgs) -> Result<JiraClient> {
    JiraClient::new_with_options(resolve_auth(global)?, global.debug_curl, global.retry_max)
}

async fn list(key: &str, global: &GlobalArgs) -> Result<()> {
    let client = client(global).await?;
    let response = endpoints::list_comments(&client, key).await?;
    let comments = response
        .get("comments")
        .and_then(Value::as_array)
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(normalize_comment)
        .collect::<Vec<_>>();
    print_value(
        &Value::Array(comments),
        ResponseMeta::from_global(global).with_request_id(uuid::Uuid::new_v4().to_string()),
        global,
    )
}

async fn view(key: &str, id: &str, global: &GlobalArgs) -> Result<()> {
    let client = client(global).await?;
    let comment = endpoints::get_comment(&client, key, id).await?;
    print_value(
        &normalize_comment(&comment),
        ResponseMeta::from_global(global).with_request_id(uuid::Uuid::new_v4().to_string()),
        global,
    )
}

async fn add(
    key: &str,
    body: Option<String>,
    body_file: Option<std::path::PathBuf>,
    visibility: Option<String>,
    global: &GlobalArgs,
) -> Result<()> {
    if global.no_input && body.as_deref() == Some("-") {
        return Err(JiraCliError::validation(
            "--no-input forbids reading comment body from stdin",
        ));
    }

    let markdown = body_from_args(body, body_file, global.no_input, "body")?
        .ok_or_else(|| JiraCliError::validation("provide --body or --body-file"))?;
    let request_body = comment_body(markdown, visibility)?;

    if global.dry_run {
        return print_value(
            &json!({
                "method": "POST",
                "path": format!("/rest/api/3/issue/{key}/comment"),
                "body": request_body,
            }),
            ResponseMeta::from_global(global),
            global,
        );
    }

    let client = client(global).await?;
    let comment = endpoints::add_comment(&client, key, request_body).await?;
    print_value(
        &normalize_comment(&comment),
        ResponseMeta::from_global(global).with_request_id(uuid::Uuid::new_v4().to_string()),
        global,
    )
}

async fn update(
    key: &str,
    id: &str,
    body: Option<String>,
    body_file: Option<std::path::PathBuf>,
    visibility: Option<String>,
    global: &GlobalArgs,
) -> Result<()> {
    let markdown = body_from_args(body, body_file, global.no_input, "body")?
        .ok_or_else(|| JiraCliError::validation("provide --body or --body-file"))?;
    let request_body = comment_body(markdown, visibility)?;
    let path = format!("/rest/api/3/issue/{key}/comment/{id}");
    if global.dry_run {
        return print_value(
            &json!({"method": "PUT", "path": path, "body": request_body}),
            ResponseMeta::from_global(global),
            global,
        );
    }
    let client = client(global).await?;
    let comment = endpoints::update_comment(&client, key, id, request_body).await?;
    print_value(
        &normalize_comment(&comment),
        ResponseMeta::from_global(global).with_request_id(uuid::Uuid::new_v4().to_string()),
        global,
    )
}

async fn delete(key: &str, id: &str, yes: bool, global: &GlobalArgs) -> Result<()> {
    let path = format!("/rest/api/3/issue/{key}/comment/{id}");
    if global.dry_run {
        return print_value(
            &json!({"method": "DELETE", "path": path, "body": null}),
            ResponseMeta::from_global(global),
            global,
        );
    }
    confirm_or_abort(
        &format!("Delete comment {id} on {key}"),
        yes,
        global.no_input,
    )?;
    let client = client(global).await?;
    let response = endpoints::delete_comment(&client, key, id).await?;
    print_value(
        &json!({"deleted": true, "key": key, "id": id, "response": response}),
        ResponseMeta::from_global(global),
        global,
    )
}

fn comment_body(markdown: String, visibility: Option<String>) -> Result<Value> {
    let mut body = json!({"body": crate::adf::from_markdown(&markdown)});
    if let Some(visibility) = parse_visibility(visibility)? {
        body["visibility"] = visibility;
    }
    Ok(body)
}

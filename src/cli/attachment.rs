use crate::api::endpoints;
use crate::api::JiraClient;
use crate::auth::resolve_auth;
use crate::cli::common::{confirm_or_abort, safe_filename};
use crate::cli::GlobalArgs;
use crate::error::{JiraCliError, Result};
use crate::models::issue::normalize_attachment;
use crate::output::{print_value, ResponseMeta};
use clap::Subcommand;
use serde_json::{json, Value};
use std::path::PathBuf;

#[derive(Debug, Clone, Subcommand)]
pub enum AttachmentCommands {
    /// List attachments on an issue
    List { key: String },
    /// Upload one or more files to an issue
    Upload { key: String, files: Vec<PathBuf> },
    /// Download an attachment by content URL
    Download {
        #[arg(long)]
        url: String,
        #[arg(long)]
        filename: String,
        #[arg(long, default_value = ".")]
        to: PathBuf,
    },
    /// Delete an attachment by id
    Delete {
        id: String,
        #[arg(long)]
        yes: bool,
    },
}

pub async fn execute(command: AttachmentCommands, global: &GlobalArgs) -> Result<()> {
    match command {
        AttachmentCommands::List { key } => list(&key, global).await,
        AttachmentCommands::Upload { key, files } => upload(&key, files, global).await,
        AttachmentCommands::Download { url, filename, to } => {
            download(&url, &filename, to, global).await
        }
        AttachmentCommands::Delete { id, yes } => delete(&id, yes, global).await,
    }
}

fn client(global: &GlobalArgs) -> Result<JiraClient> {
    JiraClient::new_with_options(resolve_auth(global)?, global.debug_curl, global.retry_max)
}

async fn list(key: &str, global: &GlobalArgs) -> Result<()> {
    let client = client(global)?;
    let attachments = endpoints::list_attachments(&client, key).await?;
    let normalized = attachments
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(normalize_attachment)
        .collect::<Vec<_>>();
    print_value(
        &Value::Array(normalized),
        ResponseMeta::from_global(global),
        global,
    )
}

async fn upload(key: &str, files: Vec<PathBuf>, global: &GlobalArgs) -> Result<()> {
    if files.is_empty() {
        return Err(JiraCliError::validation("at least one file is required"));
    }
    for path in &files {
        if !path.is_file() {
            return Err(JiraCliError::validation(format!(
                "{} is not a file",
                path.display()
            )));
        }
    }
    let path = format!("/rest/api/3/issue/{key}/attachments");
    if global.dry_run {
        return print_value(
            &json!({"method": "POST", "path": path, "files": files}),
            ResponseMeta::from_global(global),
            global,
        );
    }
    let client = client(global)?;
    let attachments = endpoints::upload_attachments(&client, key, files).await?;
    let normalized = attachments
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(normalize_attachment)
        .collect::<Vec<_>>();
    print_value(
        &Value::Array(normalized),
        ResponseMeta::from_global(global),
        global,
    )
}

async fn download(url: &str, filename: &str, to: PathBuf, global: &GlobalArgs) -> Result<()> {
    let file_name = safe_filename(filename)?;
    if global.dry_run {
        return print_value(
            &json!({"method": "GET", "url": url, "to": to.join(&file_name)}),
            ResponseMeta::from_global(global),
            global,
        );
    }
    std::fs::create_dir_all(&to)?;
    let client = client(global)?;
    let bytes = endpoints::download_attachment(&client, url).await?;
    let output = to.join(file_name);
    std::fs::write(&output, bytes)?;
    print_value(
        &json!({"downloaded": true, "path": output}),
        ResponseMeta::from_global(global),
        global,
    )
}

async fn delete(id: &str, yes: bool, global: &GlobalArgs) -> Result<()> {
    let path = format!("/rest/api/3/attachment/{id}");
    if global.dry_run {
        return print_value(
            &json!({"method": "DELETE", "path": path, "body": null}),
            ResponseMeta::from_global(global),
            global,
        );
    }
    confirm_or_abort(&format!("Delete attachment {id}"), yes, global.no_input)?;
    let client = client(global)?;
    let response = endpoints::delete_attachment(&client, id).await?;
    print_value(
        &json!({"deleted": true, "id": id, "response": response}),
        ResponseMeta::from_global(global),
        global,
    )
}

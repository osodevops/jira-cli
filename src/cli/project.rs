use crate::api::endpoints;
use crate::api::JiraClient;
use crate::auth::resolve_auth;
use crate::cli::GlobalArgs;
use crate::error::Result;
use crate::models::issue::normalize_project;
use crate::output::{print_value, ResponseMeta};
use clap::Subcommand;
use serde_json::Value;

#[derive(Debug, Clone, Subcommand)]
pub enum ProjectCommands {
    /// List visible projects
    List,
    /// View one project
    View { key: String },
    /// List project components
    Components { key: String },
    /// List project versions
    Versions { key: String },
}

pub async fn execute(command: ProjectCommands, global: &GlobalArgs) -> Result<()> {
    match command {
        ProjectCommands::List => list(global).await,
        ProjectCommands::View { key } => view(&key, global).await,
        ProjectCommands::Components { key } => components(&key, global).await,
        ProjectCommands::Versions { key } => versions(&key, global).await,
    }
}

fn client(global: &GlobalArgs) -> Result<JiraClient> {
    JiraClient::new_with_options(resolve_auth(global)?, global.debug_curl, global.retry_max)
}

async fn list(global: &GlobalArgs) -> Result<()> {
    let client = client(global)?;
    let projects = endpoints::list_projects(&client).await?;
    let normalized = projects
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(normalize_project)
        .collect::<Vec<_>>();
    print_value(
        &Value::Array(normalized),
        ResponseMeta::from_global(global),
        global,
    )
}

async fn view(key: &str, global: &GlobalArgs) -> Result<()> {
    let client = client(global)?;
    let project = endpoints::get_project(&client, key).await?;
    print_value(
        &normalize_project(&project),
        ResponseMeta::from_global(global),
        global,
    )
}

async fn components(key: &str, global: &GlobalArgs) -> Result<()> {
    let client = client(global)?;
    let components = endpoints::project_components(&client, key).await?;
    print_value(&components, ResponseMeta::from_global(global), global)
}

async fn versions(key: &str, global: &GlobalArgs) -> Result<()> {
    let client = client(global)?;
    let versions = endpoints::project_versions(&client, key).await?;
    print_value(&versions, ResponseMeta::from_global(global), global)
}

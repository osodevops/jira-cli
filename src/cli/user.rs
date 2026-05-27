use crate::api::endpoints;
use crate::api::JiraClient;
use crate::auth::resolve_auth;
use crate::cli::GlobalArgs;
use crate::error::Result;
use crate::models::issue::normalize_user_public;
use crate::output::{print_value, ResponseMeta};
use clap::Subcommand;
use serde_json::Value;

#[derive(Debug, Clone, Subcommand)]
pub enum UserCommands {
    /// Search users by query
    Search { query: String },
    /// View a user by accountId
    View { account_id: String },
    /// Show current user
    Current,
}

pub async fn execute(command: UserCommands, global: &GlobalArgs) -> Result<()> {
    match command {
        UserCommands::Search { query } => search(&query, global).await,
        UserCommands::View { account_id } => view(&account_id, global).await,
        UserCommands::Current => current(global).await,
    }
}

fn client(global: &GlobalArgs) -> Result<JiraClient> {
    JiraClient::new_with_options(resolve_auth(global)?, global.debug_curl, global.retry_max)
}

async fn search(query: &str, global: &GlobalArgs) -> Result<()> {
    let client = client(global)?;
    let users = endpoints::search_users(&client, query).await?;
    let normalized = users
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(normalize_user_public)
        .collect::<Vec<_>>();
    print_value(
        &Value::Array(normalized),
        ResponseMeta::from_global(global),
        global,
    )
}

async fn view(account_id: &str, global: &GlobalArgs) -> Result<()> {
    let client = client(global)?;
    let user = endpoints::get_user(&client, account_id).await?;
    print_value(
        &normalize_user_public(&user),
        ResponseMeta::from_global(global),
        global,
    )
}

async fn current(global: &GlobalArgs) -> Result<()> {
    let client = client(global)?;
    let user = endpoints::current_user(&client).await?;
    print_value(
        &normalize_user_public(&user),
        ResponseMeta::from_global(global),
        global,
    )
}

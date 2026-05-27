use crate::api::endpoints;
use crate::api::JiraClient;
use crate::auth::resolve_auth;
use crate::cli::GlobalArgs;
use crate::error::Result;
use crate::models::issue::normalize_field;
use crate::output::{print_value, ResponseMeta};
use clap::Subcommand;
use serde_json::Value;

#[derive(Debug, Clone, Subcommand)]
pub enum FieldCommands {
    /// List fields
    List,
    /// View one field by id
    View { id: String },
}

pub async fn execute(command: FieldCommands, global: &GlobalArgs) -> Result<()> {
    match command {
        FieldCommands::List => list(global).await,
        FieldCommands::View { id } => view(&id, global).await,
    }
}

fn client(global: &GlobalArgs) -> Result<JiraClient> {
    JiraClient::new_with_options(resolve_auth(global)?, global.debug_curl, global.retry_max)
}

async fn list(global: &GlobalArgs) -> Result<()> {
    let client = client(global)?;
    let fields = endpoints::list_fields(&client).await?;
    let normalized = fields
        .as_array()
        .cloned()
        .unwrap_or_default()
        .iter()
        .map(normalize_field)
        .collect::<Vec<_>>();
    print_value(
        &Value::Array(normalized),
        ResponseMeta::from_global(global),
        global,
    )
}

async fn view(id: &str, global: &GlobalArgs) -> Result<()> {
    let client = client(global)?;
    let field = endpoints::get_field(&client, id).await?;
    print_value(
        &normalize_field(&field),
        ResponseMeta::from_global(global),
        global,
    )
}

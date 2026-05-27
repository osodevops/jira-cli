use crate::api::{endpoints, JiraClient};
use crate::auth::resolve_auth;
use crate::cache::{values_array, CacheNamespace, CacheStore};
use crate::cli::GlobalArgs;
use crate::error::Result;
use crate::output::{print_value, ResponseMeta};
use clap::Subcommand;
use serde_json::Value;

#[derive(Debug, Clone, Subcommand)]
pub enum BoardCommands {
    /// List Jira Software boards
    List {
        #[arg(long)]
        project: Option<String>,
    },
    /// View one board
    View { board_id: u64 },
    /// View board configuration
    Config { board_id: u64 },
    /// List issues in a board backlog
    Backlog { board_id: u64 },
}

pub async fn execute(command: BoardCommands, global: &GlobalArgs) -> Result<()> {
    match command {
        BoardCommands::List { project } => list(project, global).await,
        BoardCommands::View { board_id } => view(board_id, global).await,
        BoardCommands::Config { board_id } => config(board_id, global).await,
        BoardCommands::Backlog { board_id } => backlog(board_id, global).await,
    }
}

fn client(global: &GlobalArgs) -> Result<JiraClient> {
    JiraClient::new_with_options(resolve_auth(global)?, global.debug_curl, global.retry_max)
}

async fn list(project: Option<String>, global: &GlobalArgs) -> Result<()> {
    let client = client(global)?;
    let boards = endpoints::list_boards(&client, project.as_deref()).await?;
    if let Ok(mut store) = CacheStore::open(global) {
        let namespace = CacheNamespace {
            profile: client.profile_name().to_string(),
            site: client.site().to_string(),
        };
        let _ = store.upsert_boards(&namespace, &values_array(boards.clone()));
    }
    print_value(&boards, ResponseMeta::from_global(global), global)
}

async fn view(board_id: u64, global: &GlobalArgs) -> Result<()> {
    let client = client(global)?;
    let board = endpoints::get_board(&client, board_id).await?;
    print_value(&board, ResponseMeta::from_global(global), global)
}

async fn config(board_id: u64, global: &GlobalArgs) -> Result<()> {
    let client = client(global)?;
    let config = endpoints::get_board_configuration(&client, board_id).await?;
    print_value(&config, ResponseMeta::from_global(global), global)
}

async fn backlog(board_id: u64, global: &GlobalArgs) -> Result<()> {
    let client = client(global)?;
    let issues = endpoints::get_board_backlog(&client, board_id).await?;
    print_value(
        &Value::Array(values_array(issues)),
        ResponseMeta::from_global(global),
        global,
    )
}

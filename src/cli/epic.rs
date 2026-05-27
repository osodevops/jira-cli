use crate::api::{endpoints, JiraClient};
use crate::auth::resolve_auth;
use crate::cache::{values_array, CacheNamespace, CacheStore};
use crate::cli::sprint::resolve_board_id;
use crate::cli::GlobalArgs;
use crate::error::{JiraCliError, Result};
use crate::output::{print_value, ResponseMeta};
use clap::Subcommand;
use serde_json::json;

#[derive(Debug, Clone, Subcommand)]
pub enum EpicCommands {
    /// List epics for a board
    List {
        #[arg(long)]
        board: Option<u64>,
    },
    /// View one epic by key or id
    View { epic: String },
    /// Add issues to an epic
    AddIssues { epic: String, issues: Vec<String> },
    /// Remove issues from their epic
    RemoveIssues { epic: String, issues: Vec<String> },
}

pub async fn execute(command: EpicCommands, global: &GlobalArgs) -> Result<()> {
    match command {
        EpicCommands::List { board } => list(board, global).await,
        EpicCommands::View { epic } => view(&epic, global).await,
        EpicCommands::AddIssues { epic, issues } => add_issues(&epic, issues, global).await,
        EpicCommands::RemoveIssues { epic, issues } => remove_issues(&epic, issues, global).await,
    }
}

fn client(global: &GlobalArgs) -> Result<JiraClient> {
    JiraClient::new_with_options(resolve_auth(global)?, global.debug_curl, global.retry_max)
}

async fn list(board: Option<u64>, global: &GlobalArgs) -> Result<()> {
    let client = client(global)?;
    let board_id = resolve_board_id(global, &client, board)?;
    let epics = endpoints::list_epics(&client, board_id).await?;
    if let Ok(mut store) = CacheStore::open(global) {
        let namespace = CacheNamespace {
            profile: client.profile_name().to_string(),
            site: client.site().to_string(),
        };
        let _ = store.upsert_epics(&namespace, &values_array(epics.clone()));
    }
    print_value(&epics, ResponseMeta::from_global(global), global)
}

async fn view(epic: &str, global: &GlobalArgs) -> Result<()> {
    let client = client(global)?;
    let epic = endpoints::get_epic(&client, epic).await?;
    print_value(&epic, ResponseMeta::from_global(global), global)
}

async fn add_issues(epic: &str, issues: Vec<String>, global: &GlobalArgs) -> Result<()> {
    require_issues(&issues)?;
    let client = client(global)?;
    let path = format!("/rest/agile/1.0/epic/{epic}/issue");
    if global.dry_run {
        return print_value(
            &json!({"method": "POST", "path": path, "body": {"issues": issues}}),
            ResponseMeta::from_global(global),
            global,
        );
    }
    let response = endpoints::add_issues_to_epic(&client, epic, &issues).await?;
    print_value(
        &json!({"epic": epic, "issues": issues, "response": response}),
        ResponseMeta::from_global(global),
        global,
    )
}

async fn remove_issues(epic: &str, issues: Vec<String>, global: &GlobalArgs) -> Result<()> {
    require_issues(&issues)?;
    let client = client(global)?;
    if global.dry_run {
        return print_value(
            &json!({"method": "POST", "path": "/rest/agile/1.0/epic/none/issue", "body": {"issues": issues}, "epic": epic}),
            ResponseMeta::from_global(global),
            global,
        );
    }
    let response = endpoints::remove_issues_from_epic(&client, &issues).await?;
    print_value(
        &json!({"epic": epic, "issues": issues, "response": response}),
        ResponseMeta::from_global(global),
        global,
    )
}

fn require_issues(issues: &[String]) -> Result<()> {
    if issues.is_empty() {
        Err(JiraCliError::validation(
            "at least one issue key is required",
        ))
    } else {
        Ok(())
    }
}

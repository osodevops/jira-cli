use crate::api::{endpoints, JiraClient};
use crate::auth::resolve_auth;
use crate::cache::{values_array, CacheNamespace, CacheStore};
use crate::cli::GlobalArgs;
use crate::config::AppConfig;
use crate::error::{JiraCliError, Result};
use crate::output::{print_value, ResponseMeta};
use clap::{Args, Subcommand, ValueEnum};
use serde_json::{json, Value};

#[derive(Debug, Clone, Subcommand)]
pub enum SprintCommands {
    /// List sprints for a board
    List(SprintListArgs),
    /// View one sprint
    View { sprint_id: u64 },
    /// Show the active sprint for a board
    Current {
        #[arg(long)]
        board: Option<u64>,
    },
    /// Show the most recently closed sprint for a board
    Previous {
        #[arg(long)]
        board: Option<u64>,
    },
    /// Create a sprint
    Create(SprintCreateArgs),
    /// Start a future sprint
    Start(SprintStartArgs),
    /// Close an active sprint
    Close { sprint_id: u64 },
    /// Add issues to a sprint
    AddIssues { sprint_id: u64, issues: Vec<String> },
    /// Move issues out of active/future sprints and back to the backlog
    RemoveIssues { sprint_id: u64, issues: Vec<String> },
}

#[derive(Debug, Clone, Args)]
pub struct SprintListArgs {
    #[arg(long)]
    pub board: Option<u64>,
    #[arg(long, value_enum)]
    pub state: Option<SprintState>,
}

#[derive(Debug, Clone, Args)]
pub struct SprintCreateArgs {
    #[arg(long)]
    pub board: Option<u64>,
    #[arg(long)]
    pub name: String,
    #[arg(long)]
    pub goal: Option<String>,
    #[arg(long)]
    pub start: Option<String>,
    #[arg(long)]
    pub end: Option<String>,
}

#[derive(Debug, Clone, Args)]
pub struct SprintStartArgs {
    pub sprint_id: u64,
    #[arg(long)]
    pub start: String,
    #[arg(long)]
    pub end: String,
    #[arg(long)]
    pub name: Option<String>,
    #[arg(long)]
    pub goal: Option<String>,
}

#[derive(Debug, Clone, Copy, ValueEnum)]
pub enum SprintState {
    Active,
    Future,
    Closed,
}

#[derive(Debug, Clone, Copy)]
pub enum SprintSelector {
    Current,
    Previous,
    Next,
}

impl SprintState {
    pub fn as_str(self) -> &'static str {
        match self {
            Self::Active => "active",
            Self::Future => "future",
            Self::Closed => "closed",
        }
    }
}

pub async fn execute(command: SprintCommands, global: &GlobalArgs) -> Result<()> {
    match command {
        SprintCommands::List(args) => list(args, global).await,
        SprintCommands::View { sprint_id } => view(sprint_id, global).await,
        SprintCommands::Current { board } => selected(board, SprintSelector::Current, global).await,
        SprintCommands::Previous { board } => {
            selected(board, SprintSelector::Previous, global).await
        }
        SprintCommands::Create(args) => create(args, global).await,
        SprintCommands::Start(args) => start(args, global).await,
        SprintCommands::Close { sprint_id } => close(sprint_id, global).await,
        SprintCommands::AddIssues { sprint_id, issues } => {
            add_issues(sprint_id, issues, global).await
        }
        SprintCommands::RemoveIssues { sprint_id, issues } => {
            remove_issues(sprint_id, issues, global).await
        }
    }
}

fn client(global: &GlobalArgs) -> Result<JiraClient> {
    JiraClient::new_with_options(resolve_auth(global)?, global.debug_curl, global.retry_max)
}

async fn list(args: SprintListArgs, global: &GlobalArgs) -> Result<()> {
    let client = client(global)?;
    let board_id = resolve_board_id(global, &client, args.board)?;
    let sprints =
        endpoints::list_sprints(&client, board_id, args.state.map(SprintState::as_str)).await?;
    if let Ok(mut store) = CacheStore::open(global) {
        let namespace = CacheNamespace {
            profile: client.profile_name().to_string(),
            site: client.site().to_string(),
        };
        let _ = store.upsert_sprints(&namespace, board_id, &values_array(sprints.clone()));
    }
    print_value(&sprints, ResponseMeta::from_global(global), global)
}

async fn view(sprint_id: u64, global: &GlobalArgs) -> Result<()> {
    let client = client(global)?;
    let sprint = endpoints::get_sprint(&client, sprint_id).await?;
    print_value(&sprint, ResponseMeta::from_global(global), global)
}

async fn selected(board: Option<u64>, selector: SprintSelector, global: &GlobalArgs) -> Result<()> {
    let client = client(global)?;
    let board_id = resolve_board_id(global, &client, board)?;
    let sprint = resolve_sprint(&client, board_id, selector).await?;
    print_value(&sprint, ResponseMeta::from_global(global), global)
}

async fn create(args: SprintCreateArgs, global: &GlobalArgs) -> Result<()> {
    let client = client(global)?;
    let board_id = resolve_board_id(global, &client, args.board)?;
    let mut body = json!({
        "originBoardId": board_id,
        "name": args.name,
    });
    if let Some(goal) = args.goal {
        body["goal"] = json!(goal);
    }
    if let Some(start) = args.start {
        body["startDate"] = json!(start);
    }
    if let Some(end) = args.end {
        body["endDate"] = json!(end);
    }
    if global.dry_run {
        return print_value(
            &json!({"method": "POST", "path": "/rest/agile/1.0/sprint", "body": body}),
            ResponseMeta::from_global(global),
            global,
        );
    }
    let sprint = endpoints::create_sprint(&client, body).await?;
    print_value(&sprint, ResponseMeta::from_global(global), global)
}

async fn start(args: SprintStartArgs, global: &GlobalArgs) -> Result<()> {
    let client = client(global)?;
    let mut body = json!({
        "state": "active",
        "startDate": args.start,
        "endDate": args.end,
    });
    if let Some(name) = args.name {
        body["name"] = json!(name);
    }
    if let Some(goal) = args.goal {
        body["goal"] = json!(goal);
    }
    let path = format!("/rest/agile/1.0/sprint/{}", args.sprint_id);
    if global.dry_run {
        return print_value(
            &json!({"method": "PUT", "path": path, "body": body}),
            ResponseMeta::from_global(global),
            global,
        );
    }
    let sprint = endpoints::update_sprint(&client, args.sprint_id, body).await?;
    print_value(&sprint, ResponseMeta::from_global(global), global)
}

async fn close(sprint_id: u64, global: &GlobalArgs) -> Result<()> {
    let client = client(global)?;
    let body = json!({"state": "closed"});
    let path = format!("/rest/agile/1.0/sprint/{sprint_id}");
    if global.dry_run {
        return print_value(
            &json!({"method": "PUT", "path": path, "body": body}),
            ResponseMeta::from_global(global),
            global,
        );
    }
    let sprint = endpoints::update_sprint(&client, sprint_id, body).await?;
    print_value(&sprint, ResponseMeta::from_global(global), global)
}

async fn add_issues(sprint_id: u64, issues: Vec<String>, global: &GlobalArgs) -> Result<()> {
    require_issues(&issues)?;
    let client = client(global)?;
    let path = format!("/rest/agile/1.0/sprint/{sprint_id}/issue");
    if global.dry_run {
        return print_value(
            &json!({"method": "POST", "path": path, "body": {"issues": issues}}),
            ResponseMeta::from_global(global),
            global,
        );
    }
    let response = endpoints::add_issues_to_sprint(&client, sprint_id, &issues).await?;
    print_value(
        &json!({"sprint_id": sprint_id, "issues": issues, "response": response}),
        ResponseMeta::from_global(global),
        global,
    )
}

async fn remove_issues(sprint_id: u64, issues: Vec<String>, global: &GlobalArgs) -> Result<()> {
    require_issues(&issues)?;
    let client = client(global)?;
    if global.dry_run {
        return print_value(
            &json!({"method": "POST", "path": "/rest/agile/1.0/backlog/issue", "body": {"issues": issues}}),
            ResponseMeta::from_global(global),
            global,
        );
    }
    let response = endpoints::remove_issues_from_sprint(&client, &issues).await?;
    print_value(
        &json!({"sprint_id": sprint_id, "issues": issues, "response": response}),
        ResponseMeta::from_global(global),
        global,
    )
}

pub fn resolve_board_id(
    global: &GlobalArgs,
    client: &JiraClient,
    explicit_board: Option<u64>,
) -> Result<u64> {
    if let Some(board_id) = explicit_board {
        return Ok(board_id);
    }

    let config = AppConfig::load(global.config_path.as_deref())?;
    let profile = config.active_profile(global.profile.as_deref());
    if let Some(board_id) = profile.as_ref().and_then(|profile| profile.default_board) {
        return Ok(board_id);
    }

    let Some(default_project) = profile
        .as_ref()
        .and_then(|profile| profile.default_project.clone())
    else {
        return Err(JiraCliError::validation(
            "board is required; pass --board or configure default_board/default_project",
        ));
    };
    let store = CacheStore::open(global)?;
    let namespace = CacheNamespace {
        profile: client.profile_name().to_string(),
        site: client.site().to_string(),
    };
    let candidates = store.cached_boards_for_project(&namespace, &default_project)?;
    match candidates.as_slice() {
        [(id, _, _)] => Ok(*id),
        [] => Err(JiraCliError::validation(format!(
            "no cached boards found for project `{default_project}`; run `jira cache refresh boards --project {default_project}` or pass --board"
        ))),
        _ => {
            let rendered = candidates
                .iter()
                .map(|(id, name, kind)| format!("{id}: {name} ({kind})"))
                .collect::<Vec<_>>()
                .join(", ");
            Err(JiraCliError::validation(format!(
                "multiple cached boards match project `{default_project}`; pass --board. Candidates: {rendered}"
            )))
        }
    }
}

pub async fn resolve_sprint(
    client: &JiraClient,
    board_id: u64,
    selector: SprintSelector,
) -> Result<Value> {
    let state = match selector {
        SprintSelector::Current => "active",
        SprintSelector::Previous => "closed",
        SprintSelector::Next => "future",
    };
    let mut sprints = values_array(endpoints::list_sprints(client, board_id, Some(state)).await?);
    if sprints.is_empty() {
        return Err(JiraCliError::not_found(format!(
            "no {state} sprint found for board {board_id}"
        )));
    }

    match selector {
        SprintSelector::Current => {
            if sprints.len() == 1 {
                Ok(sprints.remove(0))
            } else {
                let candidates = sprint_candidates(&sprints);
                Err(JiraCliError::validation(format!(
                    "multiple active sprints found for board {board_id}; candidates: {candidates}"
                )))
            }
        }
        SprintSelector::Next => {
            sprints.sort_by_key(|sprint| {
                (
                    sprint
                        .get("startDate")
                        .and_then(Value::as_str)
                        .unwrap_or("9999")
                        .to_string(),
                    sprint.get("id").and_then(Value::as_u64).unwrap_or(u64::MAX),
                )
            });
            Ok(sprints.remove(0))
        }
        SprintSelector::Previous => {
            sprints.sort_by_key(|sprint| {
                (
                    sprint
                        .get("endDate")
                        .or_else(|| sprint.get("completeDate"))
                        .and_then(Value::as_str)
                        .unwrap_or_default()
                        .to_string(),
                    sprint.get("id").and_then(Value::as_u64).unwrap_or_default(),
                )
            });
            Ok(sprints.pop().expect("checked non-empty"))
        }
    }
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

fn sprint_candidates(sprints: &[Value]) -> String {
    sprints
        .iter()
        .map(|sprint| {
            format!(
                "{} ({})",
                sprint
                    .get("name")
                    .and_then(Value::as_str)
                    .unwrap_or("<unnamed>"),
                sprint
                    .get("id")
                    .and_then(Value::as_u64)
                    .map(|id| id.to_string())
                    .unwrap_or_else(|| "?".to_string())
            )
        })
        .collect::<Vec<_>>()
        .join(", ")
}

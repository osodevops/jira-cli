use crate::api::{endpoints, JiraClient};
use crate::auth::resolve_auth;
use crate::cache::{values_array, CacheNamespace, CacheStore};
use crate::cli::common::confirm_or_abort;
use crate::cli::GlobalArgs;
use crate::config::AppConfig;
use crate::error::{JiraCliError, Result};
use crate::output::{print_value, ResponseMeta};
use clap::{Args, Subcommand, ValueEnum};
use serde_json::{json, Value};
use std::collections::BTreeMap;

#[derive(Debug, Clone, Subcommand)]
pub enum CacheCommands {
    /// Show cache path, schema, counts, and refresh state
    Info,
    /// Print the SQLite cache path
    Path,
    /// Refresh cached Jira metadata
    Refresh(CacheRefreshArgs),
    /// Clear all cached metadata
    Clear {
        #[arg(long)]
        yes: bool,
    },
}

#[derive(Debug, Clone, Args)]
pub struct CacheRefreshArgs {
    #[arg(value_enum)]
    pub resource: Option<CacheResource>,
    #[arg(long)]
    pub project: Option<String>,
    #[arg(long)]
    pub board: Vec<u64>,
    #[arg(long)]
    pub sprint_state: Option<String>,
    #[arg(long, default_value = "")]
    pub user_query: String,
    #[arg(long)]
    pub force: bool,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord, ValueEnum)]
pub enum CacheResource {
    All,
    Projects,
    Fields,
    Users,
    Boards,
    Sprints,
    Epics,
}

pub async fn execute(command: CacheCommands, global: &GlobalArgs) -> Result<()> {
    match command {
        CacheCommands::Info => info(global),
        CacheCommands::Path => path(global),
        CacheCommands::Refresh(args) => refresh(args, global).await,
        CacheCommands::Clear { yes } => clear(yes, global),
    }
}

fn info(global: &GlobalArgs) -> Result<()> {
    let config = AppConfig::load(global.config_path.as_deref())?;
    let store = CacheStore::open(global)?;
    let data = store.info(
        config.config_file.cache.enabled,
        config.config_file.cache.ttl_seconds,
    )?;
    print_value(&data, ResponseMeta::from_global(global), global)
}

fn path(global: &GlobalArgs) -> Result<()> {
    let store = CacheStore::open(global)?;
    print_value(
        &json!({"path": store.path()}),
        ResponseMeta::from_global(global),
        global,
    )
}

fn clear(yes: bool, global: &GlobalArgs) -> Result<()> {
    confirm_or_abort("Clear Jira metadata cache", yes, global.no_input)?;
    let store = CacheStore::open(global)?;
    store.clear()?;
    print_value(
        &json!({"cleared": true, "path": store.path()}),
        ResponseMeta::from_global(global),
        global,
    )
}

async fn refresh(args: CacheRefreshArgs, global: &GlobalArgs) -> Result<()> {
    let config = AppConfig::load(global.config_path.as_deref())?;
    if !config.config_file.cache.enabled && !args.force {
        return Err(JiraCliError::validation(
            "cache is disabled in config; pass --force to refresh anyway",
        ));
    }

    let auth = resolve_auth(global)?;
    let namespace = CacheNamespace::from_auth(&auth);
    let client = JiraClient::new_with_options(auth, global.debug_curl, global.retry_max)?;
    let mut store = CacheStore::open(global)?;
    let mut counts = BTreeMap::new();
    let resources = resources_to_refresh(args.resource);

    if resources.contains(&CacheResource::Projects) {
        let projects = values_array(endpoints::list_projects(&client).await?);
        counts.insert(
            "projects",
            json!(store.upsert_projects(&namespace, &projects)?),
        );
    }

    if resources.contains(&CacheResource::Fields) {
        let fields = values_array(endpoints::list_fields(&client).await?);
        counts.insert("fields", json!(store.upsert_fields(&namespace, &fields)?));
    }

    if resources.contains(&CacheResource::Users) {
        let users = values_array(endpoints::search_users(&client, &args.user_query).await?);
        counts.insert("users", json!(store.upsert_users(&namespace, &users)?));
    }

    if resources.contains(&CacheResource::Boards) {
        let boards = values_array(endpoints::list_boards(&client, args.project.as_deref()).await?);
        counts.insert("boards", json!(store.upsert_boards(&namespace, &boards)?));
    }

    if resources.contains(&CacheResource::Sprints) {
        let board_ids = board_ids(&args, &mut store, &namespace, &client).await?;
        let mut total = 0_usize;
        for board_id in board_ids {
            let sprints = values_array(
                endpoints::list_sprints(&client, board_id, args.sprint_state.as_deref()).await?,
            );
            total += store.upsert_sprints(&namespace, board_id, &sprints)?;
        }
        counts.insert("sprints", json!(total));
    }

    if resources.contains(&CacheResource::Epics) {
        let board_ids = board_ids(&args, &mut store, &namespace, &client).await?;
        let mut total = 0_usize;
        for board_id in board_ids {
            let epics = values_array(endpoints::list_epics(&client, board_id).await?);
            total += store.upsert_epics(&namespace, &epics)?;
        }
        counts.insert("epics", json!(total));
    }

    store.mark_refresh(&namespace)?;
    print_value(
        &json!({
            "profile": namespace.profile,
            "site": namespace.site,
            "path": store.path(),
            "refreshed": Value::Object(counts.into_iter().map(|(key, value)| (key.to_string(), value)).collect()),
        }),
        ResponseMeta::from_global(global),
        global,
    )
}

async fn board_ids(
    args: &CacheRefreshArgs,
    store: &mut CacheStore,
    namespace: &CacheNamespace,
    client: &JiraClient,
) -> Result<Vec<u64>> {
    if !args.board.is_empty() {
        return Ok(args.board.clone());
    }
    let cached = store.cached_board_ids(namespace)?;
    if !cached.is_empty() {
        return Ok(cached);
    }
    let boards = values_array(endpoints::list_boards(client, args.project.as_deref()).await?);
    store.upsert_boards(namespace, &boards)?;
    let ids = store.cached_board_ids(namespace)?;
    if ids.is_empty() {
        return Err(JiraCliError::validation(
            "no boards were found; pass --board or refresh boards for the profile",
        ));
    }
    Ok(ids)
}

fn resources_to_refresh(resource: Option<CacheResource>) -> Vec<CacheResource> {
    match resource.unwrap_or(CacheResource::All) {
        CacheResource::All => vec![
            CacheResource::Projects,
            CacheResource::Fields,
            CacheResource::Users,
            CacheResource::Boards,
            CacheResource::Sprints,
            CacheResource::Epics,
        ],
        resource => vec![resource],
    }
}

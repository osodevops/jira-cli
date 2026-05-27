use crate::auth::AuthContext;
use crate::cli::GlobalArgs;
use crate::config::{default_cache_dir, AppConfig};
use crate::error::{JiraCliError, Result};
use chrono::Utc;
use rusqlite::{params, Connection};
use serde_json::{json, Value};
use std::path::PathBuf;
use std::time::Duration;

pub const SCHEMA_VERSION: i64 = 1;

#[derive(Debug, Clone)]
pub struct CacheNamespace {
    pub profile: String,
    pub site: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CompletionKind {
    Project,
    Field,
    User,
    Board,
    Sprint,
    Status,
}

#[derive(Debug, Clone)]
pub struct CompletionCandidate {
    pub value: String,
    pub description: Option<String>,
}

pub struct CacheStore {
    path: PathBuf,
    conn: Connection,
}

impl CacheNamespace {
    pub fn from_auth(auth: &AuthContext) -> Self {
        Self {
            profile: auth.profile_name.clone(),
            site: auth.site.clone(),
        }
    }

    pub fn from_global(global: &GlobalArgs) -> Result<Self> {
        let config = AppConfig::load(global.config_path.as_deref())?;
        let profile_name = config
            .active_profile_name(global.profile.as_deref())
            .unwrap_or_else(|| "default".to_string());
        let profile = config.active_profile(Some(&profile_name));
        let site = global
            .site
            .clone()
            .or_else(|| std::env::var("JIRA_SITE").ok())
            .or_else(|| profile.as_ref().map(|profile| profile.site.clone()))
            .filter(|site| !site.is_empty())
            .unwrap_or_default();

        Ok(Self {
            profile: profile_name,
            site: crate::auth::normalize_site(&site),
        })
    }
}

impl CacheStore {
    pub fn open(global: &GlobalArgs) -> Result<Self> {
        let path = cache_path(global)?;
        if let Some(parent) = path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let conn = Connection::open(&path)?;
        conn.busy_timeout(Duration::from_secs(5))?;
        let store = Self { path, conn };
        store.migrate()?;
        Ok(store)
    }

    pub fn path(&self) -> &PathBuf {
        &self.path
    }

    pub fn clear(&self) -> Result<()> {
        for table in [
            "metadata_state",
            "projects",
            "fields",
            "users",
            "transitions",
            "boards",
            "sprints",
            "epics",
        ] {
            self.conn.execute(&format!("DELETE FROM {table}"), [])?;
        }
        Ok(())
    }

    pub fn info(&self, enabled: bool, ttl_seconds: u64) -> Result<Value> {
        let tables = [
            "metadata_state",
            "projects",
            "fields",
            "users",
            "transitions",
            "boards",
            "sprints",
            "epics",
        ];
        let mut counts = serde_json::Map::new();
        for table in tables {
            let count: i64 =
                self.conn
                    .query_row(&format!("SELECT COUNT(*) FROM {table}"), [], |row| {
                        row.get(0)
                    })?;
            counts.insert(table.to_string(), json!(count));
        }
        let state = self.load_metadata_state()?;
        Ok(json!({
            "path": self.path,
            "enabled": enabled,
            "ttl_seconds": ttl_seconds,
            "schema_version": SCHEMA_VERSION,
            "counts": counts,
            "state": state,
        }))
    }

    pub fn mark_refresh(&self, namespace: &CacheNamespace) -> Result<()> {
        self.conn.execute(
            r#"
            INSERT INTO metadata_state(profile, site, schema_version, last_refresh_at)
            VALUES (?1, ?2, ?3, ?4)
            ON CONFLICT(profile, site) DO UPDATE SET
              schema_version = excluded.schema_version,
              last_refresh_at = excluded.last_refresh_at
            "#,
            params![
                namespace.profile,
                namespace.site,
                SCHEMA_VERSION,
                now_string()
            ],
        )?;
        Ok(())
    }

    pub fn upsert_projects(
        &mut self,
        namespace: &CacheNamespace,
        projects: &[Value],
    ) -> Result<usize> {
        let tx = self.conn.transaction()?;
        let now = now_string();
        let mut count = 0;
        {
            let mut statement = tx.prepare(
                r#"
                INSERT INTO projects(profile, site, id, key, name, type, raw_json, updated_at)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                ON CONFLICT(profile, site, key) DO UPDATE SET
                  id = excluded.id,
                  name = excluded.name,
                  type = excluded.type,
                  raw_json = excluded.raw_json,
                  updated_at = excluded.updated_at
                "#,
            )?;
            for project in projects {
                let Some(key) = project.get("key").and_then(Value::as_str) else {
                    continue;
                };
                statement.execute(params![
                    namespace.profile,
                    namespace.site,
                    value_string(project, "id"),
                    key,
                    value_string(project, "name"),
                    value_string(project, "projectTypeKey"),
                    serde_json::to_string(project)?,
                    now,
                ])?;
                count += 1;
            }
        }
        tx.commit()?;
        Ok(count)
    }

    pub fn upsert_fields(&mut self, namespace: &CacheNamespace, fields: &[Value]) -> Result<usize> {
        let tx = self.conn.transaction()?;
        let now = now_string();
        let mut count = 0;
        {
            let mut statement = tx.prepare(
                r#"
                INSERT INTO fields(profile, site, id, name, custom, schema_type, raw_json, updated_at)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                ON CONFLICT(profile, site, id) DO UPDATE SET
                  name = excluded.name,
                  custom = excluded.custom,
                  schema_type = excluded.schema_type,
                  raw_json = excluded.raw_json,
                  updated_at = excluded.updated_at
                "#,
            )?;
            for field in fields {
                let Some(id) = field.get("id").and_then(Value::as_str) else {
                    continue;
                };
                statement.execute(params![
                    namespace.profile,
                    namespace.site,
                    id,
                    value_string(field, "name"),
                    field
                        .get("custom")
                        .and_then(Value::as_bool)
                        .unwrap_or(false),
                    field
                        .get("schema")
                        .and_then(|schema| schema.get("type"))
                        .and_then(Value::as_str)
                        .unwrap_or_default(),
                    serde_json::to_string(field)?,
                    now,
                ])?;
                count += 1;
            }
        }
        tx.commit()?;
        Ok(count)
    }

    pub fn upsert_users(&mut self, namespace: &CacheNamespace, users: &[Value]) -> Result<usize> {
        let tx = self.conn.transaction()?;
        let now = now_string();
        let mut count = 0;
        {
            let mut statement = tx.prepare(
                r#"
                INSERT INTO users(profile, site, account_id, display_name, email, active, raw_json, updated_at)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                ON CONFLICT(profile, site, account_id) DO UPDATE SET
                  display_name = excluded.display_name,
                  email = excluded.email,
                  active = excluded.active,
                  raw_json = excluded.raw_json,
                  updated_at = excluded.updated_at
                "#,
            )?;
            for user in users {
                let Some(account_id) = user.get("accountId").and_then(Value::as_str) else {
                    continue;
                };
                statement.execute(params![
                    namespace.profile,
                    namespace.site,
                    account_id,
                    value_string(user, "displayName"),
                    value_string(user, "emailAddress"),
                    user.get("active").and_then(Value::as_bool).unwrap_or(true),
                    serde_json::to_string(user)?,
                    now,
                ])?;
                count += 1;
            }
        }
        tx.commit()?;
        Ok(count)
    }

    pub fn upsert_boards(&mut self, namespace: &CacheNamespace, boards: &[Value]) -> Result<usize> {
        let tx = self.conn.transaction()?;
        let now = now_string();
        let mut count = 0;
        {
            let mut statement = tx.prepare(
                r#"
                INSERT INTO boards(profile, site, id, name, type, project_key, raw_json, updated_at)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                ON CONFLICT(profile, site, id) DO UPDATE SET
                  name = excluded.name,
                  type = excluded.type,
                  project_key = excluded.project_key,
                  raw_json = excluded.raw_json,
                  updated_at = excluded.updated_at
                "#,
            )?;
            for board in boards {
                let Some(id) = board.get("id").and_then(Value::as_i64) else {
                    continue;
                };
                statement.execute(params![
                    namespace.profile,
                    namespace.site,
                    id,
                    value_string(board, "name"),
                    value_string(board, "type"),
                    board
                        .get("location")
                        .and_then(|location| location.get("projectKey"))
                        .and_then(Value::as_str)
                        .unwrap_or_default(),
                    serde_json::to_string(board)?,
                    now,
                ])?;
                count += 1;
            }
        }
        tx.commit()?;
        Ok(count)
    }

    pub fn upsert_sprints(
        &mut self,
        namespace: &CacheNamespace,
        board_id: u64,
        sprints: &[Value],
    ) -> Result<usize> {
        let tx = self.conn.transaction()?;
        let now = now_string();
        let mut count = 0;
        {
            let mut statement = tx.prepare(
                r#"
                INSERT INTO sprints(profile, site, id, board_id, name, state, start_date, end_date, raw_json, updated_at)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8, ?9, ?10)
                ON CONFLICT(profile, site, id) DO UPDATE SET
                  board_id = excluded.board_id,
                  name = excluded.name,
                  state = excluded.state,
                  start_date = excluded.start_date,
                  end_date = excluded.end_date,
                  raw_json = excluded.raw_json,
                  updated_at = excluded.updated_at
                "#,
            )?;
            for sprint in sprints {
                let Some(id) = sprint.get("id").and_then(Value::as_i64) else {
                    continue;
                };
                let source_board_id = sprint
                    .get("originBoardId")
                    .and_then(Value::as_u64)
                    .unwrap_or(board_id);
                statement.execute(params![
                    namespace.profile,
                    namespace.site,
                    id,
                    source_board_id as i64,
                    value_string(sprint, "name"),
                    value_string(sprint, "state"),
                    value_string(sprint, "startDate"),
                    value_string(sprint, "endDate"),
                    serde_json::to_string(sprint)?,
                    now,
                ])?;
                count += 1;
            }
        }
        tx.commit()?;
        Ok(count)
    }

    pub fn upsert_epics(&mut self, namespace: &CacheNamespace, epics: &[Value]) -> Result<usize> {
        let tx = self.conn.transaction()?;
        let now = now_string();
        let mut count = 0;
        {
            let mut statement = tx.prepare(
                r#"
                INSERT INTO epics(profile, site, id, key, name, done, raw_json, updated_at)
                VALUES (?1, ?2, ?3, ?4, ?5, ?6, ?7, ?8)
                ON CONFLICT(profile, site, key) DO UPDATE SET
                  id = excluded.id,
                  name = excluded.name,
                  done = excluded.done,
                  raw_json = excluded.raw_json,
                  updated_at = excluded.updated_at
                "#,
            )?;
            for epic in epics {
                let key = epic
                    .get("key")
                    .and_then(Value::as_str)
                    .or_else(|| epic.get("id").and_then(Value::as_str))
                    .unwrap_or_default();
                if key.is_empty() {
                    continue;
                }
                statement.execute(params![
                    namespace.profile,
                    namespace.site,
                    value_string(epic, "id"),
                    key,
                    value_string(epic, "name")
                        .or_else(|| value_string(epic, "summary"))
                        .unwrap_or_default(),
                    epic.get("done").and_then(Value::as_bool).unwrap_or(false),
                    serde_json::to_string(epic)?,
                    now,
                ])?;
                count += 1;
            }
        }
        tx.commit()?;
        Ok(count)
    }

    pub fn completion_candidates(
        &self,
        namespace: &CacheNamespace,
        kind: CompletionKind,
        prefix: Option<&str>,
        limit: usize,
    ) -> Result<Vec<CompletionCandidate>> {
        let limit = limit.max(1) as i64;
        let prefix = prefix.unwrap_or_default().to_ascii_lowercase();
        let like = format!("{prefix}%");
        let contains = format!("%{prefix}%");
        match kind {
            CompletionKind::Project => self.query_pairs(
                "SELECT key, name FROM projects WHERE profile = ?1 AND site = ?2 AND (lower(key) LIKE ?3 OR lower(name) LIKE ?4) ORDER BY key LIMIT ?5",
                namespace,
                &like,
                &contains,
                limit,
            ),
            CompletionKind::Field => self.query_pairs(
                "SELECT name, id FROM fields WHERE profile = ?1 AND site = ?2 AND (lower(name) LIKE ?3 OR lower(id) LIKE ?4) ORDER BY name LIMIT ?5",
                namespace,
                &like,
                &contains,
                limit,
            ),
            CompletionKind::User => self.query_pairs(
                "SELECT account_id, display_name FROM users WHERE profile = ?1 AND site = ?2 AND (lower(account_id) LIKE ?3 OR lower(display_name) LIKE ?4) ORDER BY display_name LIMIT ?5",
                namespace,
                &like,
                &contains,
                limit,
            ),
            CompletionKind::Board => self.query_pairs(
                "SELECT CAST(id AS TEXT), name FROM boards WHERE profile = ?1 AND site = ?2 AND (CAST(id AS TEXT) LIKE ?3 OR lower(name) LIKE ?4) ORDER BY name LIMIT ?5",
                namespace,
                &like,
                &contains,
                limit,
            ),
            CompletionKind::Sprint => self.query_pairs(
                "SELECT CAST(id AS TEXT), name FROM sprints WHERE profile = ?1 AND site = ?2 AND (CAST(id AS TEXT) LIKE ?3 OR lower(name) LIKE ?4) ORDER BY state, name LIMIT ?5",
                namespace,
                &like,
                &contains,
                limit,
            ),
            CompletionKind::Status => self.query_pairs(
                "SELECT DISTINCT to_status, name FROM transitions WHERE profile = ?1 AND site = ?2 AND lower(to_status) LIKE ?3 ORDER BY to_status LIMIT ?5",
                namespace,
                &like,
                &contains,
                limit,
            ),
        }
    }

    pub fn resolve_field_name(&self, namespace: &CacheNamespace, raw: &str) -> Result<String> {
        if is_explicit_field_id(raw) || is_builtin_field(raw) {
            return Ok(raw.to_string());
        }

        let matches = self
            .query_field_matches(namespace, raw)?
            .into_iter()
            .collect::<Vec<_>>();
        match matches.as_slice() {
            [(id, _name)] => Ok(id.clone()),
            [] => {
                if raw
                    .chars()
                    .all(|ch| ch.is_ascii_alphanumeric() || ch == '_' || ch == '-')
                {
                    Ok(raw.to_string())
                } else {
                    Err(JiraCliError::validation(format!(
                        "field `{raw}` was not found in the cache; run `jira cache refresh fields` or use a customfield_* id"
                    )))
                }
            }
            _ => {
                let candidates = matches
                    .iter()
                    .map(|(id, name)| format!("{name} ({id})"))
                    .collect::<Vec<_>>()
                    .join(", ");
                Err(JiraCliError::validation(format!(
                    "field `{raw}` is ambiguous; candidates: {candidates}"
                )))
            }
        }
    }

    pub fn cached_board_ids(&self, namespace: &CacheNamespace) -> Result<Vec<u64>> {
        let mut statement = self
            .conn
            .prepare("SELECT id FROM boards WHERE profile = ?1 AND site = ?2 ORDER BY name")?;
        let rows = statement.query_map(params![namespace.profile, namespace.site], |row| {
            let id: i64 = row.get(0)?;
            Ok(id as u64)
        })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(JiraCliError::from)
    }

    pub fn cached_boards_for_project(
        &self,
        namespace: &CacheNamespace,
        project_key: &str,
    ) -> Result<Vec<(u64, String, String)>> {
        let mut statement = self.conn.prepare(
            "SELECT id, name, type FROM boards WHERE profile = ?1 AND site = ?2 AND project_key = ?3 ORDER BY name",
        )?;
        let rows = statement.query_map(
            params![namespace.profile, namespace.site, project_key],
            |row| {
                let id: i64 = row.get(0)?;
                Ok((id as u64, row.get(1)?, row.get(2)?))
            },
        )?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(JiraCliError::from)
    }

    fn migrate(&self) -> Result<()> {
        let current: i64 = self
            .conn
            .query_row("PRAGMA user_version", [], |row| row.get(0))?;
        if current > SCHEMA_VERSION {
            return Err(JiraCliError::config(format!(
                "cache schema version {current} is newer than this binary supports ({SCHEMA_VERSION})"
            )));
        }
        self.conn.execute_batch(
            r#"
            CREATE TABLE IF NOT EXISTS metadata_state (
              profile TEXT NOT NULL,
              site TEXT NOT NULL,
              schema_version INTEGER NOT NULL,
              last_refresh_at TEXT NOT NULL,
              PRIMARY KEY(profile, site)
            );
            CREATE TABLE IF NOT EXISTS projects (
              profile TEXT NOT NULL,
              site TEXT NOT NULL,
              id TEXT,
              key TEXT NOT NULL,
              name TEXT,
              type TEXT,
              raw_json TEXT NOT NULL,
              updated_at TEXT NOT NULL,
              PRIMARY KEY(profile, site, key)
            );
            CREATE TABLE IF NOT EXISTS fields (
              profile TEXT NOT NULL,
              site TEXT NOT NULL,
              id TEXT NOT NULL,
              name TEXT NOT NULL,
              custom INTEGER NOT NULL DEFAULT 0,
              schema_type TEXT,
              raw_json TEXT NOT NULL,
              updated_at TEXT NOT NULL,
              PRIMARY KEY(profile, site, id)
            );
            CREATE INDEX IF NOT EXISTS idx_fields_name ON fields(profile, site, lower(name));
            CREATE TABLE IF NOT EXISTS users (
              profile TEXT NOT NULL,
              site TEXT NOT NULL,
              account_id TEXT NOT NULL,
              display_name TEXT,
              email TEXT,
              active INTEGER NOT NULL DEFAULT 1,
              raw_json TEXT NOT NULL,
              updated_at TEXT NOT NULL,
              PRIMARY KEY(profile, site, account_id)
            );
            CREATE TABLE IF NOT EXISTS transitions (
              profile TEXT NOT NULL,
              site TEXT NOT NULL,
              issue_type_or_key TEXT NOT NULL,
              id TEXT NOT NULL,
              name TEXT NOT NULL,
              to_status TEXT,
              raw_json TEXT NOT NULL,
              updated_at TEXT NOT NULL,
              PRIMARY KEY(profile, site, issue_type_or_key, id)
            );
            CREATE TABLE IF NOT EXISTS boards (
              profile TEXT NOT NULL,
              site TEXT NOT NULL,
              id INTEGER NOT NULL,
              name TEXT NOT NULL,
              type TEXT,
              project_key TEXT,
              raw_json TEXT NOT NULL,
              updated_at TEXT NOT NULL,
              PRIMARY KEY(profile, site, id)
            );
            CREATE TABLE IF NOT EXISTS sprints (
              profile TEXT NOT NULL,
              site TEXT NOT NULL,
              id INTEGER NOT NULL,
              board_id INTEGER NOT NULL,
              name TEXT NOT NULL,
              state TEXT,
              start_date TEXT,
              end_date TEXT,
              raw_json TEXT NOT NULL,
              updated_at TEXT NOT NULL,
              PRIMARY KEY(profile, site, id)
            );
            CREATE TABLE IF NOT EXISTS epics (
              profile TEXT NOT NULL,
              site TEXT NOT NULL,
              id TEXT,
              key TEXT NOT NULL,
              name TEXT,
              done INTEGER NOT NULL DEFAULT 0,
              raw_json TEXT NOT NULL,
              updated_at TEXT NOT NULL,
              PRIMARY KEY(profile, site, key)
            );
            PRAGMA user_version = 1;
            "#,
        )?;
        Ok(())
    }

    fn load_metadata_state(&self) -> Result<Value> {
        let mut statement = self.conn.prepare(
            "SELECT profile, site, schema_version, last_refresh_at FROM metadata_state ORDER BY profile, site",
        )?;
        let rows = statement.query_map([], |row| {
            Ok(json!({
                "profile": row.get::<_, String>(0)?,
                "site": row.get::<_, String>(1)?,
                "schema_version": row.get::<_, i64>(2)?,
                "last_refresh_at": row.get::<_, String>(3)?,
            }))
        })?;
        let values = rows
            .collect::<std::result::Result<Vec<_>, _>>()
            .map_err(JiraCliError::from)?;
        Ok(Value::Array(values))
    }

    fn query_pairs(
        &self,
        sql: &str,
        namespace: &CacheNamespace,
        prefix_like: &str,
        contains_like: &str,
        limit: i64,
    ) -> Result<Vec<CompletionCandidate>> {
        let mut statement = self.conn.prepare(sql)?;
        let rows = statement.query_map(
            params![
                namespace.profile,
                namespace.site,
                prefix_like,
                contains_like,
                limit
            ],
            |row| {
                Ok(CompletionCandidate {
                    value: row.get(0)?,
                    description: row.get::<_, Option<String>>(1)?,
                })
            },
        )?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(JiraCliError::from)
    }

    fn query_field_matches(
        &self,
        namespace: &CacheNamespace,
        raw: &str,
    ) -> Result<Vec<(String, String)>> {
        let lower = raw.to_ascii_lowercase();
        let mut statement = self.conn.prepare(
            "SELECT id, name FROM fields WHERE profile = ?1 AND site = ?2 AND (lower(id) = ?3 OR lower(name) = ?3)",
        )?;
        let rows = statement
            .query_map(params![namespace.profile, namespace.site, lower], |row| {
                Ok((row.get(0)?, row.get(1)?))
            })?;
        rows.collect::<std::result::Result<Vec<_>, _>>()
            .map_err(JiraCliError::from)
    }
}

pub fn cache_path(global: &GlobalArgs) -> Result<PathBuf> {
    if let Ok(path) = std::env::var("JIRA_CACHE_PATH") {
        return Ok(PathBuf::from(path));
    }
    if let Some(path) = &global.config_path {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                return Ok(parent.join("cache.db"));
            }
        }
        return Ok(std::env::current_dir()?.join("cache.db"));
    }
    Ok(default_cache_dir()?.join("cache.db"))
}

fn now_string() -> String {
    Utc::now().to_rfc3339()
}

fn value_string(value: &Value, key: &str) -> Option<String> {
    value
        .get(key)
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
}

fn is_explicit_field_id(raw: &str) -> bool {
    raw.starts_with("customfield_")
}

fn is_builtin_field(raw: &str) -> bool {
    matches!(
        raw,
        "assignee"
            | "components"
            | "description"
            | "fixVersions"
            | "issuetype"
            | "labels"
            | "parent"
            | "priority"
            | "project"
            | "reporter"
            | "resolution"
            | "summary"
    )
}

pub fn values_array(value: Value) -> Vec<Value> {
    if let Some(values) = value.get("values").and_then(Value::as_array) {
        return values.clone();
    }
    value.as_array().cloned().unwrap_or_default()
}

pub fn is_cache_stale(last_refresh_at: Option<&str>, ttl_seconds: u64) -> bool {
    let Some(last_refresh_at) = last_refresh_at else {
        return true;
    };
    let Ok(last_refresh_at) = chrono::DateTime::parse_from_rfc3339(last_refresh_at) else {
        return true;
    };
    Utc::now()
        .signed_duration_since(last_refresh_at.with_timezone(&Utc))
        .num_seconds()
        > ttl_seconds as i64
}

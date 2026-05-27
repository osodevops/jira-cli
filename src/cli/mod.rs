pub mod attachment;
pub mod auth;
pub mod board;
pub mod bulk;
pub mod cache;
pub mod comment;
pub mod common;
pub mod completions;
pub mod config;
pub mod epic;
pub mod field;
pub mod issue;
pub mod project;
pub mod sprint;
pub mod user;
pub mod worklog;

use crate::error::Result;
use crate::output::OutputFormat;
use clap::{Parser, Subcommand, ValueEnum};
use std::path::PathBuf;

#[derive(Debug, Clone, Copy, PartialEq, Eq, ValueEnum)]
pub enum LogFormat {
    Text,
    Json,
}

impl std::fmt::Display for LogFormat {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            Self::Text => write!(formatter, "text"),
            Self::Json => write!(formatter, "json"),
        }
    }
}

#[derive(Parser)]
#[command(
    name = "jira",
    version = crate::VERSION,
    about = "A fast, agent-friendly CLI for Atlassian Jira Cloud",
    after_long_help = "\
GETTING STARTED:
  jira config init --site example.atlassian.net --email you@example.com
  jira auth setup-token --token $JIRA_TOKEN
  jira issue view ENG-123

ENVIRONMENT VARIABLES:
  JIRA_TOKEN              API token override for the active profile
  JIRA_TOKEN_<PROFILE>    Profile-specific API token override
  JIRA_EMAIL              Jira account email for API token auth
  JIRA_SITE               Jira Cloud site, e.g. example.atlassian.net
  JIRA_PROFILE            Named profile to use
  JIRA_OUTPUT             Output format: auto, table, json, jsonl, csv, tsv, yaml, plain
  JIRA_CONFIG             Path to config file
  JIRA_API_BASE_URL       Test/dev override for API base URL
  JIRA_OAUTH_CLIENT_ID    Atlassian OAuth 3LO client ID
  JIRA_OAUTH_CLIENT_SECRET Atlassian OAuth 3LO client secret
  JIRA_CACHE_PATH         Override SQLite cache path

EXAMPLES:
  jira issue view ENG-123 --output json
  jira issue body ENG-123 --plain
  jira issue list --jql 'project = ENG AND statusCategory != Done' --all -o jsonl
  jira comment add ENG-123 --body 'Build passed'
  jira issue create --project ENG --type Task --summary 'Ship CLI docs' --dry-run
  jira cache refresh fields
  jira sprint current --board 42
  jira bulk comment --keys ENG-123,ENG-124 --body 'Queued for triage' --dry-run
  jira worklog add ENG-123 --time-spent 1h30m --comment 'Implementation'
  jira attachment upload ENG-123 ./report.pdf
  jira completions man --dir docs/man
"
)]
pub struct Cli {
    #[command(subcommand)]
    pub command: Option<Commands>,

    #[arg(long, short, global = true, env = "JIRA_PROFILE")]
    pub profile: Option<String>,

    #[arg(long, global = true, env = "JIRA_SITE")]
    pub site: Option<String>,

    #[arg(long, short = 'o', global = true, env = "JIRA_OUTPUT")]
    pub output: Option<OutputFormat>,

    #[arg(long, global = true)]
    pub compact: bool,

    #[arg(long, short = 'F', global = true)]
    pub fields: Option<String>,

    #[arg(long, global = true)]
    pub no_color: bool,

    #[arg(long, global = true)]
    pub no_input: bool,

    #[arg(long, short = 'q', global = true)]
    pub quiet: bool,

    #[arg(long, short = 'v', action = clap::ArgAction::Count, global = true)]
    pub verbose: u8,

    #[arg(long, global = true)]
    pub dry_run: bool,

    #[arg(long, global = true)]
    pub debug_curl: bool,

    #[arg(long, global = true, env = "JIRA_CONFIG")]
    pub config: Option<PathBuf>,

    #[arg(long, global = true)]
    pub page_size: Option<u32>,

    #[arg(long, global = true)]
    pub max: Option<usize>,

    #[arg(long, global = true)]
    pub all: bool,

    #[arg(long, global = true, default_value_t = LogFormat::Text)]
    pub log_format: LogFormat,
}

#[derive(Debug, Clone)]
pub struct GlobalArgs {
    pub profile: Option<String>,
    pub site: Option<String>,
    pub output: OutputFormat,
    pub compact: bool,
    pub fields: Option<String>,
    pub no_color: bool,
    pub no_input: bool,
    pub quiet: bool,
    pub verbose: u8,
    pub dry_run: bool,
    pub debug_curl: bool,
    pub config_path: Option<PathBuf>,
    pub page_size: u32,
    pub max: Option<usize>,
    pub all: bool,
    pub retry_max: u32,
}

#[derive(Subcommand)]
pub enum Commands {
    /// Manage authentication and tokens
    Auth {
        #[command(subcommand)]
        command: auth::AuthCommands,
    },
    /// Manage local configuration
    Config {
        #[command(subcommand)]
        command: config::ConfigCommands,
    },
    /// Read and update Jira issues
    Issue {
        #[command(subcommand)]
        command: issue::IssueCommands,
    },
    /// Manage issue comments
    Comment {
        #[command(subcommand)]
        command: comment::CommentCommands,
    },
    /// Manage issue worklogs
    Worklog {
        #[command(subcommand)]
        command: worklog::WorklogCommands,
    },
    /// Manage issue attachments
    Attachment {
        #[command(subcommand)]
        command: attachment::AttachmentCommands,
    },
    /// Read project metadata
    Project {
        #[command(subcommand)]
        command: project::ProjectCommands,
    },
    /// Manage Jira Software boards
    Board {
        #[command(subcommand)]
        command: board::BoardCommands,
    },
    /// Manage Jira Software sprints
    Sprint {
        #[command(subcommand)]
        command: sprint::SprintCommands,
    },
    /// Manage Jira Software epics
    Epic {
        #[command(subcommand)]
        command: epic::EpicCommands,
    },
    /// Run safe bulk operations across many issues
    Bulk {
        #[command(subcommand)]
        command: bulk::BulkCommands,
    },
    /// Read issue field metadata
    Field {
        #[command(subcommand)]
        command: field::FieldCommands,
    },
    /// Read user metadata
    User {
        #[command(subcommand)]
        command: user::UserCommands,
    },
    /// Manage local SQLite metadata cache
    Cache {
        #[command(subcommand)]
        command: cache::CacheCommands,
    },
    /// Search issues with JQL
    Search(issue::IssueListArgs),
    /// Generate shell completions and man pages
    Completions {
        #[command(subcommand)]
        command: completions::CompletionCommands,
    },
}

pub async fn dispatch(command: Commands, global: &GlobalArgs) -> Result<()> {
    match command {
        Commands::Auth { command } => auth::execute(command, global).await,
        Commands::Config { command } => config::execute(command, global).await,
        Commands::Issue { command } => issue::execute(command, global).await,
        Commands::Comment { command } => comment::execute(command, global).await,
        Commands::Worklog { command } => worklog::execute(command, global).await,
        Commands::Attachment { command } => attachment::execute(command, global).await,
        Commands::Project { command } => project::execute(command, global).await,
        Commands::Board { command } => board::execute(command, global).await,
        Commands::Sprint { command } => sprint::execute(command, global).await,
        Commands::Epic { command } => epic::execute(command, global).await,
        Commands::Bulk { command } => bulk::execute(command, global).await,
        Commands::Field { command } => field::execute(command, global).await,
        Commands::User { command } => user::execute(command, global).await,
        Commands::Cache { command } => cache::execute(command, global).await,
        Commands::Search(args) => issue::execute(issue::IssueCommands::List(args), global).await,
        Commands::Completions { command } => completions::execute(command, global),
    }
}

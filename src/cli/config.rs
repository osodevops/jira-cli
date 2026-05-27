use crate::cli::GlobalArgs;
use crate::config::file::ConfigFile;
use crate::config::profiles::{AuthMethod, Profile};
use crate::config::AppConfig;
use crate::error::{JiraCliError, Result};
use crate::output::{print_value, ResponseMeta};
use clap::Subcommand;
use serde_json::json;

#[derive(Debug, Clone, Subcommand)]
pub enum ConfigCommands {
    /// Create a config file
    Init {
        #[arg(long, default_value = "default")]
        profile: String,
        #[arg(long, env = "JIRA_SITE")]
        site: Option<String>,
        #[arg(long, env = "JIRA_EMAIL")]
        email: Option<String>,
        #[arg(long)]
        default_project: Option<String>,
        #[arg(long)]
        default_board: Option<u64>,
        #[arg(long)]
        force: bool,
    },
    /// Show resolved config with secrets omitted
    Show,
}

pub async fn execute(command: ConfigCommands, global: &GlobalArgs) -> Result<()> {
    match command {
        ConfigCommands::Init {
            profile,
            site,
            email,
            default_project,
            default_board,
            force,
        } => {
            init(
                profile,
                site,
                email,
                default_project,
                default_board,
                force,
                global,
            )
            .await
        }
        ConfigCommands::Show => show(global).await,
    }
}

async fn init(
    profile_name: String,
    site: Option<String>,
    email: Option<String>,
    default_project: Option<String>,
    default_board: Option<u64>,
    force: bool,
    global: &GlobalArgs,
) -> Result<()> {
    let path = global
        .config_path
        .clone()
        .unwrap_or(crate::config::default_config_path()?);

    if path.exists() && !force {
        return Err(JiraCliError::validation(format!(
            "{} already exists; pass --force to overwrite",
            path.display()
        )));
    }

    let mut config_file = ConfigFile::default();
    config_file.default.active_profile = Some(profile_name.clone());
    config_file.profiles.insert(
        profile_name.clone(),
        Profile {
            site: site
                .or_else(|| global.site.clone())
                .unwrap_or_else(|| "example.atlassian.net".to_string()),
            auth_method: AuthMethod::Token,
            email,
            cloud_id: None,
            site_url: None,
            oauth_client_id: None,
            default_project,
            default_board,
            default_sprint_strategy: Some("active-only".to_string()),
            scopes: Some(vec![
                "read:jira-work".to_string(),
                "write:jira-work".to_string(),
                "read:jira-user".to_string(),
            ]),
        },
    );

    let app_config = AppConfig { path, config_file };
    app_config.save()?;

    print_value(
        &json!({"created": true, "path": app_config.path, "profile": profile_name}),
        ResponseMeta::from_global(global),
        global,
    )
}

async fn show(global: &GlobalArgs) -> Result<()> {
    let config = AppConfig::load(global.config_path.as_deref())?;
    print_value(
        &serde_json::to_value(&config.config_file)?,
        ResponseMeta::from_global(global),
        global,
    )
}

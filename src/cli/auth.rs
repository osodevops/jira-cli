use crate::api::{endpoints, JiraClient};
use crate::auth::{
    accessible_resources_url, apply_oauth_token_response, env_key, normalize_site, oauth_token_url,
    refresh_stored_token, token_store::TokenStore, token_store_dir, AuthContext, TokenSet,
};
use crate::cli::GlobalArgs;
use crate::config::profiles::AuthMethod;
use crate::config::AppConfig;
use crate::error::{JiraCliError, Result};
use crate::models::issue::normalize_user_public;
use crate::output::{print_value, ResponseMeta};
use chrono::{Duration, Utc};
use clap::{Args, Subcommand};
use serde_json::{json, Value};
use std::time::Duration as StdDuration;

#[derive(Debug, Clone, Subcommand)]
pub enum AuthCommands {
    /// Store a scoped Jira API token for the active profile
    SetupToken {
        #[arg(long, env = "JIRA_TOKEN")]
        token: Option<String>,
        #[arg(long, env = "JIRA_EMAIL")]
        email: Option<String>,
        #[arg(long, env = "JIRA_SITE")]
        site: Option<String>,
        #[arg(long)]
        token_file: Option<std::path::PathBuf>,
    },
    /// Login with Atlassian OAuth 2.0 3LO
    Login(OAuthLoginArgs),
    /// Refresh the stored OAuth token for the active profile
    Refresh,
    /// Show authentication status without printing secrets
    Status,
    /// Remove stored token for the active profile
    Logout,
    /// List profiles with stored fallback tokens
    List,
    /// Validate profile, credentials, and Jira API access
    Doctor,
    /// Placeholder for future plaintext-token migration
    Migrate,
}

#[derive(Debug, Clone, Args)]
pub struct OAuthLoginArgs {
    #[arg(long, env = "JIRA_OAUTH_CLIENT_ID")]
    pub client_id: Option<String>,
    #[arg(long, env = "JIRA_OAUTH_CLIENT_SECRET")]
    pub client_secret: Option<String>,
    #[arg(long)]
    pub code: Option<String>,
    #[arg(long)]
    pub redirect_uri: Option<String>,
    #[arg(long)]
    pub cloud_id: Option<String>,
    #[arg(long)]
    pub scopes: Option<String>,
    #[arg(long)]
    pub no_open: bool,
    #[arg(long)]
    pub callback_host: Option<String>,
    #[arg(long)]
    pub callback_port: Option<u16>,
}

pub async fn execute(command: AuthCommands, global: &GlobalArgs) -> Result<()> {
    match command {
        AuthCommands::SetupToken {
            token,
            email,
            site,
            token_file,
        } => setup_token(token, email, site, token_file, global).await,
        AuthCommands::Login(args) => login(args, global).await,
        AuthCommands::Refresh => refresh(global).await,
        AuthCommands::Status => status(global).await,
        AuthCommands::Logout => logout(global).await,
        AuthCommands::List => list(global).await,
        AuthCommands::Doctor => doctor(global).await,
        AuthCommands::Migrate => {
            let data = json!({"message": "No plaintext token migration was needed"});
            print_value(&data, ResponseMeta::from_global(global), global)
        }
    }
}

async fn login(args: OAuthLoginArgs, global: &GlobalArgs) -> Result<()> {
    let mut config = AppConfig::load(global.config_path.as_deref())?;
    let profile_name = config
        .active_profile_name(global.profile.as_deref())
        .unwrap_or_else(|| "default".to_string());
    let profile = config.active_profile(Some(&profile_name));
    let client_id = args
        .client_id
        .or_else(|| {
            profile
                .as_ref()
                .and_then(|profile| profile.oauth_client_id.clone())
        })
        .ok_or_else(|| JiraCliError::validation("provide --client-id or JIRA_OAUTH_CLIENT_ID"))?;
    let client_secret = args.client_secret.ok_or_else(|| {
        JiraCliError::validation("provide --client-secret or JIRA_OAUTH_CLIENT_SECRET")
    })?;
    let host = args
        .callback_host
        .unwrap_or_else(|| config.config_file.auth.callback_host.clone());
    let port = args
        .callback_port
        .unwrap_or(config.config_file.auth.callback_port);
    let redirect_uri = args
        .redirect_uri
        .unwrap_or_else(|| format!("http://{host}:{port}/callback"));
    let scopes = args.scopes.unwrap_or_else(|| {
        "read:jira-work write:jira-work read:jira-user offline_access".to_string()
    });
    let state = uuid::Uuid::new_v4().to_string();
    let code = if let Some(code) = args.code {
        code
    } else {
        let authorize_url = oauth_authorize_url(&client_id, &redirect_uri, &scopes, &state);
        if !args.no_open {
            let _ = open::that(&authorize_url);
        }
        eprintln!("Open this URL to authorize Jira access:\n{authorize_url}");
        wait_for_oauth_code(&host, port, &state)?
    };

    let token_value =
        exchange_authorization_code(&client_id, &client_secret, &code, &redirect_uri).await?;
    let mut token_set = TokenSet {
        token: String::new(),
        email: profile.as_ref().and_then(|profile| profile.email.clone()),
        site: profile.as_ref().map(|profile| profile.site.clone()),
        created_at: Utc::now(),
        scopes: Vec::new(),
        auth_method: AuthMethod::OAuth,
        refresh_token: None,
        expires_at: None,
        cloud_id: None,
        site_url: None,
        oauth_client_id: Some(client_id.clone()),
        oauth_client_secret: Some(client_secret),
    };
    apply_oauth_token_response(&mut token_set, &token_value)?;
    if token_set.expires_at.is_none() {
        token_set.expires_at = Some(Utc::now() + Duration::hours(1));
    }
    let resources = accessible_resources(&token_set.token).await?;
    let resource = select_resource(&resources, args.cloud_id.as_deref(), global.site.as_deref())?;
    token_set.cloud_id = resource
        .get("id")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    token_set.site_url = resource
        .get("url")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned);
    token_set.site = token_set
        .site_url
        .as_deref()
        .map(normalize_site)
        .or_else(|| profile.as_ref().map(|profile| profile.site.clone()));

    if let Some(profile) = config.config_file.profiles.get_mut(&profile_name) {
        profile.auth_method = AuthMethod::OAuth;
        profile.oauth_client_id = Some(client_id);
        profile.cloud_id = token_set.cloud_id.clone();
        profile.site_url = token_set.site_url.clone();
        if let Some(site) = &token_set.site {
            profile.site = site.clone();
        }
        profile.scopes = Some(token_set.scopes.clone());
    }
    config.save()?;

    let store = TokenStore::new(token_store_dir(global)?);
    store.save(&profile_name, &token_set)?;
    print_value(
        &json!({
            "profile": profile_name,
            "auth_method": "oauth",
            "stored": true,
            "token": token_set.redacted(),
        }),
        ResponseMeta::from_global(global),
        global,
    )
}

async fn refresh(global: &GlobalArgs) -> Result<()> {
    let config = AppConfig::load(global.config_path.as_deref())?;
    let profile_name = config
        .active_profile_name(global.profile.as_deref())
        .unwrap_or_else(|| "default".to_string());
    let store_dir = token_store_dir(global)?;
    let store = TokenStore::new(store_dir.clone());
    let token = store.load(&profile_name)?;
    let refreshed = refresh_stored_token(&profile_name, token, store_dir).await?;
    print_value(
        &json!({"profile": profile_name, "refreshed": true, "token": refreshed.redacted()}),
        ResponseMeta::from_global(global),
        global,
    )
}

async fn setup_token(
    token: Option<String>,
    email: Option<String>,
    site: Option<String>,
    token_file: Option<std::path::PathBuf>,
    global: &GlobalArgs,
) -> Result<()> {
    let config = AppConfig::load(global.config_path.as_deref())?;
    let profile = config
        .active_profile_name(global.profile.as_deref())
        .unwrap_or_else(|| "default".to_string());

    let token = match (token, token_file) {
        (Some(token), None) => token,
        (None, Some(path)) => std::fs::read_to_string(path)?.trim().to_string(),
        (Some(_), Some(_)) => {
            return Err(JiraCliError::validation(
                "use either --token or --token-file, not both",
            ));
        }
        (None, None) => {
            return Err(JiraCliError::validation(
                "provide --token, --token-file, or JIRA_TOKEN",
            ));
        }
    };

    let profile_config = config.active_profile(Some(&profile));
    let token_set = TokenSet {
        token,
        email: email
            .or_else(|| {
                profile_config
                    .as_ref()
                    .and_then(|profile| profile.email.clone())
            })
            .or_else(|| std::env::var("JIRA_EMAIL").ok()),
        site: site
            .or_else(|| global.site.clone())
            .or_else(|| profile_config.as_ref().map(|profile| profile.site.clone()))
            .or_else(|| std::env::var("JIRA_SITE").ok()),
        created_at: Utc::now(),
        scopes: profile_config
            .and_then(|profile| profile.scopes)
            .unwrap_or_default(),
        auth_method: AuthMethod::Token,
        refresh_token: None,
        expires_at: None,
        cloud_id: None,
        site_url: None,
        oauth_client_id: None,
        oauth_client_secret: None,
    };

    if token_set.email.is_none() {
        return Err(JiraCliError::validation(
            "email is required; pass --email or set JIRA_EMAIL",
        ));
    }
    if token_set.site.as_deref().unwrap_or_default().is_empty() {
        return Err(JiraCliError::validation(
            "site is required; pass --site or set JIRA_SITE",
        ));
    }

    let store = TokenStore::new(token_store_dir(global)?);
    store.save(&profile, &token_set)?;

    print_value(
        &json!({"profile": profile, "stored": true, "token": token_set.redacted()}),
        ResponseMeta::from_global(global),
        global,
    )
}

async fn status(global: &GlobalArgs) -> Result<()> {
    let config = AppConfig::load(global.config_path.as_deref())?;
    let profile = config
        .active_profile_name(global.profile.as_deref())
        .unwrap_or_else(|| "default".to_string());
    let token_env = std::env::var("JIRA_TOKEN").ok();
    let store = TokenStore::new(token_store_dir(global)?);
    let stored = store.load(&profile).ok();

    print_value(
        &json!({
            "profile": profile,
            "env_token": token_env.is_some(),
            "stored_token": stored.as_ref().map(TokenSet::redacted),
        }),
        ResponseMeta::from_global(global),
        global,
    )
}

async fn logout(global: &GlobalArgs) -> Result<()> {
    let config = AppConfig::load(global.config_path.as_deref())?;
    let profile = config
        .active_profile_name(global.profile.as_deref())
        .unwrap_or_else(|| "default".to_string());
    let store = TokenStore::new(token_store_dir(global)?);
    store.clear(&profile)?;
    print_value(
        &json!({"profile": profile, "logged_out": true}),
        ResponseMeta::from_global(global),
        global,
    )
}

async fn list(global: &GlobalArgs) -> Result<()> {
    let store = TokenStore::new(token_store_dir(global)?);
    print_value(
        &json!(store.list_profiles()),
        ResponseMeta::from_global(global),
        global,
    )
}

async fn doctor(global: &GlobalArgs) -> Result<()> {
    let config = AppConfig::load(global.config_path.as_deref())?;
    let profile_name = config
        .active_profile_name(global.profile.as_deref())
        .unwrap_or_else(|| "default".to_string());
    let profile = config.active_profile(Some(&profile_name));
    let store = TokenStore::new(token_store_dir(global)?);
    let stored = store.load(&profile_name).ok();

    let token_env_name = format!("JIRA_TOKEN_{}", env_key(&profile_name));
    let (token, token_source) = if let Ok(token) = std::env::var(&token_env_name) {
        (Some(token), Some(token_env_name.clone()))
    } else if let Ok(token) = std::env::var("JIRA_TOKEN") {
        (Some(token), Some("JIRA_TOKEN".to_string()))
    } else {
        (
            stored.as_ref().map(|token| token.token.clone()),
            stored.as_ref().map(|_| "stored token".to_string()),
        )
    };

    let (email, email_source) = if let Ok(email) = std::env::var("JIRA_EMAIL") {
        (Some(email), Some("JIRA_EMAIL".to_string()))
    } else if let Some(email) = stored.as_ref().and_then(|token| token.email.clone()) {
        (Some(email), Some("stored token".to_string()))
    } else {
        (
            profile.as_ref().and_then(|profile| profile.email.clone()),
            profile
                .as_ref()
                .and_then(|profile| profile.email.as_ref())
                .map(|_| "profile".to_string()),
        )
    };

    let (site, site_source) = if let Some(site) = global.site.clone() {
        (Some(site), Some("--site/JIRA_SITE/profile".to_string()))
    } else if let Ok(site) = std::env::var("JIRA_SITE") {
        (Some(site), Some("JIRA_SITE".to_string()))
    } else if let Some(site) = stored.as_ref().and_then(|token| token.site.clone()) {
        (Some(site), Some("stored token".to_string()))
    } else {
        (
            profile.as_ref().map(|profile| profile.site.clone()),
            profile.as_ref().map(|_| "profile".to_string()),
        )
    };

    let profile_auth_method = profile
        .as_ref()
        .map(|profile| profile.auth_method.clone())
        .unwrap_or(AuthMethod::Token);
    let stored_auth_method = stored
        .as_ref()
        .map(|token| token.auth_method.clone())
        .unwrap_or(AuthMethod::Token);
    let auth_method = if token_source
        .as_deref()
        .is_some_and(|source| source.starts_with("JIRA_TOKEN"))
    {
        AuthMethod::Token
    } else if stored.is_some() {
        stored_auth_method
    } else {
        profile_auth_method
    };
    let email_required = auth_method != AuthMethod::OAuth;
    let configured_scopes = profile
        .as_ref()
        .and_then(|profile| profile.scopes.clone())
        .or_else(|| stored.as_ref().map(|token| token.scopes.clone()))
        .unwrap_or_default();
    let recommended_scopes = vec![
        "read:jira-work",
        "write:jira-work",
        "read:jira-user",
        "read:project:jira",
        "read:field:jira",
    ];

    let mut checks = vec![
        check(
            "profile",
            true,
            json!({
                "name": profile_name,
                "configured": profile.is_some(),
                "message": if profile.is_some() {
                    "profile found"
                } else {
                    "no profile entry found; environment-only auth may still work"
                }
            }),
        ),
        check(
            "site",
            site.as_deref().is_some_and(|site| !site.trim().is_empty()),
            json!({"source": site_source, "site": site.as_deref().map(normalize_site)}),
        ),
        check(
            "email",
            !email_required
                || email
                    .as_deref()
                    .is_some_and(|email| !email.trim().is_empty()),
            json!({
                "source": email_source,
                "email_present": email.is_some(),
                "required": email_required,
            }),
        ),
        check(
            "token",
            token
                .as_deref()
                .is_some_and(|token| !token.trim().is_empty()),
            json!({"source": token_source, "token_present": token.is_some()}),
        ),
        check(
            "scope_hints",
            true,
            json!({
                "auth_method": auth_method.clone(),
                "configured_scopes": configured_scopes,
                "recommended_scopes": recommended_scopes,
                "message": "Jira API tokens do not expose scopes through this CLI; verify the token has read/write Jira work and read user permissions."
            }),
        ),
    ];

    let mut api_ok = false;
    if let (Some(site), Some(token)) = (site.clone(), token.clone()) {
        if email_required
            && !email
                .as_deref()
                .is_some_and(|email| !email.trim().is_empty())
        {
            checks.push(check(
                "api_current_user",
                false,
                json!({"message": "skipped because email is missing"}),
            ));
        } else {
            let auth = AuthContext {
                profile_name: profile_name.clone(),
                site: normalize_site(&site),
                email: email.clone().unwrap_or_default(),
                token,
                auth_method,
                cloud_id: stored
                    .as_ref()
                    .and_then(|token| token.cloud_id.clone())
                    .or_else(|| {
                        profile
                            .as_ref()
                            .and_then(|profile| profile.cloud_id.clone())
                    }),
            };
            match JiraClient::new_with_options(auth, global.debug_curl, global.retry_max) {
                Ok(client) => match endpoints::current_user(&client).await {
                    Ok(user) => {
                        api_ok = true;
                        checks.push(check(
                            "api_current_user",
                            true,
                            json!({"user": normalize_user_public(&user)}),
                        ));
                    }
                    Err(error) => checks.push(check(
                        "api_current_user",
                        false,
                        json!({"error": error.to_string(), "code": error.code()}),
                    )),
                },
                Err(error) => checks.push(check(
                    "api_current_user",
                    false,
                    json!({"error": error.to_string(), "code": error.code()}),
                )),
            }
        }
    } else {
        checks.push(check(
            "api_current_user",
            false,
            json!({"message": "skipped because site or token is missing"}),
        ));
    }

    let critical_ok = token.is_some()
        && (!email_required
            || email
                .as_deref()
                .is_some_and(|email| !email.trim().is_empty()))
        && site.as_deref().is_some_and(|site| !site.trim().is_empty())
        && api_ok;
    let data = json!({
        "ok": critical_ok,
        "profile": profile_name,
        "checks": checks,
    });

    print_value(&data, ResponseMeta::from_global(global), global)?;

    if critical_ok {
        Ok(())
    } else {
        Err(JiraCliError::validation("auth doctor found problems"))
    }
}

fn check(name: &str, ok: bool, detail: Value) -> Value {
    json!({
        "name": name,
        "ok": ok,
        "detail": detail,
    })
}

fn oauth_authorize_url(client_id: &str, redirect_uri: &str, scopes: &str, state: &str) -> String {
    let base = std::env::var("ATLASSIAN_AUTH_BASE_URL")
        .unwrap_or_else(|_| "https://auth.atlassian.com".to_string());
    format!(
        "{}/authorize?audience=api.atlassian.com&client_id={}&scope={}&redirect_uri={}&state={}&response_type=code&prompt=consent",
        base.trim_end_matches('/'),
        urlencoding::encode(client_id),
        urlencoding::encode(scopes),
        urlencoding::encode(redirect_uri),
        urlencoding::encode(state),
    )
}

fn wait_for_oauth_code(host: &str, port: u16, expected_state: &str) -> Result<String> {
    let server = tiny_http::Server::http(format!("{host}:{port}")).map_err(|error| {
        JiraCliError::network(format!("could not start OAuth callback server: {error}"))
    })?;
    let request = server
        .recv_timeout(StdDuration::from_secs(300))
        .map_err(|error| JiraCliError::network(format!("OAuth callback failed: {error}")))?
        .ok_or_else(|| JiraCliError::auth("timed out waiting for OAuth callback"))?;
    let url = request.url().to_string();
    let query = url.split_once('?').map(|(_, query)| query).unwrap_or("");
    let mut code = None;
    let mut state = None;
    for pair in query.split('&') {
        let Some((key, value)) = pair.split_once('=') else {
            continue;
        };
        let decoded = urlencoding::decode(value)
            .map_err(|error| {
                JiraCliError::validation(format!("invalid OAuth callback value: {error}"))
            })?
            .to_string();
        match key {
            "code" => code = Some(decoded),
            "state" => state = Some(decoded),
            _ => {}
        }
    }
    let response =
        tiny_http::Response::from_string("jira-cli OAuth login complete. You can close this tab.");
    let _ = request.respond(response);
    if state.as_deref() != Some(expected_state) {
        return Err(JiraCliError::auth("OAuth callback state did not match"));
    }
    code.ok_or_else(|| JiraCliError::auth("OAuth callback did not include a code"))
}

async fn exchange_authorization_code(
    client_id: &str,
    client_secret: &str,
    code: &str,
    redirect_uri: &str,
) -> Result<Value> {
    let response = reqwest::Client::new()
        .post(oauth_token_url())
        .json(&json!({
            "grant_type": "authorization_code",
            "client_id": client_id,
            "client_secret": client_secret,
            "code": code,
            "redirect_uri": redirect_uri,
        }))
        .send()
        .await?;
    if !response.status().is_success() {
        return Err(JiraCliError::auth(format!(
            "OAuth token exchange failed: {}",
            response.text().await.unwrap_or_default()
        )));
    }
    Ok(response.json().await?)
}

async fn accessible_resources(access_token: &str) -> Result<Value> {
    let response = reqwest::Client::new()
        .get(accessible_resources_url())
        .bearer_auth(access_token)
        .send()
        .await?;
    if !response.status().is_success() {
        return Err(JiraCliError::auth(format!(
            "OAuth accessible-resources failed: {}",
            response.text().await.unwrap_or_default()
        )));
    }
    Ok(response.json().await?)
}

fn select_resource(resources: &Value, cloud_id: Option<&str>, site: Option<&str>) -> Result<Value> {
    let resources = resources
        .as_array()
        .ok_or_else(|| JiraCliError::auth("accessible-resources response was not an array"))?;
    if resources.is_empty() {
        return Err(JiraCliError::auth(
            "OAuth grant did not include any Jira sites",
        ));
    }
    if let Some(cloud_id) = cloud_id {
        return resources
            .iter()
            .find(|resource| resource.get("id").and_then(Value::as_str) == Some(cloud_id))
            .cloned()
            .ok_or_else(|| JiraCliError::auth(format!("cloud_id `{cloud_id}` was not granted")));
    }
    if let Some(site) = site {
        let normalized = normalize_site(site);
        if let Some(resource) = resources.iter().find(|resource| {
            resource
                .get("url")
                .and_then(Value::as_str)
                .map(normalize_site)
                .as_deref()
                == Some(normalized.as_str())
        }) {
            return Ok(resource.clone());
        }
    }
    if resources.len() == 1 {
        return Ok(resources[0].clone());
    }
    let candidates = resources
        .iter()
        .filter_map(|resource| {
            Some(format!(
                "{} ({})",
                resource.get("name").and_then(Value::as_str)?,
                resource.get("id").and_then(Value::as_str)?
            ))
        })
        .collect::<Vec<_>>()
        .join(", ");
    Err(JiraCliError::validation(format!(
        "multiple Jira sites were granted; pass --cloud-id. Candidates: {candidates}"
    )))
}

pub mod token_store;

use crate::cli::GlobalArgs;
use crate::config::{profiles::AuthMethod, AppConfig};
use crate::error::{JiraCliError, Result};
use chrono::{DateTime, Duration, Utc};
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::path::PathBuf;

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct TokenSet {
    pub token: String,
    pub email: Option<String>,
    pub site: Option<String>,
    #[serde(default = "Utc::now")]
    pub created_at: DateTime<Utc>,
    #[serde(default)]
    pub scopes: Vec<String>,
    #[serde(default)]
    pub auth_method: AuthMethod,
    #[serde(default)]
    pub refresh_token: Option<String>,
    #[serde(default)]
    pub expires_at: Option<DateTime<Utc>>,
    #[serde(default)]
    pub cloud_id: Option<String>,
    #[serde(default)]
    pub site_url: Option<String>,
    #[serde(default)]
    pub oauth_client_id: Option<String>,
    #[serde(default)]
    pub oauth_client_secret: Option<String>,
}

impl TokenSet {
    pub fn redacted(&self) -> serde_json::Value {
        serde_json::json!({
            "email": self.email,
            "site": self.site,
            "site_url": self.site_url,
            "cloud_id": self.cloud_id,
            "auth_method": self.auth_method,
            "created_at": self.created_at,
            "expires_at": self.expires_at,
            "scopes": self.scopes,
            "token": if self.token.is_empty() { "" } else { "<redacted>" },
            "refresh_token": self.refresh_token.as_ref().map(|_| "<redacted>"),
            "oauth_client_id": self.oauth_client_id,
            "oauth_client_secret": self.oauth_client_secret.as_ref().map(|_| "<redacted>"),
        })
    }

    pub fn expires_soon(&self) -> bool {
        self.auth_method == AuthMethod::OAuth
            && self
                .expires_at
                .is_some_and(|expires_at| expires_at <= Utc::now() + Duration::seconds(60))
    }
}

#[derive(Debug, Clone)]
pub struct AuthContext {
    pub profile_name: String,
    pub site: String,
    pub email: String,
    pub token: String,
    pub auth_method: AuthMethod,
    pub cloud_id: Option<String>,
}

pub fn resolve_auth(global: &GlobalArgs) -> Result<AuthContext> {
    tokio::runtime::Handle::try_current()
        .ok()
        .and_then(|handle| {
            tokio::task::block_in_place(|| Some(handle.block_on(resolve_auth_fresh(global))))
        })
        .unwrap_or_else(|| {
            tokio::runtime::Runtime::new()
                .map_err(JiraCliError::from)
                .and_then(|runtime| runtime.block_on(resolve_auth_fresh(global)))
        })
}

pub async fn resolve_auth_fresh(global: &GlobalArgs) -> Result<AuthContext> {
    let config = AppConfig::load(global.config_path.as_deref())?;
    let profile_name = config
        .active_profile_name(global.profile.as_deref())
        .unwrap_or_else(|| "default".to_string());
    let profile = config.active_profile(Some(&profile_name));

    let token_env_name = format!("JIRA_TOKEN_{}", env_key(&profile_name));
    let token_from_env = std::env::var(&token_env_name)
        .ok()
        .or_else(|| std::env::var("JIRA_TOKEN").ok());

    let store_dir = token_store_dir(global)?;
    let mut stored = if token_from_env.is_none() {
        let store = token_store::TokenStore::new(store_dir.clone());
        store.load(&profile_name).ok()
    } else {
        None
    };

    if let Some(token) = stored.clone().filter(TokenSet::expires_soon) {
        if let Ok(refreshed) = refresh_stored_token(&profile_name, token, store_dir.clone()).await {
            stored = Some(refreshed);
        }
    }

    let token = token_from_env
        .or_else(|| stored.as_ref().map(|token| token.token.clone()))
        .ok_or_else(|| JiraCliError::auth("no Jira API token found"))?;

    let stored_auth_method = stored
        .as_ref()
        .map(|token| token.auth_method.clone())
        .unwrap_or(AuthMethod::Token);
    let profile_auth_method = profile
        .as_ref()
        .map(|profile| profile.auth_method.clone())
        .unwrap_or(AuthMethod::Token);
    let auth_method =
        if std::env::var(&token_env_name).is_ok() || std::env::var("JIRA_TOKEN").is_ok() {
            AuthMethod::Token
        } else if stored.is_some() {
            stored_auth_method
        } else {
            profile_auth_method
        };

    let email = if auth_method == AuthMethod::OAuth {
        std::env::var("JIRA_EMAIL")
            .ok()
            .or_else(|| stored.as_ref().and_then(|token| token.email.clone()))
            .or_else(|| profile.as_ref().and_then(|profile| profile.email.clone()))
            .unwrap_or_default()
    } else {
        std::env::var("JIRA_EMAIL")
            .ok()
            .or_else(|| stored.as_ref().and_then(|token| token.email.clone()))
            .or_else(|| profile.as_ref().and_then(|profile| profile.email.clone()))
            .ok_or_else(|| JiraCliError::auth("JIRA_EMAIL or profile email is required"))?
    };

    let site = global
        .site
        .clone()
        .or_else(|| std::env::var("JIRA_SITE").ok())
        .or_else(|| stored.as_ref().and_then(|token| token.site.clone()))
        .or_else(|| profile.as_ref().map(|profile| profile.site.clone()))
        .filter(|site| !site.is_empty())
        .ok_or_else(|| JiraCliError::config("JIRA_SITE or profile site is required"))?;
    let cloud_id = stored
        .as_ref()
        .and_then(|token| token.cloud_id.clone())
        .or_else(|| {
            profile
                .as_ref()
                .and_then(|profile| profile.cloud_id.clone())
        });

    Ok(AuthContext {
        profile_name,
        site: normalize_site(&site),
        email,
        token,
        auth_method,
        cloud_id,
    })
}

pub async fn refresh_stored_token(
    profile: &str,
    token: TokenSet,
    config_dir: PathBuf,
) -> Result<TokenSet> {
    if token.auth_method != AuthMethod::OAuth {
        return Ok(token);
    }
    let refresh_token = token
        .refresh_token
        .clone()
        .ok_or_else(|| JiraCliError::auth("stored OAuth token has no refresh token"))?;
    let client_id = std::env::var("JIRA_OAUTH_CLIENT_ID")
        .ok()
        .or(token.oauth_client_id.clone())
        .ok_or_else(|| JiraCliError::auth("JIRA_OAUTH_CLIENT_ID is required for OAuth refresh"))?;
    let client_secret = std::env::var("JIRA_OAUTH_CLIENT_SECRET")
        .ok()
        .or(token.oauth_client_secret.clone())
        .ok_or_else(|| {
            JiraCliError::auth("JIRA_OAUTH_CLIENT_SECRET is required for OAuth refresh")
        })?;
    let endpoint = oauth_token_url();
    let response = reqwest::Client::new()
        .post(endpoint)
        .json(&json!({
            "grant_type": "refresh_token",
            "client_id": client_id,
            "client_secret": client_secret,
            "refresh_token": refresh_token,
        }))
        .send()
        .await?;
    if !response.status().is_success() {
        return Err(JiraCliError::auth(format!(
            "OAuth refresh failed: {}",
            response.text().await.unwrap_or_default()
        )));
    }
    let value: Value = response.json().await?;
    let mut refreshed = token;
    apply_oauth_token_response(&mut refreshed, &value)?;
    let store = token_store::TokenStore::new(config_dir);
    store.save(profile, &refreshed)?;
    Ok(refreshed)
}

pub fn token_store_dir(global: &GlobalArgs) -> Result<PathBuf> {
    if let Some(path) = &global.config_path {
        if let Some(parent) = path.parent() {
            if !parent.as_os_str().is_empty() {
                return Ok(parent.to_path_buf());
            }
        }
        return Ok(std::env::current_dir()?);
    }

    crate::config::default_config_dir()
}

pub fn apply_oauth_token_response(token: &mut TokenSet, value: &Value) -> Result<()> {
    token.token = value
        .get("access_token")
        .and_then(Value::as_str)
        .ok_or_else(|| JiraCliError::auth("OAuth response did not include access_token"))?
        .to_string();
    if let Some(refresh_token) = value.get("refresh_token").and_then(Value::as_str) {
        token.refresh_token = Some(refresh_token.to_string());
    }
    if let Some(scope) = value.get("scope").and_then(Value::as_str) {
        token.scopes = scope.split_whitespace().map(ToOwned::to_owned).collect();
    }
    if let Some(expires_in) = value.get("expires_in").and_then(Value::as_i64) {
        token.expires_at = Some(Utc::now() + Duration::seconds(expires_in));
    }
    Ok(())
}

pub fn oauth_token_url() -> String {
    std::env::var("ATLASSIAN_AUTH_BASE_URL")
        .unwrap_or_else(|_| "https://auth.atlassian.com".to_string())
        .trim_end_matches('/')
        .to_string()
        + "/oauth/token"
}

pub fn accessible_resources_url() -> String {
    std::env::var("ATLASSIAN_API_BASE_URL")
        .unwrap_or_else(|_| "https://api.atlassian.com".to_string())
        .trim_end_matches('/')
        .to_string()
        + "/oauth/token/accessible-resources"
}

pub fn env_key(profile: &str) -> String {
    profile
        .chars()
        .map(|ch| {
            if ch.is_ascii_alphanumeric() {
                ch.to_ascii_uppercase()
            } else {
                '_'
            }
        })
        .collect()
}

pub fn normalize_site(site: &str) -> String {
    site.trim()
        .trim_start_matches("https://")
        .trim_start_matches("http://")
        .trim_end_matches('/')
        .to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn env_key_is_shell_safe() {
        assert_eq!(env_key("work-prod"), "WORK_PROD");
    }

    #[test]
    fn site_is_normalized() {
        assert_eq!(
            normalize_site("https://example.atlassian.net/"),
            "example.atlassian.net"
        );
    }
}

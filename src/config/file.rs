use crate::config::profiles::Profile;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct ConfigFile {
    #[serde(default)]
    pub default: DefaultSection,
    #[serde(default)]
    pub rate_limit: RateLimitSection,
    #[serde(default)]
    pub auth: AuthSection,
    #[serde(default)]
    pub cache: CacheSection,
    #[serde(default)]
    pub bulk: BulkSection,
    #[serde(default)]
    pub profiles: HashMap<String, Profile>,
}

impl ConfigFile {
    pub fn merge_local(&mut self, local: LocalOverride) {
        if let Some(project) = local.default_project {
            if let Some(profile) = self
                .default
                .active_profile
                .as_ref()
                .and_then(|name| self.profiles.get_mut(name))
            {
                profile.default_project = Some(project);
            }
        }

        if let Some(board) = local.default_board {
            if let Some(profile) = self
                .default
                .active_profile
                .as_ref()
                .and_then(|name| self.profiles.get_mut(name))
            {
                profile.default_board = Some(board);
            }
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct DefaultSection {
    pub active_profile: Option<String>,
    #[serde(default = "default_output_format")]
    pub output_format: String,
    #[serde(default = "default_page_size")]
    pub page_size: u32,
    #[serde(default = "default_max_results")]
    pub max_results: usize,
    #[serde(default = "default_color")]
    pub color: String,
    #[serde(default)]
    pub no_input: bool,
}

impl Default for DefaultSection {
    fn default() -> Self {
        Self {
            active_profile: None,
            output_format: default_output_format(),
            page_size: default_page_size(),
            max_results: default_max_results(),
            color: default_color(),
            no_input: false,
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct RateLimitSection {
    #[serde(default = "default_calls_per_minute")]
    pub calls_per_minute: u32,
    #[serde(default = "default_max_concurrent")]
    pub max_concurrent: u32,
    #[serde(default = "default_retry_max")]
    pub retry_max: u32,
}

impl Default for RateLimitSection {
    fn default() -> Self {
        Self {
            calls_per_minute: default_calls_per_minute(),
            max_concurrent: default_max_concurrent(),
            retry_max: default_retry_max(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct AuthSection {
    #[serde(default = "default_callback_host")]
    pub callback_host: String,
    #[serde(default = "default_callback_port")]
    pub callback_port: u16,
}

impl Default for AuthSection {
    fn default() -> Self {
        Self {
            callback_host: default_callback_host(),
            callback_port: default_callback_port(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct CacheSection {
    #[serde(default = "default_cache_enabled")]
    pub enabled: bool,
    #[serde(default = "default_cache_ttl_seconds")]
    pub ttl_seconds: u64,
}

impl Default for CacheSection {
    fn default() -> Self {
        Self {
            enabled: default_cache_enabled(),
            ttl_seconds: default_cache_ttl_seconds(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize)]
pub struct BulkSection {
    #[serde(default = "default_bulk_concurrency")]
    pub concurrency: usize,
    #[serde(default = "default_bulk_continue_on_error")]
    pub continue_on_error: bool,
}

impl Default for BulkSection {
    fn default() -> Self {
        Self {
            concurrency: default_bulk_concurrency(),
            continue_on_error: default_bulk_continue_on_error(),
        }
    }
}

#[derive(Debug, Clone, Serialize, Deserialize, Default)]
pub struct LocalOverride {
    pub default_project: Option<String>,
    pub default_board: Option<u64>,
}

fn default_output_format() -> String {
    "auto".to_string()
}
fn default_page_size() -> u32 {
    50
}
fn default_max_results() -> usize {
    1000
}
fn default_color() -> String {
    "auto".to_string()
}
fn default_calls_per_minute() -> u32 {
    300
}
fn default_max_concurrent() -> u32 {
    8
}
fn default_retry_max() -> u32 {
    5
}
fn default_callback_host() -> String {
    "127.0.0.1".to_string()
}
fn default_callback_port() -> u16 {
    8080
}
fn default_cache_enabled() -> bool {
    true
}
fn default_cache_ttl_seconds() -> u64 {
    86_400
}
fn default_bulk_concurrency() -> usize {
    4
}
fn default_bulk_continue_on_error() -> bool {
    true
}

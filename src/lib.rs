pub mod adf;
pub mod api;
pub mod auth;
pub mod cache;
pub mod cli;
pub mod config;
pub mod error;
pub mod models;
pub mod output;
pub mod rate_limit;

pub const VERSION: &str = concat!(env!("CARGO_PKG_VERSION"), " (", env!("JIRA_GIT_HASH"), ")");

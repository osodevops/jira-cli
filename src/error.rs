use serde_json::json;
use thiserror::Error;

pub const EXIT_SUCCESS: i32 = 0;
pub const EXIT_GENERAL: i32 = 1;
pub const EXIT_USAGE: i32 = 2;
pub const EXIT_AUTH: i32 = 3;
pub const EXIT_PERMISSION: i32 = 4;
pub const EXIT_NOT_FOUND: i32 = 5;
pub const EXIT_CONFLICT: i32 = 6;
pub const EXIT_RATE_LIMITED: i32 = 7;
pub const EXIT_VALIDATION: i32 = 8;
pub const EXIT_NETWORK: i32 = 9;
pub const EXIT_CONFIG: i32 = 10;

pub type Result<T> = std::result::Result<T, JiraCliError>;

#[derive(Debug, Error)]
pub enum JiraCliError {
    #[error("authentication failed: {message}")]
    Auth { message: String },

    #[error("permission denied: {message}")]
    Permission { message: String },

    #[error("not found: {message}")]
    NotFound { message: String },

    #[error("conflict: {message}")]
    Conflict { message: String },

    #[error("rate limited: retry after {retry_after_secs}s")]
    RateLimited { retry_after_secs: u64 },

    #[error("validation error: {message}")]
    Validation { message: String },

    #[error("configuration error: {message}")]
    Config { message: String },

    #[error("API error ({status}): {message}")]
    Api { status: u16, message: String },

    #[error("network error: {message}")]
    Network { message: String },

    #[error("I/O error: {0}")]
    Io(#[from] std::io::Error),

    #[error("JSON error: {0}")]
    Json(#[from] serde_json::Error),

    #[error("YAML error: {0}")]
    Yaml(#[from] serde_yaml::Error),

    #[error("TOML parse error: {0}")]
    Toml(#[from] toml::de::Error),

    #[error("CSV error: {0}")]
    Csv(#[from] csv::Error),

    #[error("database error: {0}")]
    Database(#[from] rusqlite::Error),

    #[error("HTTP error: {0}")]
    Http(#[from] reqwest::Error),

    #[error("{message}")]
    General { message: String },
}

impl JiraCliError {
    pub fn auth(message: impl Into<String>) -> Self {
        Self::Auth {
            message: message.into(),
        }
    }

    pub fn permission(message: impl Into<String>) -> Self {
        Self::Permission {
            message: message.into(),
        }
    }

    pub fn not_found(message: impl Into<String>) -> Self {
        Self::NotFound {
            message: message.into(),
        }
    }

    pub fn validation(message: impl Into<String>) -> Self {
        Self::Validation {
            message: message.into(),
        }
    }

    pub fn config(message: impl Into<String>) -> Self {
        Self::Config {
            message: message.into(),
        }
    }

    pub fn api(status: u16, message: impl Into<String>) -> Self {
        match status {
            401 => Self::auth(message),
            403 => Self::permission(message),
            404 => Self::not_found(message),
            409 => Self::Conflict {
                message: message.into(),
            },
            429 => Self::RateLimited {
                retry_after_secs: 60,
            },
            400 | 422 => Self::validation(message),
            _ => Self::Api {
                status,
                message: message.into(),
            },
        }
    }

    pub fn network(message: impl Into<String>) -> Self {
        Self::Network {
            message: message.into(),
        }
    }

    pub fn general(message: impl Into<String>) -> Self {
        Self::General {
            message: message.into(),
        }
    }

    pub fn exit_code(&self) -> i32 {
        match self {
            Self::Auth { .. } => EXIT_AUTH,
            Self::Permission { .. } => EXIT_PERMISSION,
            Self::NotFound { .. } => EXIT_NOT_FOUND,
            Self::Conflict { .. } => EXIT_CONFLICT,
            Self::RateLimited { .. } => EXIT_RATE_LIMITED,
            Self::Validation { .. } => EXIT_VALIDATION,
            Self::Config { .. } => EXIT_CONFIG,
            Self::Network { .. } | Self::Http(_) => EXIT_NETWORK,
            Self::Api { status, .. } => match status {
                401 => EXIT_AUTH,
                403 => EXIT_PERMISSION,
                404 => EXIT_NOT_FOUND,
                409 => EXIT_CONFLICT,
                429 => EXIT_RATE_LIMITED,
                400 | 422 => EXIT_VALIDATION,
                _ => EXIT_GENERAL,
            },
            Self::Io(_)
            | Self::Json(_)
            | Self::Yaml(_)
            | Self::Toml(_)
            | Self::Csv(_)
            | Self::Database(_)
            | Self::General { .. } => EXIT_GENERAL,
        }
    }

    pub fn code(&self) -> &'static str {
        match self {
            Self::Auth { .. } => "auth_failed",
            Self::Permission { .. } => "permission_denied",
            Self::NotFound { .. } => "not_found",
            Self::Conflict { .. } => "conflict",
            Self::RateLimited { .. } => "rate_limited",
            Self::Validation { .. } => "validation_error",
            Self::Config { .. } => "config_error",
            Self::Api { .. } => "api_error",
            Self::Network { .. } | Self::Http(_) => "network_error",
            Self::Io(_) => "io_error",
            Self::Json(_) => "json_error",
            Self::Yaml(_) => "yaml_error",
            Self::Toml(_) => "toml_error",
            Self::Csv(_) => "csv_error",
            Self::Database(_) => "database_error",
            Self::General { .. } => "general_error",
        }
    }

    pub fn hint(&self) -> Option<&'static str> {
        match self {
            Self::Auth { .. } => {
                Some("run `jira auth setup-token` or set JIRA_TOKEN and JIRA_EMAIL")
            }
            Self::Config { .. } => Some("run `jira config init` to create a config file"),
            Self::RateLimited { .. } => Some("retry later or lower concurrency/page size"),
            _ => None,
        }
    }

    pub fn to_json_value(&self) -> serde_json::Value {
        let mut error = json!({
            "code": self.code(),
            "message": self.to_string(),
        });

        if let Some(hint) = self.hint() {
            error["hint"] = json!(hint);
        }

        if let Self::RateLimited { retry_after_secs } = self {
            error["retry_after_secs"] = json!(retry_after_secs);
        }

        json!({
            "ok": false,
            "error": error,
        })
    }

    pub fn to_json_string(&self, compact: bool) -> String {
        let value = self.to_json_value();
        if compact {
            serde_json::to_string(&value).unwrap_or_else(|_| "{\"ok\":false}".to_string())
        } else {
            serde_json::to_string_pretty(&value).unwrap_or_else(|_| "{\"ok\":false}".to_string())
        }
    }
}

impl From<toml::ser::Error> for JiraCliError {
    fn from(error: toml::ser::Error) -> Self {
        Self::general(format!("TOML serialization error: {error}"))
    }
}

impl From<keyring::Error> for JiraCliError {
    fn from(error: keyring::Error) -> Self {
        Self::auth(format!("keyring error: {error}"))
    }
}

impl From<aes_gcm::Error> for JiraCliError {
    fn from(error: aes_gcm::Error) -> Self {
        Self::auth(format!("token encryption error: {error}"))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn exit_codes_match_contract() {
        assert_eq!(JiraCliError::auth("no token").exit_code(), EXIT_AUTH);
        assert_eq!(
            JiraCliError::not_found("missing").exit_code(),
            EXIT_NOT_FOUND
        );
        assert_eq!(JiraCliError::validation("bad").exit_code(), EXIT_VALIDATION);
    }

    #[test]
    fn json_error_is_machine_readable() {
        let value = JiraCliError::auth("missing").to_json_value();
        assert_eq!(value["ok"], false);
        assert_eq!(value["error"]["code"], "auth_failed");
    }
}

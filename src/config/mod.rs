pub mod file;
pub mod profiles;

use crate::error::{JiraCliError, Result};
use file::ConfigFile;
use profiles::Profile;
use std::path::{Path, PathBuf};

#[derive(Debug, Clone)]
pub struct AppConfig {
    pub path: PathBuf,
    pub config_file: ConfigFile,
}

impl AppConfig {
    pub fn load(path_override: Option<&Path>) -> Result<Self> {
        let path = match path_override {
            Some(path) => path.to_path_buf(),
            None => default_config_path()?,
        };

        let mut config_file = if path.exists() {
            let raw = std::fs::read_to_string(&path)?;
            reject_plaintext_tokens(&raw)?;
            toml::from_str(&raw)?
        } else {
            ConfigFile::default()
        };

        if let Some(local) = load_local_override()? {
            config_file.merge_local(local);
        }

        Ok(Self { path, config_file })
    }

    pub fn save(&self) -> Result<()> {
        if let Some(parent) = self.path.parent() {
            std::fs::create_dir_all(parent)?;
        }
        let raw = toml::to_string_pretty(&self.config_file)?;
        std::fs::write(&self.path, raw)?;
        Ok(())
    }

    pub fn active_profile_name(&self, requested: Option<&str>) -> Option<String> {
        requested
            .map(ToOwned::to_owned)
            .or_else(|| std::env::var("JIRA_PROFILE").ok())
            .or_else(|| self.config_file.default.active_profile.clone())
            .or_else(|| self.config_file.profiles.keys().next().cloned())
    }

    pub fn active_profile(&self, requested: Option<&str>) -> Option<Profile> {
        let name = self.active_profile_name(requested)?;
        self.config_file.profiles.get(&name).cloned()
    }
}

pub fn default_config_dir() -> Result<PathBuf> {
    dirs::config_dir()
        .map(|dir| dir.join("jira-cli"))
        .ok_or_else(|| JiraCliError::config("could not determine config directory"))
}

pub fn default_config_path() -> Result<PathBuf> {
    Ok(default_config_dir()?.join("config.toml"))
}

pub fn default_cache_dir() -> Result<PathBuf> {
    dirs::cache_dir()
        .map(|dir| dir.join("jira-cli"))
        .ok_or_else(|| JiraCliError::config("could not determine cache directory"))
}

fn reject_plaintext_tokens(raw: &str) -> Result<()> {
    for line in raw.lines() {
        let trimmed = line.trim();
        if trimmed.starts_with("token") || trimmed.starts_with("api_token") {
            return Err(JiraCliError::config(
                "plain-text tokens in config are not allowed; run `jira auth migrate`",
            ));
        }
    }
    Ok(())
}

fn load_local_override() -> Result<Option<file::LocalOverride>> {
    let mut dir = std::env::current_dir()?;
    loop {
        let direct = dir.join(".jira.toml");
        let nested = dir.join(".jira").join("config.toml");
        for path in [direct, nested] {
            if path.exists() {
                let raw = std::fs::read_to_string(path)?;
                return Ok(Some(toml::from_str(&raw)?));
            }
        }

        if !dir.pop() {
            break;
        }
    }

    Ok(None)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn rejects_plain_tokens() {
        assert!(reject_plaintext_tokens("token = \"secret\"").is_err());
    }
}

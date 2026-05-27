use crate::auth::TokenSet;
use crate::error::{JiraCliError, Result};
use aes_gcm::aead::{Aead, KeyInit};
use aes_gcm::{Aes256Gcm, Nonce};
use base64::Engine;
use rand::RngCore;
use serde::{Deserialize, Serialize};
use std::collections::HashMap;
use std::path::PathBuf;

const SERVICE_NAME: &str = "jira-cli";
const KEY_FILE: &str = "tokens.key";
const TOKENS_FILE: &str = "tokens.enc";

#[derive(Debug, Clone)]
pub struct TokenStore {
    config_dir: PathBuf,
}

#[derive(Debug, Serialize, Deserialize)]
struct EncryptedFile {
    nonce: String,
    ciphertext: String,
}

impl TokenStore {
    pub fn new(config_dir: PathBuf) -> Self {
        Self { config_dir }
    }

    pub fn save(&self, profile: &str, token: &TokenSet) -> Result<()> {
        if !keyring_disabled() && self.save_to_keyring(profile, token).is_ok() {
            return Ok(());
        }

        let mut tokens = self.load_file_map().unwrap_or_default();
        tokens.insert(profile.to_string(), token.clone());
        self.save_file_map(&tokens)
    }

    pub fn load(&self, profile: &str) -> Result<TokenSet> {
        if !keyring_disabled() {
            if let Ok(token) = self.load_from_keyring(profile) {
                return Ok(token);
            }
        }

        self.load_file_map()?
            .remove(profile)
            .ok_or_else(|| JiraCliError::auth(format!("no stored token for profile `{profile}`")))
    }

    pub fn clear(&self, profile: &str) -> Result<()> {
        if !keyring_disabled() {
            let _ = self.clear_keyring(profile);
        }

        if let Ok(mut tokens) = self.load_file_map() {
            tokens.remove(profile);
            self.save_file_map(&tokens)?;
        }

        Ok(())
    }

    pub fn list_profiles(&self) -> Vec<String> {
        let mut profiles = Vec::new();
        if let Ok(tokens) = self.load_file_map() {
            profiles.extend(tokens.keys().cloned());
        }
        profiles.sort();
        profiles.dedup();
        profiles
    }

    fn save_to_keyring(&self, profile: &str, token: &TokenSet) -> Result<()> {
        let json = serde_json::to_string(token)?;
        let entry = keyring::Entry::new(SERVICE_NAME, profile)?;
        entry.set_password(&json)?;
        Ok(())
    }

    fn load_from_keyring(&self, profile: &str) -> Result<TokenSet> {
        let entry = keyring::Entry::new(SERVICE_NAME, profile)?;
        let json = entry.get_password()?;
        Ok(serde_json::from_str(&json)?)
    }

    fn clear_keyring(&self, profile: &str) -> Result<()> {
        let entry = keyring::Entry::new(SERVICE_NAME, profile)?;
        let _ = entry.delete_credential();
        Ok(())
    }

    fn load_file_map(&self) -> Result<HashMap<String, TokenSet>> {
        let path = self.config_dir.join(TOKENS_FILE);
        if !path.exists() {
            return Ok(HashMap::new());
        }
        let encrypted: EncryptedFile = serde_json::from_str(&std::fs::read_to_string(path)?)?;
        let key = self.load_or_create_key()?;
        let cipher = Aes256Gcm::new_from_slice(&key)
            .map_err(|_| JiraCliError::auth("invalid token encryption key"))?;
        let nonce_bytes = base64::engine::general_purpose::STANDARD
            .decode(encrypted.nonce)
            .map_err(|error| JiraCliError::auth(format!("invalid token nonce: {error}")))?;
        let ciphertext = base64::engine::general_purpose::STANDARD
            .decode(encrypted.ciphertext)
            .map_err(|error| JiraCliError::auth(format!("invalid token ciphertext: {error}")))?;
        let plaintext = cipher.decrypt(Nonce::from_slice(&nonce_bytes), ciphertext.as_ref())?;
        Ok(serde_json::from_slice(&plaintext)?)
    }

    fn save_file_map(&self, tokens: &HashMap<String, TokenSet>) -> Result<()> {
        std::fs::create_dir_all(&self.config_dir)?;
        let key = self.load_or_create_key()?;
        let cipher = Aes256Gcm::new_from_slice(&key)
            .map_err(|_| JiraCliError::auth("invalid token encryption key"))?;
        let mut nonce = [0_u8; 12];
        rand::thread_rng().fill_bytes(&mut nonce);
        let plaintext = serde_json::to_vec(tokens)?;
        let ciphertext = cipher.encrypt(Nonce::from_slice(&nonce), plaintext.as_ref())?;
        let encrypted = EncryptedFile {
            nonce: base64::engine::general_purpose::STANDARD.encode(nonce),
            ciphertext: base64::engine::general_purpose::STANDARD.encode(ciphertext),
        };
        let raw = serde_json::to_string_pretty(&encrypted)?;
        let path = self.config_dir.join(TOKENS_FILE);
        std::fs::write(&path, raw)?;
        set_private_permissions(&path)?;
        Ok(())
    }

    fn load_or_create_key(&self) -> Result<[u8; 32]> {
        std::fs::create_dir_all(&self.config_dir)?;
        let path = self.config_dir.join(KEY_FILE);
        if path.exists() {
            let raw = std::fs::read(&path)?;
            if raw.len() == 32 {
                let mut key = [0_u8; 32];
                key.copy_from_slice(&raw);
                return Ok(key);
            }
            return Err(JiraCliError::auth("invalid token encryption key length"));
        }

        let mut key = [0_u8; 32];
        rand::thread_rng().fill_bytes(&mut key);
        std::fs::write(&path, key)?;
        set_private_permissions(&path)?;
        Ok(key)
    }
}

fn keyring_disabled() -> bool {
    std::env::var("JIRA_DISABLE_KEYRING")
        .ok()
        .is_some_and(|value| matches!(value.as_str(), "1" | "true" | "TRUE" | "yes" | "YES"))
}

#[cfg(unix)]
fn set_private_permissions(path: &std::path::Path) -> Result<()> {
    use std::os::unix::fs::PermissionsExt;
    std::fs::set_permissions(path, std::fs::Permissions::from_mode(0o600))?;
    Ok(())
}

#[cfg(not(unix))]
fn set_private_permissions(_path: &std::path::Path) -> Result<()> {
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::Utc;

    #[test]
    fn encrypted_file_roundtrip() {
        let dir = tempfile::tempdir().unwrap();
        let store = TokenStore::new(dir.path().to_path_buf());
        let token = TokenSet {
            token: "secret".to_string(),
            email: Some("me@example.com".to_string()),
            site: Some("example.atlassian.net".to_string()),
            created_at: Utc::now(),
            scopes: vec!["read:jira-work".to_string()],
            auth_method: crate::config::profiles::AuthMethod::Token,
            refresh_token: None,
            expires_at: None,
            cloud_id: None,
            site_url: None,
            oauth_client_id: None,
            oauth_client_secret: None,
        };
        store
            .save_file_map(&HashMap::from([("work".to_string(), token.clone())]))
            .unwrap();
        let loaded = store.load_file_map().unwrap();
        assert_eq!(loaded["work"].token, token.token);
        let raw = std::fs::read_to_string(dir.path().join(TOKENS_FILE)).unwrap();
        assert!(!raw.contains("secret"));
    }
}

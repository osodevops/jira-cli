use assert_cmd::Command;
use predicates::prelude::*;
use serde_json::json;
use wiremock::matchers::{body_string_contains, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn write_config(dir: &tempfile::TempDir, profile: &str) -> std::path::PathBuf {
    let config_path = dir.path().join("config.toml");
    std::fs::write(
        &config_path,
        format!(
            r#"
[default]
active_profile = "{profile}"
output_format = "json"

[profiles.{profile}]
site = "example.atlassian.net"
email = "me@example.com"
scopes = ["read:jira-work"]
"#
        ),
    )
    .unwrap();
    config_path
}

fn base_command(config_path: &std::path::Path, server: &MockServer) -> Command {
    let mut command = Command::cargo_bin("jira").unwrap();
    command
        .arg("--config")
        .arg(config_path)
        .arg("--compact")
        .arg("--output")
        .arg("json")
        .env("JIRA_DISABLE_KEYRING", "1")
        .env("ATLASSIAN_AUTH_BASE_URL", server.uri())
        .env("ATLASSIAN_API_BASE_URL", server.uri());
    command
}

async fn mount_accessible_resources(server: &MockServer) {
    Mock::given(method("GET"))
        .and(path("/oauth/token/accessible-resources"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            {
                "id": "cloud-1",
                "url": "https://example.atlassian.net",
                "name": "Example Jira",
                "scopes": ["read:jira-work", "write:jira-work", "offline_access"]
            }
        ])))
        .mount(server)
        .await;
}

#[tokio::test]
async fn oauth_login_stores_redacted_token_and_updates_profile() {
    let dir = tempfile::tempdir().unwrap();
    let config_path = write_config(&dir, "oauth-login");
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/oauth/token"))
        .and(body_string_contains(
            "\"grant_type\":\"authorization_code\"",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "access-token",
            "refresh_token": "refresh-token",
            "expires_in": 3600,
            "scope": "read:jira-work write:jira-work offline_access"
        })))
        .expect(1)
        .mount(&server)
        .await;
    mount_accessible_resources(&server).await;

    base_command(&config_path, &server)
        .args([
            "auth",
            "login",
            "--client-id",
            "client-id",
            "--client-secret",
            "client-secret",
            "--code",
            "auth-code",
            "--redirect-uri",
            "http://127.0.0.1:8080/callback",
            "--cloud-id",
            "cloud-1",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"auth_method\":\"oauth\""))
        .stdout(predicate::str::contains("\"cloud_id\":\"cloud-1\""))
        .stdout(predicate::str::contains("\"token\":\"<redacted>\""))
        .stdout(predicate::str::contains("\"refresh_token\":\"<redacted>\""))
        .stdout(predicate::str::contains("access-token").not())
        .stdout(predicate::str::contains("refresh-token").not());

    let raw_config = std::fs::read_to_string(&config_path).unwrap();
    assert!(raw_config.contains("auth_method = \"oauth\""));
    assert!(raw_config.contains("cloud_id = \"cloud-1\""));
    assert!(raw_config.contains("site_url = \"https://example.atlassian.net\""));

    let encrypted_tokens = std::fs::read_to_string(dir.path().join("tokens.enc")).unwrap();
    assert!(!encrypted_tokens.contains("access-token"));
    assert!(!encrypted_tokens.contains("refresh-token"));
}

#[tokio::test]
async fn oauth_refresh_updates_stored_token() {
    let dir = tempfile::tempdir().unwrap();
    let config_path = write_config(&dir, "oauth-refresh");
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/oauth/token"))
        .and(body_string_contains(
            "\"grant_type\":\"authorization_code\"",
        ))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "old-access-token",
            "refresh_token": "old-refresh-token",
            "expires_in": 1,
            "scope": "read:jira-work offline_access"
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/oauth/token"))
        .and(body_string_contains("\"grant_type\":\"refresh_token\""))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "access_token": "new-access-token",
            "refresh_token": "new-refresh-token",
            "expires_in": 3600,
            "scope": "read:jira-work write:jira-work offline_access"
        })))
        .expect(1)
        .mount(&server)
        .await;
    mount_accessible_resources(&server).await;

    base_command(&config_path, &server)
        .args([
            "auth",
            "login",
            "--client-id",
            "client-id",
            "--client-secret",
            "client-secret",
            "--code",
            "auth-code",
            "--redirect-uri",
            "http://127.0.0.1:8080/callback",
            "--cloud-id",
            "cloud-1",
        ])
        .assert()
        .success();

    base_command(&config_path, &server)
        .args(["auth", "refresh"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"refreshed\":true"))
        .stdout(predicate::str::contains("\"token\":\"<redacted>\""))
        .stdout(predicate::str::contains("new-access-token").not())
        .stdout(predicate::str::contains("new-refresh-token").not());
}

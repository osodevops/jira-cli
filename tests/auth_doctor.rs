use assert_cmd::Command;
use predicates::prelude::*;
use serde_json::json;
use wiremock::matchers::{method, path};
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
scopes = ["read:jira-work", "write:jira-work", "read:jira-user"]
"#
        ),
    )
    .unwrap();
    config_path
}

fn base_command(config_path: &std::path::Path) -> Command {
    let mut command = Command::cargo_bin("jira").unwrap();
    command
        .arg("--config")
        .arg(config_path)
        .arg("--compact")
        .arg("auth")
        .arg("doctor");
    command
}

#[tokio::test]
async fn auth_doctor_validates_current_user() {
    let dir = tempfile::tempdir().unwrap();
    let config_path = write_config(&dir, "doctor-ok");
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/rest/api/3/myself"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "accountId": "abc",
            "displayName": "Automation User",
            "emailAddress": "me@example.com",
            "active": true
        })))
        .mount(&server)
        .await;

    base_command(&config_path)
        .env("JIRA_API_BASE_URL", server.uri())
        .env("JIRA_TOKEN", "token")
        .assert()
        .success()
        .stdout(predicate::str::contains("\"ok\":true"))
        .stdout(predicate::str::contains("\"api_current_user\""))
        .stdout(predicate::str::contains("\"Automation User\""));
}

#[test]
fn auth_doctor_fails_when_token_is_missing() {
    let dir = tempfile::tempdir().unwrap();
    let config_path = write_config(&dir, "doctor-missing-token");

    base_command(&config_path)
        .env_remove("JIRA_TOKEN")
        .env_remove("JIRA_TOKEN_DOCTOR_MISSING_TOKEN")
        .assert()
        .failure()
        .stdout(predicate::str::contains("\"token_present\":false"))
        .stderr(predicate::str::contains("validation_error"));
}

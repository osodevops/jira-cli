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
        .env("JIRA_TOKEN", "token")
        .env("JIRA_API_BASE_URL", server.uri());
    command
}

async fn mock_projects(server: &MockServer) {
    Mock::given(method("GET"))
        .and(path("/rest/api/3/project"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            {"id": "10000", "key": "ENG", "name": "Engineering", "projectTypeKey": "software"},
            {"id": "10001", "key": "OPS", "name": "Operations", "projectTypeKey": "software"}
        ])))
        .expect(1)
        .mount(server)
        .await;
}

async fn mock_fields(server: &MockServer) {
    Mock::given(method("GET"))
        .and(path("/rest/api/3/field"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([
            {"id": "summary", "name": "Summary", "custom": false, "schema": {"type": "string"}},
            {"id": "customfield_10042", "name": "Customer Tier", "custom": true, "schema": {"type": "option"}}
        ])))
        .expect(1)
        .mount(server)
        .await;
}

#[tokio::test]
async fn cache_refresh_info_dynamic_and_clear_work() {
    let dir = tempfile::tempdir().unwrap();
    let config_path = write_config(&dir, "cache-main");
    let server = MockServer::start().await;
    mock_projects(&server).await;

    base_command(&config_path, &server)
        .args(["cache", "refresh", "projects"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"projects\":2"));

    base_command(&config_path, &server)
        .args(["completions", "dynamic", "project", "EN"])
        .assert()
        .success()
        .stdout(predicate::str::contains("ENG\tEngineering"));

    base_command(&config_path, &server)
        .args(["cache", "info"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"projects\":2"))
        .stdout(predicate::str::contains("\"schema_version\":1"));

    base_command(&config_path, &server)
        .args(["cache", "clear", "--yes"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"cleared\":true"));

    base_command(&config_path, &server)
        .args(["cache", "info"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"projects\":0"));
}

#[tokio::test]
async fn cache_resolves_human_field_names_for_issue_set_flags() {
    let dir = tempfile::tempdir().unwrap();
    let config_path = write_config(&dir, "cache-fields");
    let server = MockServer::start().await;
    mock_fields(&server).await;

    base_command(&config_path, &server)
        .args(["cache", "refresh", "fields"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"fields\":2"));

    base_command(&config_path, &server)
        .args([
            "--dry-run",
            "issue",
            "create",
            "--project",
            "ENG",
            "--type",
            "Task",
            "--summary",
            "Use cached fields",
            "--set",
            "Customer Tier=Gold",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"customfield_10042\":\"Gold\""))
        .stdout(predicate::str::contains("Customer Tier").not());
}

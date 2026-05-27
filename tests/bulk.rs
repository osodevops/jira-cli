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

[bulk]
concurrency = 2
continue_on_error = true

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

#[tokio::test]
async fn bulk_comment_updates_multiple_issues() {
    let dir = tempfile::tempdir().unwrap();
    let config_path = write_config(&dir, "bulk-comment");
    let server = MockServer::start().await;

    for key in ["ENG-1", "ENG-2"] {
        Mock::given(method("POST"))
            .and(path(format!("/rest/api/3/issue/{key}/comment")))
            .and(body_string_contains("Bulk update"))
            .respond_with(ResponseTemplate::new(201).set_body_json(json!({"id": key})))
            .expect(1)
            .mount(&server)
            .await;
    }

    base_command(&config_path, &server)
        .args([
            "bulk",
            "comment",
            "--keys",
            "ENG-1,ENG-2",
            "--body",
            "Bulk update",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"succeeded\":2"))
        .stdout(predicate::str::contains("\"failed\":0"));
}

#[tokio::test]
async fn issue_bulk_transition_alias_resolves_transition_name() {
    let dir = tempfile::tempdir().unwrap();
    let config_path = write_config(&dir, "bulk-transition");
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/rest/api/3/issue/ENG-1/transitions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "transitions": [{"id": "31", "name": "Done"}]
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/rest/api/3/issue/ENG-1/transitions"))
        .and(body_string_contains("\"id\":\"31\""))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;

    base_command(&config_path, &server)
        .args(["issue", "bulk-transition", "ENG-1", "--to", "Done"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"operation\":\"transition\""))
        .stdout(predicate::str::contains("\"succeeded\":1"));
}

#[tokio::test]
async fn bulk_jql_dry_run_plans_without_mutating() {
    let dir = tempfile::tempdir().unwrap();
    let config_path = write_config(&dir, "bulk-jql");
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/rest/api/3/search/jql"))
        .and(body_string_contains("project = ENG"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "isLast": true,
            "issues": [
                {"key": "ENG-1", "fields": {}},
                {"key": "ENG-2", "fields": {}}
            ]
        })))
        .expect(1)
        .mount(&server)
        .await;

    base_command(&config_path, &server)
        .args([
            "--dry-run",
            "bulk",
            "assign",
            "--jql",
            "project = ENG",
            "--account-id",
            "abc123",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"dry_run\":true"))
        .stdout(predicate::str::contains("\"issue_count\":2"))
        .stdout(predicate::str::contains("/rest/api/3/issue/ENG-1/assignee"));
}

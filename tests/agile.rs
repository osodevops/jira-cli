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
default_board = 42
default_project = "ENG"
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
async fn board_list_and_sprint_current_use_agile_api() {
    let dir = tempfile::tempdir().unwrap();
    let config_path = write_config(&dir, "agile-main");
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/rest/agile/1.0/board"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "isLast": true,
            "values": [
                {"id": 42, "name": "Engineering Board", "type": "scrum", "location": {"projectKey": "ENG"}}
            ]
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/agile/1.0/board/42/sprint"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "isLast": true,
            "values": [
                {"id": 101, "name": "Sprint 101", "state": "active", "originBoardId": 42}
            ]
        })))
        .expect(1)
        .mount(&server)
        .await;

    base_command(&config_path, &server)
        .args(["board", "list", "--project", "ENG"])
        .assert()
        .success()
        .stdout(predicate::str::contains("Engineering Board"));

    base_command(&config_path, &server)
        .args(["sprint", "current"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"id\":101"))
        .stdout(predicate::str::contains("Sprint 101"));
}

#[tokio::test]
async fn sprint_and_epic_mutations_send_issue_payloads() {
    let dir = tempfile::tempdir().unwrap();
    let config_path = write_config(&dir, "agile-mutations");
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/rest/agile/1.0/sprint/101/issue"))
        .and(body_string_contains("\"issues\":[\"ENG-1\",\"ENG-2\"]"))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/rest/agile/1.0/epic/ENG-100/issue"))
        .and(body_string_contains("\"issues\":[\"ENG-1\"]"))
        .respond_with(ResponseTemplate::new(204))
        .expect(1)
        .mount(&server)
        .await;

    base_command(&config_path, &server)
        .args(["sprint", "add-issues", "101", "ENG-1", "ENG-2"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"sprint_id\":101"));

    base_command(&config_path, &server)
        .args(["epic", "add-issues", "ENG-100", "ENG-1"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"epic\":\"ENG-100\""));
}

#[tokio::test]
async fn current_sprint_macro_expands_to_concrete_sprint_id() {
    let dir = tempfile::tempdir().unwrap();
    let config_path = write_config(&dir, "agile-jql");
    let server = MockServer::start().await;

    Mock::given(method("GET"))
        .and(path("/rest/agile/1.0/board/42/sprint"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "isLast": true,
            "values": [
                {"id": 101, "name": "Sprint 101", "state": "active", "originBoardId": 42}
            ]
        })))
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("POST"))
        .and(path("/rest/api/3/search/jql"))
        .and(body_string_contains("sprint = 101"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "isLast": true,
            "issues": []
        })))
        .expect(1)
        .mount(&server)
        .await;

    base_command(&config_path, &server)
        .args([
            "issue",
            "list",
            "--jql",
            "project = ENG AND @current-sprint",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("[]"));
}

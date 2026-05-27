use assert_cmd::Command;
use predicates::prelude::*;
use serde_json::json;
use wiremock::matchers::{body_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn write_config(dir: &tempfile::TempDir) -> std::path::PathBuf {
    let config_path = dir.path().join("config.toml");
    std::fs::write(
        &config_path,
        r#"
[default]
active_profile = "prod"
output_format = "json"
page_size = 7
max_results = 1
no_input = true

[rate_limit]
retry_max = 0

[profiles.prod]
site = "example.atlassian.net"
email = "me@example.com"
"#,
    )
    .unwrap();
    config_path
}

fn command_with_config(config_path: &std::path::Path) -> Command {
    let mut command = Command::cargo_bin("jira").unwrap();
    command
        .env("JIRA_TOKEN", "token")
        .arg("--config")
        .arg(config_path)
        .arg("--compact");
    command
}

#[tokio::test]
async fn runtime_uses_config_output_page_size_and_max_results() {
    let dir = tempfile::tempdir().unwrap();
    let config_path = write_config(&dir);
    let server = MockServer::start().await;

    Mock::given(method("POST"))
        .and(path("/rest/api/3/search/jql"))
        .and(body_json(json!({
            "jql": "project = ENG",
            "maxResults": 7,
            "fields": ["summary","status","issuetype","priority","assignee","reporter","labels","components","fixVersions","created","updated","description"]
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "isLast": true,
            "issues": [
                {"key": "ENG-1", "fields": {"summary": "One"}},
                {"key": "ENG-2", "fields": {"summary": "Two"}}
            ]
        })))
        .mount(&server)
        .await;

    command_with_config(&config_path)
        .env("JIRA_API_BASE_URL", server.uri())
        .args(["issue", "list", "--jql", "project = ENG"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"ok\":true"))
        .stdout(predicate::str::contains("\"profile\":\"prod\""))
        .stdout(predicate::str::contains("\"key\":\"ENG-1\""))
        .stdout(predicate::str::contains("\"key\":\"ENG-2\"").not());
}

#[test]
fn runtime_uses_config_no_input_default() {
    let dir = tempfile::tempdir().unwrap();
    let config_path = write_config(&dir);

    command_with_config(&config_path)
        .args(["comment", "add", "ENG-1", "--body", "-"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("validation_error"));
}

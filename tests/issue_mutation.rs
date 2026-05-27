use assert_cmd::Command;
use predicates::prelude::*;
use serde_json::json;
use wiremock::matchers::{body_json, method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn base_command(server: &MockServer) -> Command {
    let mut command = Command::cargo_bin("jira").unwrap();
    command
        .env("JIRA_API_BASE_URL", server.uri())
        .env("JIRA_TOKEN", "token")
        .env("JIRA_EMAIL", "me@example.com")
        .env("JIRA_SITE", "example.atlassian.net")
        .arg("--output")
        .arg("json")
        .arg("--compact");
    command
}

#[tokio::test]
async fn issue_create_posts_fields_and_adf_description() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/rest/api/3/issue"))
        .and(body_json(json!({
            "fields": {
                "project": {"key": "ENG"},
                "issuetype": {"name": "Bug"},
                "summary": "Login fails",
                "description": {
                    "type": "doc",
                    "version": 1,
                    "content": [{
                        "type": "paragraph",
                        "content": [{"type": "text", "text": "Steps"}]
                    }]
                },
                "labels": ["auth"],
                "priority": {"name": "High"}
            }
        })))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({
            "id": "10000",
            "key": "ENG-1",
            "self": "http://example/rest/api/3/issue/10000"
        })))
        .mount(&server)
        .await;

    base_command(&server)
        .args([
            "issue",
            "create",
            "--project",
            "ENG",
            "--type",
            "Bug",
            "--summary",
            "Login fails",
            "--description",
            "Steps",
            "--label",
            "auth",
            "--priority",
            "High",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"key\":\"ENG-1\""));
}

#[tokio::test]
async fn issue_transition_resolves_transition_name() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/api/3/issue/ENG-1/transitions"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "transitions": [{"id": "31", "name": "Done"}]
        })))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/rest/api/3/issue/ENG-1/transitions"))
        .and(body_json(json!({
            "transition": {"id": "31"},
            "update": {
                "comment": [{
                    "add": {
                        "body": {
                            "type": "doc",
                            "version": 1,
                            "content": [{
                                "type": "paragraph",
                                "content": [{"type": "text", "text": "Done now"}]
                            }]
                        }
                    }
                }]
            }
        })))
        .respond_with(ResponseTemplate::new(204))
        .mount(&server)
        .await;

    base_command(&server)
        .args([
            "issue",
            "transition",
            "ENG-1",
            "Done",
            "--comment",
            "Done now",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"transitioned\":true"));
}

#[test]
fn destructive_issue_delete_requires_yes_with_no_input() {
    Command::cargo_bin("jira")
        .unwrap()
        .args(["--no-input", "--output", "json", "issue", "delete", "ENG-1"])
        .assert()
        .failure()
        .stderr(predicate::str::contains("requires --yes"));
}

#[test]
fn destructive_issue_delete_dry_run_does_not_require_confirmation() {
    Command::cargo_bin("jira")
        .unwrap()
        .args([
            "--no-input",
            "--dry-run",
            "--output",
            "json",
            "--compact",
            "issue",
            "delete",
            "ENG-1",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"method\":\"DELETE\""));
}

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
async fn comment_update_sends_visibility() {
    let server = MockServer::start().await;
    Mock::given(method("PUT"))
        .and(path("/rest/api/3/issue/ENG-1/comment/10001"))
        .and(body_json(json!({
            "body": {
                "type": "doc",
                "version": 1,
                "content": [{
                    "type": "paragraph",
                    "content": [{"type": "text", "text": "Internal"}]
                }]
            },
            "visibility": {"type": "role", "value": "Developers"}
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "id": "10001",
            "body": {
                "type": "doc",
                "version": 1,
                "content": [{
                    "type": "paragraph",
                    "content": [{"type": "text", "text": "Internal"}]
                }]
            }
        })))
        .mount(&server)
        .await;

    base_command(&server)
        .args([
            "comment",
            "update",
            "ENG-1",
            "10001",
            "--body",
            "Internal",
            "--visibility",
            "role:Developers",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"body_markdown\":\"Internal\""));
}

#[tokio::test]
async fn worklog_add_and_total_work() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/rest/api/3/issue/ENG-1/worklog"))
        .and(body_json(json!({
            "timeSpentSeconds": 5400,
            "comment": {
                "type": "doc",
                "version": 1,
                "content": [{
                    "type": "paragraph",
                    "content": [{"type": "text", "text": "Investigated"}]
                }]
            }
        })))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({
            "id": "20001",
            "timeSpentSeconds": 5400,
            "comment": {
                "type": "doc",
                "version": 1,
                "content": [{
                    "type": "paragraph",
                    "content": [{"type": "text", "text": "Investigated"}]
                }]
            }
        })))
        .mount(&server)
        .await;

    base_command(&server)
        .args([
            "worklog",
            "add",
            "ENG-1",
            "--time-spent",
            "1h 30m",
            "--comment",
            "Investigated",
        ])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"timeSpentSeconds\":5400"));

    Mock::given(method("GET"))
        .and(path("/rest/api/3/issue/ENG-1/worklog"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "worklogs": [
                {"id": "1", "timeSpentSeconds": 60},
                {"id": "2", "timeSpentSeconds": 120}
            ]
        })))
        .mount(&server)
        .await;

    base_command(&server)
        .args(["worklog", "total", "ENG-1"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"timeSpentSeconds\":180"));
}

#[tokio::test]
async fn metadata_reads_are_normalized() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/api/3/project"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([{
            "id": "10000",
            "key": "ENG",
            "name": "Engineering",
            "projectTypeKey": "software",
            "simplified": true
        }])))
        .mount(&server)
        .await;

    base_command(&server)
        .args(["project", "list"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"key\":\"ENG\""));

    Mock::given(method("GET"))
        .and(path("/rest/api/3/field"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([{
            "id": "summary",
            "name": "Summary",
            "custom": false,
            "schema": {"type": "string"}
        }])))
        .mount(&server)
        .await;

    base_command(&server)
        .args(["field", "view", "summary"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"name\":\"Summary\""));
}

#[tokio::test]
async fn attachment_upload_and_safe_download_work() {
    let server = MockServer::start().await;
    let dir = tempfile::tempdir().unwrap();
    let file = dir.path().join("log.txt");
    std::fs::write(&file, "hello").unwrap();

    Mock::given(method("POST"))
        .and(path("/rest/api/3/issue/ENG-1/attachments"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!([{
            "id": "30001",
            "filename": "log.txt",
            "size": 5
        }])))
        .mount(&server)
        .await;

    base_command(&server)
        .args(["attachment", "upload", "ENG-1", file.to_str().unwrap()])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"filename\":\"log.txt\""));

    Mock::given(method("GET"))
        .and(path("/download/30001"))
        .respond_with(ResponseTemplate::new(200).set_body_bytes("hello".as_bytes()))
        .mount(&server)
        .await;

    let out = dir.path().join("out");
    base_command(&server)
        .args([
            "attachment",
            "download",
            "--url",
            &format!("{}/download/30001", server.uri()),
            "--filename",
            "log.txt",
            "--to",
            out.to_str().unwrap(),
        ])
        .assert()
        .success();

    assert_eq!(
        std::fs::read_to_string(out.join("log.txt")).unwrap(),
        "hello"
    );

    base_command(&server)
        .args([
            "attachment",
            "download",
            "--url",
            &format!("{}/download/30001", server.uri()),
            "--filename",
            "../log.txt",
        ])
        .assert()
        .failure()
        .stderr(predicate::str::contains("attachment filename"));
}

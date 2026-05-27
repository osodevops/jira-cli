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
async fn issue_view_normalizes_description() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/api/3/issue/ENG-1"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "key": "ENG-1",
            "id": "10000",
            "fields": {
                "summary": "Broken login",
                "status": {"name": "In Progress", "statusCategory": {"key": "indeterminate"}},
                "issuetype": {"name": "Bug", "subtask": false},
                "description": {
                    "type": "doc",
                    "version": 1,
                    "content": [{
                        "type": "paragraph",
                        "content": [{"type": "text", "text": "ADF text"}]
                    }]
                }
            }
        })))
        .mount(&server)
        .await;

    base_command(&server)
        .args(["issue", "view", "ENG-1"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"key\":\"ENG-1\""))
        .stdout(predicate::str::contains(
            "\"description_markdown\":\"ADF text\"",
        ));
}

#[tokio::test]
async fn issue_list_follows_next_page_token() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/rest/api/3/search/jql"))
        .and(body_json(json!({
            "jql": "project = ENG",
            "maxResults": 50,
            "fields": ["summary","status","issuetype","priority","assignee","reporter","labels","components","fixVersions","created","updated","description"]
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "isLast": false,
            "nextPageToken": "page-2",
            "issues": [{
                "key": "ENG-1",
                "fields": {"summary": "One"}
            }]
        })))
        .mount(&server)
        .await;

    Mock::given(method("POST"))
        .and(path("/rest/api/3/search/jql"))
        .and(body_json(json!({
            "jql": "project = ENG",
            "maxResults": 50,
            "fields": ["summary","status","issuetype","priority","assignee","reporter","labels","components","fixVersions","created","updated","description"],
            "nextPageToken": "page-2"
        })))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({
            "isLast": true,
            "issues": [{
                "key": "ENG-2",
                "fields": {"summary": "Two"}
            }]
        })))
        .mount(&server)
        .await;

    base_command(&server)
        .args(["issue", "list", "--jql", "project = ENG", "--all"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"key\":\"ENG-1\""))
        .stdout(predicate::str::contains("\"key\":\"ENG-2\""));
}

#[tokio::test]
async fn comment_add_posts_adf() {
    let server = MockServer::start().await;
    Mock::given(method("POST"))
        .and(path("/rest/api/3/issue/ENG-1/comment"))
        .and(body_json(json!({
            "body": {
                "type": "doc",
                "version": 1,
                "content": [{
                    "type": "paragraph",
                    "content": [{"type": "text", "text": "Looks good"}]
                }]
            }
        })))
        .respond_with(ResponseTemplate::new(201).set_body_json(json!({
            "id": "10001",
            "body": {
                "type": "doc",
                "version": 1,
                "content": [{
                    "type": "paragraph",
                    "content": [{"type": "text", "text": "Looks good"}]
                }]
            }
        })))
        .mount(&server)
        .await;

    base_command(&server)
        .args(["comment", "add", "ENG-1", "--body", "Looks good"])
        .assert()
        .success()
        .stdout(predicate::str::contains("\"id\":\"10001\""))
        .stdout(predicate::str::contains("\"body_markdown\":\"Looks good\""));
}

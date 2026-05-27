use jira_cli::api::JiraClient;
use jira_cli::auth::AuthContext;
use jira_cli::config::profiles::AuthMethod;
use jira_cli::error::JiraCliError;
use serde_json::json;
use wiremock::matchers::{method, path};
use wiremock::{Mock, MockServer, ResponseTemplate};

fn auth() -> AuthContext {
    AuthContext {
        profile_name: "test".to_string(),
        site: "example.atlassian.net".to_string(),
        email: "me@example.com".to_string(),
        token: "token".to_string(),
        auth_method: AuthMethod::Token,
        cloud_id: None,
    }
}

fn client(server: &MockServer, max_retries: u32) -> JiraClient {
    JiraClient::new_with_base_url(auth(), Some(server.uri()), false, max_retries).unwrap()
}

#[tokio::test]
async fn retries_429_with_retry_after_then_succeeds() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/api/3/myself"))
        .respond_with(ResponseTemplate::new(429).insert_header("Retry-After", "0"))
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/api/3/myself"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"accountId": "abc"})))
        .expect(1)
        .mount(&server)
        .await;

    let response = client(&server, 2)
        .get("/rest/api/3/myself", &[])
        .await
        .unwrap();

    assert_eq!(response["accountId"], "abc");
}

#[tokio::test]
async fn retries_503_then_succeeds() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/api/3/myself"))
        .respond_with(ResponseTemplate::new(503).set_body_string("try again"))
        .up_to_n_times(1)
        .expect(1)
        .mount(&server)
        .await;
    Mock::given(method("GET"))
        .and(path("/rest/api/3/myself"))
        .respond_with(ResponseTemplate::new(200).set_body_json(json!({"accountId": "abc"})))
        .expect(1)
        .mount(&server)
        .await;

    let response = client(&server, 2)
        .get("/rest/api/3/myself", &[])
        .await
        .unwrap();

    assert_eq!(response["accountId"], "abc");
}

#[tokio::test]
async fn returns_rate_limited_after_retry_exhaustion() {
    let server = MockServer::start().await;
    Mock::given(method("GET"))
        .and(path("/rest/api/3/myself"))
        .respond_with(ResponseTemplate::new(429).insert_header("Retry-After", "0"))
        .expect(2)
        .mount(&server)
        .await;

    let error = client(&server, 1)
        .get("/rest/api/3/myself", &[])
        .await
        .unwrap_err();

    assert!(matches!(error, JiraCliError::RateLimited { .. }));
}

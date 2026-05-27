use crate::auth::AuthContext;
use crate::config::profiles::AuthMethod;
use crate::error::{JiraCliError, Result};
use crate::rate_limit::{backoff, retry_after, should_retry_status, DEFAULT_MAX_RETRIES};
use base64::Engine;
use reqwest::{multipart, Method, StatusCode};
use serde::Serialize;
use serde_json::Value;
use std::time::Duration;

#[derive(Debug, Clone)]
pub struct JiraClient {
    http: reqwest::Client,
    base_url: String,
    auth: AuthContext,
    max_retries: u32,
    debug_curl: bool,
}

impl JiraClient {
    pub fn new(auth: AuthContext) -> Result<Self> {
        Self::new_with_debug(auth, false)
    }

    pub fn new_with_debug(auth: AuthContext, debug_curl: bool) -> Result<Self> {
        Self::new_with_options(auth, debug_curl, DEFAULT_MAX_RETRIES)
    }

    pub fn new_with_options(auth: AuthContext, debug_curl: bool, max_retries: u32) -> Result<Self> {
        Self::new_with_base_url(auth, None, debug_curl, max_retries)
    }

    pub fn new_with_base_url(
        auth: AuthContext,
        base_url: Option<String>,
        debug_curl: bool,
        max_retries: u32,
    ) -> Result<Self> {
        let base_url = std::env::var("JIRA_API_BASE_URL")
            .ok()
            .or(base_url)
            .unwrap_or_else(|| default_base_url(&auth))
            .trim_end_matches('/')
            .to_string();
        let http = reqwest::Client::builder()
            .timeout(Duration::from_secs(30))
            .gzip(true)
            .pool_max_idle_per_host(8)
            .build()?;

        Ok(Self {
            http,
            base_url,
            auth,
            max_retries,
            debug_curl,
        })
    }

    pub fn site(&self) -> &str {
        &self.auth.site
    }

    pub fn profile_name(&self) -> &str {
        &self.auth.profile_name
    }

    pub async fn get(&self, path: &str, query: &[(&str, String)]) -> Result<Value> {
        self.request(Method::GET, path, query, Option::<&Value>::None)
            .await
    }

    pub async fn post_json<T: Serialize + ?Sized>(&self, path: &str, body: &T) -> Result<Value> {
        self.request(Method::POST, path, &[], Some(body)).await
    }

    pub async fn put_json<T: Serialize + ?Sized>(&self, path: &str, body: &T) -> Result<Value> {
        self.request(Method::PUT, path, &[], Some(body)).await
    }

    pub async fn delete(&self, path: &str) -> Result<Value> {
        self.request(Method::DELETE, path, &[], Option::<&Value>::None)
            .await
    }

    pub async fn delete_with_query(&self, path: &str, query: &[(&str, String)]) -> Result<Value> {
        self.request(Method::DELETE, path, query, Option::<&Value>::None)
            .await
    }

    pub async fn post_multipart(&self, path: &str, form: multipart::Form) -> Result<Value> {
        let url = self.url(path);
        if self.debug_curl {
            eprintln!(
                "{}",
                self.debug_curl_multipart(Method::POST, path, &["X-Atlassian-Token: no-check"])
            );
        }
        let response = self
            .add_auth(
                self.http
                    .post(&url)
                    .header("Accept", "application/json")
                    .header("X-Atlassian-Token", "no-check"),
            )
            .multipart(form)
            .send()
            .await?;
        handle_response(response).await
    }

    pub async fn get_bytes(&self, path: &str) -> Result<Vec<u8>> {
        let url = self.url(path);
        if self.debug_curl {
            eprintln!(
                "{}",
                self.debug_curl_with_query::<Value>(Method::GET, path, &[], None, Some("*/*"))
            );
        }
        let response = self
            .add_auth(self.http.get(&url).header("Accept", "*/*"))
            .send()
            .await?;
        if response.status().is_success() {
            return Ok(response.bytes().await?.to_vec());
        }
        let status = response.status();
        let text = response.text().await.unwrap_or_default();
        Err(JiraCliError::api(status.as_u16(), text))
    }

    async fn request<T: Serialize + ?Sized>(
        &self,
        method: Method,
        path: &str,
        query: &[(&str, String)],
        body: Option<&T>,
    ) -> Result<Value> {
        let url = self.url(path);
        let mut last_error = None;

        if self.debug_curl {
            eprintln!(
                "{}",
                self.debug_curl_with_query(method.clone(), path, query, body, None)
            );
        }

        for attempt in 0..=self.max_retries {
            let mut request = self
                .http
                .request(method.clone(), &url)
                .header("Accept", "application/json")
                .query(query);

            request = self.add_auth(request);

            if let Some(body) = body {
                request = request.json(body);
            }

            tracing::debug!(method = %method, url = %redact_url(&url), "Jira API request");
            let response = match request.send().await {
                Ok(response) => response,
                Err(error) => {
                    last_error = Some(JiraCliError::from(error));
                    if attempt < self.max_retries {
                        tokio::time::sleep(backoff(attempt)).await;
                        continue;
                    }
                    break;
                }
            };

            let status = response.status();
            if should_retry_status(status) && attempt < self.max_retries {
                let delay = retry_after(response.headers()).unwrap_or_else(|| backoff(attempt));
                tokio::time::sleep(delay).await;
                continue;
            }

            return handle_response(response).await;
        }

        Err(last_error.unwrap_or_else(|| JiraCliError::network("request retries exhausted")))
    }

    pub fn debug_curl<T: Serialize + ?Sized>(
        &self,
        method: Method,
        path: &str,
        body: Option<&T>,
    ) -> String {
        self.debug_curl_with_query(method, path, &[], body, None)
    }

    fn debug_curl_with_query<T: Serialize + ?Sized>(
        &self,
        method: Method,
        path: &str,
        query: &[(&str, String)],
        body: Option<&T>,
        accept: Option<&str>,
    ) -> String {
        let mut command = format!(
            "curl -X {} '{}'",
            method,
            redact_url(&self.url_with_query(path, query))
        );
        command.push_str(&format!(
            " -H 'Accept: {}'",
            accept.unwrap_or("application/json")
        ));
        command.push_str(" -H 'Authorization: <redacted>'");
        if body.is_some() {
            command.push_str(" -H 'Content-Type: application/json' --data '<json>'");
        }
        command
    }

    fn debug_curl_multipart(&self, method: Method, path: &str, headers: &[&str]) -> String {
        let mut command = format!("curl -X {} '{}'", method, redact_url(&self.url(path)));
        command.push_str(" -H 'Accept: application/json'");
        command.push_str(" -H 'Authorization: <redacted>'");
        for header in headers {
            command.push_str(&format!(" -H '{header}'"));
        }
        command.push_str(" --form 'file=@<path>'");
        command
    }

    fn url(&self, path: &str) -> String {
        if path.starts_with("http://") || path.starts_with("https://") {
            path.to_string()
        } else {
            format!("{}/{}", self.base_url, path.trim_start_matches('/'))
        }
    }

    fn url_with_query(&self, path: &str, query: &[(&str, String)]) -> String {
        let raw = self.url(path);
        if query.is_empty() {
            return raw;
        }

        let Ok(mut url) = reqwest::Url::parse(&raw) else {
            return raw;
        };
        {
            let mut pairs = url.query_pairs_mut();
            for (key, value) in query {
                pairs.append_pair(key, value);
            }
        }
        url.to_string()
    }

    fn add_auth(&self, request: reqwest::RequestBuilder) -> reqwest::RequestBuilder {
        match self.auth.auth_method {
            AuthMethod::OAuth => request.bearer_auth(&self.auth.token),
            AuthMethod::Token | AuthMethod::Basic => {
                let raw = format!("{}:{}", self.auth.email, self.auth.token);
                let encoded = base64::engine::general_purpose::STANDARD.encode(raw);
                request.header("Authorization", format!("Basic {encoded}"))
            }
        }
    }
}

fn default_base_url(auth: &AuthContext) -> String {
    match auth.auth_method {
        AuthMethod::OAuth => {
            let gateway = std::env::var("ATLASSIAN_API_BASE_URL")
                .unwrap_or_else(|_| "https://api.atlassian.com".to_string());
            if let Some(cloud_id) = &auth.cloud_id {
                format!("{}/ex/jira/{cloud_id}", gateway.trim_end_matches('/'))
            } else {
                format!("https://{}", auth.site)
            }
        }
        AuthMethod::Token | AuthMethod::Basic => format!("https://{}", auth.site),
    }
}

async fn handle_response(response: reqwest::Response) -> Result<Value> {
    let status = response.status();
    let headers = response.headers().clone();
    let text = response.text().await.unwrap_or_default();

    if status.is_success() {
        if text.trim().is_empty() {
            return Ok(Value::Null);
        }
        return Ok(serde_json::from_str(&text)?);
    }

    if status == StatusCode::TOO_MANY_REQUESTS {
        return Err(JiraCliError::RateLimited {
            retry_after_secs: retry_after(&headers)
                .map(|duration| duration.as_secs())
                .unwrap_or(60),
        });
    }

    let message = parse_error_message(&text).unwrap_or_else(|| {
        if text.trim().is_empty() {
            status.to_string()
        } else {
            text
        }
    });

    Err(JiraCliError::api(status.as_u16(), message))
}

fn parse_error_message(text: &str) -> Option<String> {
    let value: Value = serde_json::from_str(text).ok()?;
    if let Some(messages) = value.get("errorMessages").and_then(Value::as_array) {
        let joined = messages
            .iter()
            .filter_map(Value::as_str)
            .collect::<Vec<_>>()
            .join("; ");
        if !joined.is_empty() {
            return Some(joined);
        }
    }
    if let Some(errors) = value.get("errors").and_then(Value::as_object) {
        let joined = errors
            .iter()
            .map(|(field, error)| {
                format!("{field}: {}", error.as_str().unwrap_or("validation failed"))
            })
            .collect::<Vec<_>>()
            .join("; ");
        if !joined.is_empty() {
            return Some(joined);
        }
    }
    value
        .get("message")
        .and_then(Value::as_str)
        .map(ToOwned::to_owned)
}

fn redact_url(url: &str) -> String {
    let Ok(mut parsed) = reqwest::Url::parse(url) else {
        return url.replace("token=", "token=<redacted>");
    };
    let pairs = parsed
        .query_pairs()
        .map(|(key, value)| {
            let key_owned = key.into_owned();
            let value_owned = if is_sensitive_query_key(&key_owned) {
                "redacted".to_string()
            } else {
                value.into_owned()
            };
            (key_owned, value_owned)
        })
        .collect::<Vec<_>>();
    parsed.set_query(None);
    if !pairs.is_empty() {
        let mut query = parsed.query_pairs_mut();
        for (key, value) in pairs {
            query.append_pair(&key, &value);
        }
    }
    parsed.to_string()
}

fn is_sensitive_query_key(key: &str) -> bool {
    let key = key.to_ascii_lowercase();
    key.contains("token") || key.contains("secret") || key == "key" || key == "authorization"
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::auth::AuthContext;

    fn auth() -> AuthContext {
        AuthContext {
            profile_name: "default".to_string(),
            site: "example.atlassian.net".to_string(),
            email: "bot@example.com".to_string(),
            token: "secret-token".to_string(),
            auth_method: AuthMethod::Token,
            cloud_id: None,
        }
    }

    #[test]
    fn debug_curl_redacts_auth_and_body() {
        let client = JiraClient::new_with_debug(auth(), true).unwrap();
        let body = serde_json::json!({"summary": "Private"});

        let command = client.debug_curl(Method::POST, "/rest/api/3/issue", Some(&body));

        assert!(command.contains("Authorization: <redacted>"));
        assert!(command.contains("--data '<json>'"));
        assert!(!command.contains("secret-token"));
        assert!(!command.contains("Private"));
    }

    #[test]
    fn redacts_sensitive_query_values() {
        let redacted =
            redact_url("https://example.atlassian.net/rest/api/3/search?token=abc&page=2");

        assert!(redacted.contains("token=redacted"));
        assert!(redacted.contains("page=2"));
        assert!(!redacted.contains("abc"));
    }
}

use crate::api::JiraClient;
use crate::error::Result;
use serde_json::{json, Value};

#[derive(Debug, Clone)]
pub struct SearchOptions {
    pub jql: String,
    pub fields: Vec<String>,
    pub page_size: u32,
    pub max: Option<usize>,
    pub all: bool,
}

impl SearchOptions {
    pub fn effective_max(&self) -> Option<usize> {
        if self.all {
            self.max
        } else {
            self.max.or(Some(1000))
        }
    }
}

pub async fn search_issues(client: &JiraClient, options: SearchOptions) -> Result<Vec<Value>> {
    let mut issues = Vec::new();
    let mut next_page_token: Option<String> = None;

    loop {
        let mut body = json!({
            "jql": options.jql,
            "maxResults": options.page_size,
        });

        if !options.fields.is_empty() {
            body["fields"] = json!(options.fields);
        }

        if let Some(token) = &next_page_token {
            body["nextPageToken"] = json!(token);
        }

        let page = client.post_json("/rest/api/3/search/jql", &body).await?;
        if let Some(page_issues) = page.get("issues").and_then(Value::as_array) {
            for issue in page_issues {
                issues.push(issue.clone());
                if let Some(max) = options.effective_max() {
                    if issues.len() >= max {
                        return Ok(issues);
                    }
                }
            }
        }

        let is_last = page
            .get("isLast")
            .and_then(Value::as_bool)
            .unwrap_or_else(|| page.get("nextPageToken").is_none());
        if is_last {
            break;
        }

        next_page_token = page
            .get("nextPageToken")
            .and_then(Value::as_str)
            .map(ToOwned::to_owned);

        if next_page_token.is_none() {
            break;
        }
    }

    Ok(issues)
}

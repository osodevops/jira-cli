use crate::api::pagination::{search_issues, SearchOptions};
use crate::api::JiraClient;
use crate::error::Result;
use reqwest::multipart;
use serde_json::{json, Value};
use std::path::PathBuf;

pub async fn get_issue(client: &JiraClient, key: &str, fields: &[String]) -> Result<Value> {
    let mut query = Vec::new();
    if !fields.is_empty() {
        query.push(("fields", fields.join(",")));
    }
    client
        .get(&format!("/rest/api/3/issue/{key}"), &query)
        .await
}

pub async fn list_issues(client: &JiraClient, options: SearchOptions) -> Result<Vec<Value>> {
    search_issues(client, options).await
}

pub async fn create_issue(client: &JiraClient, body: Value) -> Result<Value> {
    client.post_json("/rest/api/3/issue", &body).await
}

pub async fn edit_issue(client: &JiraClient, key: &str, body: Value) -> Result<Value> {
    client
        .put_json(&format!("/rest/api/3/issue/{key}"), &body)
        .await
}

pub async fn delete_issue(client: &JiraClient, key: &str, delete_subtasks: bool) -> Result<Value> {
    client
        .delete_with_query(
            &format!("/rest/api/3/issue/{key}"),
            &[("deleteSubtasks", delete_subtasks.to_string())],
        )
        .await
}

pub async fn assign_issue(
    client: &JiraClient,
    key: &str,
    account_id: Option<String>,
) -> Result<Value> {
    let body = match account_id {
        Some(account_id) => json!({"accountId": account_id}),
        None => json!(null),
    };
    client
        .put_json(&format!("/rest/api/3/issue/{key}/assignee"), &body)
        .await
}

pub async fn list_transitions(
    client: &JiraClient,
    key: &str,
    expand_fields: bool,
) -> Result<Value> {
    let query = if expand_fields {
        vec![("expand", "transitions.fields".to_string())]
    } else {
        Vec::new()
    };
    client
        .get(&format!("/rest/api/3/issue/{key}/transitions"), &query)
        .await
}

pub async fn transition_issue(client: &JiraClient, key: &str, body: Value) -> Result<Value> {
    client
        .post_json(&format!("/rest/api/3/issue/{key}/transitions"), &body)
        .await
}

pub async fn create_issue_link(client: &JiraClient, body: Value) -> Result<Value> {
    client.post_json("/rest/api/3/issueLink", &body).await
}

pub async fn delete_issue_link(client: &JiraClient, link_id: &str) -> Result<Value> {
    client
        .delete(&format!("/rest/api/3/issueLink/{link_id}"))
        .await
}

pub async fn list_comments(client: &JiraClient, key: &str) -> Result<Value> {
    client
        .get(&format!("/rest/api/3/issue/{key}/comment"), &[])
        .await
}

pub async fn get_comment(client: &JiraClient, key: &str, id: &str) -> Result<Value> {
    client
        .get(&format!("/rest/api/3/issue/{key}/comment/{id}"), &[])
        .await
}

pub async fn add_comment(client: &JiraClient, key: &str, body: Value) -> Result<Value> {
    client
        .post_json(&format!("/rest/api/3/issue/{key}/comment"), &body)
        .await
}

pub async fn update_comment(
    client: &JiraClient,
    key: &str,
    id: &str,
    body: Value,
) -> Result<Value> {
    client
        .put_json(&format!("/rest/api/3/issue/{key}/comment/{id}"), &body)
        .await
}

pub async fn delete_comment(client: &JiraClient, key: &str, id: &str) -> Result<Value> {
    client
        .delete(&format!("/rest/api/3/issue/{key}/comment/{id}"))
        .await
}

pub async fn list_worklogs(client: &JiraClient, key: &str) -> Result<Value> {
    client
        .get(&format!("/rest/api/3/issue/{key}/worklog"), &[])
        .await
}

pub async fn get_worklog(client: &JiraClient, key: &str, id: &str) -> Result<Value> {
    client
        .get(&format!("/rest/api/3/issue/{key}/worklog/{id}"), &[])
        .await
}

pub async fn add_worklog(client: &JiraClient, key: &str, body: Value) -> Result<Value> {
    client
        .post_json(&format!("/rest/api/3/issue/{key}/worklog"), &body)
        .await
}

pub async fn update_worklog(
    client: &JiraClient,
    key: &str,
    id: &str,
    body: Value,
) -> Result<Value> {
    client
        .put_json(&format!("/rest/api/3/issue/{key}/worklog/{id}"), &body)
        .await
}

pub async fn delete_worklog(client: &JiraClient, key: &str, id: &str) -> Result<Value> {
    client
        .delete(&format!("/rest/api/3/issue/{key}/worklog/{id}"))
        .await
}

pub async fn list_attachments(client: &JiraClient, key: &str) -> Result<Value> {
    let issue = get_issue(client, key, &["attachment".to_string()]).await?;
    Ok(issue
        .get("fields")
        .and_then(|fields| fields.get("attachment"))
        .cloned()
        .unwrap_or_else(|| json!([])))
}

pub async fn upload_attachments(
    client: &JiraClient,
    key: &str,
    files: Vec<PathBuf>,
) -> Result<Value> {
    let mut form = multipart::Form::new();
    for path in files {
        let file_name = path
            .file_name()
            .and_then(|name| name.to_str())
            .unwrap_or("attachment")
            .to_string();
        let bytes = std::fs::read(&path)?;
        let mime = mime_guess::from_path(&path)
            .first_or_octet_stream()
            .to_string();
        let part = multipart::Part::bytes(bytes)
            .file_name(file_name)
            .mime_str(&mime)
            .map_err(|err| {
                crate::error::JiraCliError::validation(format!(
                    "invalid attachment MIME type: {err}"
                ))
            })?;
        form = form.part("file", part);
    }
    client
        .post_multipart(&format!("/rest/api/3/issue/{key}/attachments"), form)
        .await
}

pub async fn download_attachment(client: &JiraClient, content_url: &str) -> Result<Vec<u8>> {
    client.get_bytes(content_url).await
}

pub async fn delete_attachment(client: &JiraClient, id: &str) -> Result<Value> {
    client.delete(&format!("/rest/api/3/attachment/{id}")).await
}

pub async fn list_projects(client: &JiraClient) -> Result<Value> {
    client.get("/rest/api/3/project", &[]).await
}

pub async fn get_project(client: &JiraClient, key: &str) -> Result<Value> {
    client.get(&format!("/rest/api/3/project/{key}"), &[]).await
}

pub async fn project_components(client: &JiraClient, key: &str) -> Result<Value> {
    client
        .get(&format!("/rest/api/3/project/{key}/components"), &[])
        .await
}

pub async fn project_versions(client: &JiraClient, key: &str) -> Result<Value> {
    client
        .get(&format!("/rest/api/3/project/{key}/versions"), &[])
        .await
}

pub async fn list_fields(client: &JiraClient) -> Result<Value> {
    client.get("/rest/api/3/field", &[]).await
}

pub async fn get_field(client: &JiraClient, id: &str) -> Result<Value> {
    let fields = list_fields(client).await?;
    let found = fields.as_array().and_then(|fields| {
        fields
            .iter()
            .find(|field| field.get("id").and_then(Value::as_str) == Some(id))
            .cloned()
    });
    found.ok_or_else(|| crate::error::JiraCliError::not_found(format!("field `{id}` not found")))
}

pub async fn search_users(client: &JiraClient, query: &str) -> Result<Value> {
    client
        .get("/rest/api/3/user/search", &[("query", query.to_string())])
        .await
}

pub async fn get_user(client: &JiraClient, account_id: &str) -> Result<Value> {
    client
        .get("/rest/api/3/user", &[("accountId", account_id.to_string())])
        .await
}

pub async fn current_user(client: &JiraClient) -> Result<Value> {
    client.get("/rest/api/3/myself", &[]).await
}

pub async fn list_boards(client: &JiraClient, project_key_or_id: Option<&str>) -> Result<Value> {
    let mut query = Vec::new();
    if let Some(project_key_or_id) = project_key_or_id {
        query.push(("projectKeyOrId", project_key_or_id.to_string()));
    }
    paginate_agile_array(client, "/rest/agile/1.0/board", query, "values").await
}

pub async fn get_board(client: &JiraClient, board_id: u64) -> Result<Value> {
    client
        .get(&format!("/rest/agile/1.0/board/{board_id}"), &[])
        .await
}

pub async fn get_board_configuration(client: &JiraClient, board_id: u64) -> Result<Value> {
    client
        .get(
            &format!("/rest/agile/1.0/board/{board_id}/configuration"),
            &[],
        )
        .await
}

pub async fn get_board_backlog(client: &JiraClient, board_id: u64) -> Result<Value> {
    paginate_agile_array(
        client,
        &format!("/rest/agile/1.0/board/{board_id}/backlog"),
        Vec::new(),
        "issues",
    )
    .await
}

pub async fn list_sprints(
    client: &JiraClient,
    board_id: u64,
    state: Option<&str>,
) -> Result<Value> {
    let mut query = Vec::new();
    if let Some(state) = state {
        query.push(("state", state.to_string()));
    }
    paginate_agile_array(
        client,
        &format!("/rest/agile/1.0/board/{board_id}/sprint"),
        query,
        "values",
    )
    .await
}

pub async fn get_sprint(client: &JiraClient, sprint_id: u64) -> Result<Value> {
    client
        .get(&format!("/rest/agile/1.0/sprint/{sprint_id}"), &[])
        .await
}

pub async fn create_sprint(client: &JiraClient, body: Value) -> Result<Value> {
    client.post_json("/rest/agile/1.0/sprint", &body).await
}

pub async fn update_sprint(client: &JiraClient, sprint_id: u64, body: Value) -> Result<Value> {
    client
        .put_json(&format!("/rest/agile/1.0/sprint/{sprint_id}"), &body)
        .await
}

pub async fn add_issues_to_sprint(
    client: &JiraClient,
    sprint_id: u64,
    issues: &[String],
) -> Result<Value> {
    client
        .post_json(
            &format!("/rest/agile/1.0/sprint/{sprint_id}/issue"),
            &json!({ "issues": issues }),
        )
        .await
}

pub async fn remove_issues_from_sprint(client: &JiraClient, issues: &[String]) -> Result<Value> {
    client
        .post_json(
            "/rest/agile/1.0/backlog/issue",
            &json!({ "issues": issues }),
        )
        .await
}

pub async fn list_epics(client: &JiraClient, board_id: u64) -> Result<Value> {
    paginate_agile_array(
        client,
        &format!("/rest/agile/1.0/board/{board_id}/epic"),
        Vec::new(),
        "values",
    )
    .await
}

pub async fn get_epic(client: &JiraClient, epic_id_or_key: &str) -> Result<Value> {
    client
        .get(&format!("/rest/agile/1.0/epic/{epic_id_or_key}"), &[])
        .await
}

pub async fn add_issues_to_epic(
    client: &JiraClient,
    epic_id_or_key: &str,
    issues: &[String],
) -> Result<Value> {
    client
        .post_json(
            &format!("/rest/agile/1.0/epic/{epic_id_or_key}/issue"),
            &json!({ "issues": issues }),
        )
        .await
}

pub async fn remove_issues_from_epic(client: &JiraClient, issues: &[String]) -> Result<Value> {
    client
        .post_json(
            "/rest/agile/1.0/epic/none/issue",
            &json!({ "issues": issues }),
        )
        .await
}

async fn paginate_agile_array(
    client: &JiraClient,
    path: &str,
    base_query: Vec<(&str, String)>,
    array_key: &str,
) -> Result<Value> {
    let mut start_at = 0_u64;
    let max_results = 50_u64;
    let mut values = Vec::new();

    loop {
        let mut query = base_query.clone();
        query.push(("startAt", start_at.to_string()));
        query.push(("maxResults", max_results.to_string()));
        let page = client.get(path, &query).await?;
        let page_values = page
            .get(array_key)
            .and_then(Value::as_array)
            .cloned()
            .unwrap_or_default();
        let page_len = page_values.len() as u64;
        values.extend(page_values);

        let is_last = page
            .get("isLast")
            .and_then(Value::as_bool)
            .unwrap_or_else(|| {
                page.get("total")
                    .and_then(Value::as_u64)
                    .is_some_and(|total| start_at + page_len >= total)
                    || page_len == 0
            });
        if is_last {
            break;
        }
        start_at += page
            .get("maxResults")
            .and_then(Value::as_u64)
            .unwrap_or(max_results)
            .max(page_len.max(1));
    }

    Ok(Value::Array(values))
}

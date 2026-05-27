use crate::adf;
use serde_json::{json, Value};

pub fn normalize_issue(issue: &Value, site: &str) -> Value {
    let fields = issue.get("fields").unwrap_or(&Value::Null);
    let key = issue.get("key").and_then(Value::as_str).unwrap_or_default();
    let description_adf = fields.get("description").cloned().unwrap_or(Value::Null);
    let custom = collect_custom_fields(fields);

    json!({
        "key": key,
        "id": issue.get("id").cloned().unwrap_or(Value::Null),
        "self": issue.get("self").cloned().unwrap_or(Value::Null),
        "url": if key.is_empty() { Value::Null } else { json!(format!("https://{site}/browse/{key}")) },
        "summary": fields.get("summary").cloned().unwrap_or(Value::Null),
        "status": normalize_status(fields.get("status")),
        "type": normalize_issue_type(fields.get("issuetype")),
        "priority": normalize_named(fields.get("priority")),
        "assignee": normalize_user(fields.get("assignee")),
        "reporter": normalize_user(fields.get("reporter")),
        "labels": fields.get("labels").cloned().unwrap_or_else(|| json!([])),
        "components": normalize_named_array(fields.get("components")),
        "fixVersions": normalize_named_array(fields.get("fixVersions")),
        "created": fields.get("created").cloned().unwrap_or(Value::Null),
        "updated": fields.get("updated").cloned().unwrap_or(Value::Null),
        "description_markdown": if description_adf.is_null() { Value::Null } else { json!(adf::to_markdown(&description_adf)) },
        "description_adf": description_adf,
        "custom": custom,
    })
}

pub fn normalize_comment(comment: &Value) -> Value {
    let body = comment.get("body").cloned().unwrap_or(Value::Null);
    json!({
        "id": comment.get("id").cloned().unwrap_or(Value::Null),
        "author": normalize_user(comment.get("author")),
        "created": comment.get("created").cloned().unwrap_or(Value::Null),
        "updated": comment.get("updated").cloned().unwrap_or(Value::Null),
        "body_markdown": if body.is_null() { Value::Null } else { json!(adf::to_markdown(&body)) },
        "body_adf": body,
    })
}

pub fn normalize_worklog(worklog: &Value) -> Value {
    let comment = worklog.get("comment").cloned().unwrap_or(Value::Null);
    json!({
        "id": worklog.get("id").cloned().unwrap_or(Value::Null),
        "issueId": worklog.get("issueId").cloned().unwrap_or(Value::Null),
        "author": normalize_user(worklog.get("author")),
        "updateAuthor": normalize_user(worklog.get("updateAuthor")),
        "created": worklog.get("created").cloned().unwrap_or(Value::Null),
        "updated": worklog.get("updated").cloned().unwrap_or(Value::Null),
        "started": worklog.get("started").cloned().unwrap_or(Value::Null),
        "timeSpent": worklog.get("timeSpent").cloned().unwrap_or(Value::Null),
        "timeSpentSeconds": worklog.get("timeSpentSeconds").cloned().unwrap_or(Value::Null),
        "comment_markdown": if comment.is_null() { Value::Null } else { json!(adf::to_markdown(&comment)) },
        "comment_adf": comment,
        "visibility": worklog.get("visibility").cloned().unwrap_or(Value::Null),
    })
}

pub fn normalize_attachment(attachment: &Value) -> Value {
    json!({
        "id": attachment.get("id").cloned().unwrap_or(Value::Null),
        "filename": attachment.get("filename").cloned().unwrap_or(Value::Null),
        "size": attachment.get("size").cloned().unwrap_or(Value::Null),
        "mimeType": attachment.get("mimeType").cloned().unwrap_or(Value::Null),
        "content": attachment.get("content").cloned().unwrap_or(Value::Null),
        "thumbnail": attachment.get("thumbnail").cloned().unwrap_or(Value::Null),
        "author": normalize_user(attachment.get("author")),
        "created": attachment.get("created").cloned().unwrap_or(Value::Null),
    })
}

pub fn normalize_project(project: &Value) -> Value {
    json!({
        "id": project.get("id").cloned().unwrap_or(Value::Null),
        "key": project.get("key").cloned().unwrap_or(Value::Null),
        "name": project.get("name").cloned().unwrap_or(Value::Null),
        "projectTypeKey": project.get("projectTypeKey").cloned().unwrap_or(Value::Null),
        "simplified": project.get("simplified").cloned().unwrap_or(Value::Null),
        "lead": normalize_user(project.get("lead")),
    })
}

pub fn normalize_field(field: &Value) -> Value {
    json!({
        "id": field.get("id").cloned().unwrap_or(Value::Null),
        "name": field.get("name").cloned().unwrap_or(Value::Null),
        "custom": field.get("custom").cloned().unwrap_or(Value::Null),
        "orderable": field.get("orderable").cloned().unwrap_or(Value::Null),
        "navigable": field.get("navigable").cloned().unwrap_or(Value::Null),
        "searchable": field.get("searchable").cloned().unwrap_or(Value::Null),
        "schema": field.get("schema").cloned().unwrap_or(Value::Null),
    })
}

pub fn normalize_user_public(user: &Value) -> Value {
    normalize_user(Some(user))
}

pub fn normalize_transition(transition: &Value) -> Value {
    json!({
        "id": transition.get("id").cloned().unwrap_or(Value::Null),
        "name": transition.get("name").cloned().unwrap_or(Value::Null),
        "to": normalize_status(transition.get("to")),
        "hasScreen": transition.get("hasScreen").cloned().unwrap_or(Value::Null),
        "isGlobal": transition.get("isGlobal").cloned().unwrap_or(Value::Null),
        "isInitial": transition.get("isInitial").cloned().unwrap_or(Value::Null),
        "fields": transition.get("fields").cloned().unwrap_or(Value::Null),
    })
}

fn normalize_status(status: Option<&Value>) -> Value {
    json!({
        "name": status.and_then(|v| v.get("name")).cloned().unwrap_or(Value::Null),
        "category": status
            .and_then(|v| v.get("statusCategory"))
            .and_then(|v| v.get("key"))
            .cloned()
            .unwrap_or(Value::Null),
    })
}

fn normalize_issue_type(value: Option<&Value>) -> Value {
    json!({
        "name": value.and_then(|v| v.get("name")).cloned().unwrap_or(Value::Null),
        "subtask": value.and_then(|v| v.get("subtask")).cloned().unwrap_or(Value::Bool(false)),
    })
}

fn normalize_named(value: Option<&Value>) -> Value {
    match value {
        Some(Value::Object(map)) => json!({
            "id": map.get("id").cloned().unwrap_or(Value::Null),
            "name": map.get("name").cloned().unwrap_or(Value::Null),
        }),
        _ => Value::Null,
    }
}

fn normalize_user(value: Option<&Value>) -> Value {
    match value {
        Some(Value::Object(map)) => json!({
            "accountId": map.get("accountId").cloned().unwrap_or(Value::Null),
            "displayName": map.get("displayName").cloned().unwrap_or(Value::Null),
            "emailAddress": map.get("emailAddress").cloned().unwrap_or(Value::Null),
        }),
        _ => Value::Null,
    }
}

fn normalize_named_array(value: Option<&Value>) -> Value {
    Value::Array(
        value
            .and_then(Value::as_array)
            .unwrap_or(&Vec::new())
            .iter()
            .map(|item| item.get("name").cloned().unwrap_or(Value::Null))
            .collect(),
    )
}

fn collect_custom_fields(fields: &Value) -> Value {
    let mut custom = serde_json::Map::new();
    if let Value::Object(map) = fields {
        for (key, value) in map {
            if key.starts_with("customfield_") {
                custom.insert(key.clone(), value.clone());
            }
        }
    }
    Value::Object(custom)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn normalizes_basic_issue() {
        let raw = json!({
            "key": "ENG-1",
            "id": "10000",
            "fields": {
                "summary": "Test",
                "status": {"name": "Done", "statusCategory": {"key": "done"}},
                "description": {"type": "doc", "version": 1, "content": [{"type": "paragraph", "content": [{"type": "text", "text": "Hello"}]}]}
            }
        });
        let normalized = normalize_issue(&raw, "example.atlassian.net");
        assert_eq!(normalized["key"], "ENG-1");
        assert_eq!(normalized["description_markdown"], "Hello");
    }
}

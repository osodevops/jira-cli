use serde_json::{json, Value};

pub fn from_markdown(markdown: &str) -> Value {
    let content = markdown
        .split("\n\n")
        .filter(|paragraph| !paragraph.trim().is_empty())
        .map(|paragraph| {
            json!({
                "type": "paragraph",
                "content": [{"type": "text", "text": paragraph.trim()}],
            })
        })
        .collect::<Vec<_>>();

    json!({
        "type": "doc",
        "version": 1,
        "content": content,
    })
}

pub fn to_markdown(value: &Value) -> String {
    let mut out = String::new();
    walk(value, &mut out);
    normalize_output(out)
}

pub fn to_plain(value: &Value) -> String {
    to_markdown(value)
}

fn walk(value: &Value, out: &mut String) {
    match value {
        Value::Object(map) => match map.get("type").and_then(Value::as_str) {
            Some("text") => {
                if let Some(text) = map.get("text").and_then(Value::as_str) {
                    out.push_str(text);
                }
            }
            Some("hardBreak") => out.push('\n'),
            Some("paragraph") | Some("heading") => {
                walk_content(map.get("content"), out);
                out.push_str("\n\n");
            }
            Some("bulletList") | Some("orderedList") => {
                if let Some(items) = map.get("content").and_then(Value::as_array) {
                    for item in items {
                        out.push_str("- ");
                        walk(item, out);
                        if !out.ends_with('\n') {
                            out.push('\n');
                        }
                    }
                    out.push('\n');
                }
            }
            Some("listItem") => walk_content(map.get("content"), out),
            Some("codeBlock") => {
                out.push_str("```\n");
                walk_content(map.get("content"), out);
                out.push_str("\n```\n\n");
            }
            _ => walk_content(map.get("content"), out),
        },
        Value::Array(items) => {
            for item in items {
                walk(item, out);
            }
        }
        _ => {}
    }
}

fn walk_content(content: Option<&Value>, out: &mut String) {
    if let Some(content) = content {
        walk(content, out);
    }
}

fn normalize_output(mut out: String) -> String {
    while out.contains("\n\n\n") {
        out = out.replace("\n\n\n", "\n\n");
    }
    out.trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn markdown_to_adf_to_markdown_roundtrip_basic_text() {
        let adf = from_markdown("Hello\n\nWorld");
        assert_eq!(to_markdown(&adf), "Hello\n\nWorld");
    }
}

use comfy_table::{presets::UTF8_FULL, Cell, Table};
use serde_json::Value;

pub fn render(value: &Value) -> String {
    match value {
        Value::Array(items) => render_array(items),
        Value::Object(_) => render_object(value),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

fn render_array(items: &[Value]) -> String {
    if items.is_empty() {
        return String::new();
    }

    let headers = collect_headers(items);
    let mut table = Table::new();
    table.load_preset(UTF8_FULL);
    table.set_header(headers.iter().map(Cell::new));

    for item in items {
        table.add_row(headers.iter().map(|header| {
            let value = item.get(header).unwrap_or(&Value::Null);
            Cell::new(cell_text(value))
        }));
    }

    table.to_string()
}

fn render_object(value: &Value) -> String {
    let mut table = Table::new();
    table.load_preset(UTF8_FULL);
    table.set_header(["field", "value"]);

    if let Value::Object(map) = value {
        for (key, value) in map {
            table.add_row([Cell::new(key), Cell::new(cell_text(value))]);
        }
    }

    table.to_string()
}

fn collect_headers(items: &[Value]) -> Vec<String> {
    let preferred = [
        "key", "summary", "status", "type", "assignee", "updated", "created",
    ];
    let mut headers = Vec::new();

    for header in preferred {
        if items.iter().any(|item| item.get(header).is_some()) {
            headers.push(header.to_string());
        }
    }

    if headers.is_empty() {
        if let Some(Value::Object(map)) = items.first() {
            headers.extend(map.keys().take(8).cloned());
        }
    }

    headers
}

fn cell_text(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        Value::Bool(flag) => flag.to_string(),
        Value::Number(number) => number.to_string(),
        Value::Array(items) => items.iter().map(cell_text).collect::<Vec<_>>().join(", "),
        Value::Object(map) => {
            if let Some(Value::String(name)) = map.get("name") {
                name.clone()
            } else if let Some(Value::String(name)) = map.get("displayName") {
                name.clone()
            } else {
                serde_json::to_string(value).unwrap_or_default()
            }
        }
    }
}

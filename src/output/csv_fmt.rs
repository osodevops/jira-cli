use crate::error::Result;
use serde_json::Value;

pub fn render(value: &Value, delimiter: u8) -> Result<String> {
    let mut writer = csv::WriterBuilder::new()
        .delimiter(delimiter)
        .from_writer(Vec::new());

    match value {
        Value::Array(items) => {
            let headers = collect_headers(items);
            writer.write_record(&headers)?;
            for item in items {
                writer.write_record(
                    headers
                        .iter()
                        .map(|header| item.get(header).map(cell_text).unwrap_or_else(String::new)),
                )?;
            }
        }
        Value::Object(map) => {
            writer.write_record(["field", "value"])?;
            for (key, value) in map {
                writer.write_record([key.clone(), cell_text(value)])?;
            }
        }
        other => {
            writer.write_record(["value"])?;
            writer.write_record([cell_text(other)])?;
        }
    }

    let bytes = writer.into_inner().map_err(|error| error.into_error())?;
    Ok(String::from_utf8_lossy(&bytes).into_owned())
}

fn collect_headers(items: &[Value]) -> Vec<String> {
    let mut headers = Vec::new();
    for item in items {
        if let Value::Object(map) = item {
            for key in map.keys() {
                if !headers.contains(key) {
                    headers.push(key.clone());
                }
            }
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
        Value::Object(_) => serde_json::to_string(value).unwrap_or_default(),
    }
}

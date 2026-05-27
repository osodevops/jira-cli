pub mod csv_fmt;
pub mod table;

use crate::cli::GlobalArgs;
use crate::error::{JiraCliError, Result};
use clap::ValueEnum;
use is_terminal::IsTerminal;
use serde::Serialize;
use serde_json::{json, Value};
use std::io::Write;

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq, ValueEnum)]
pub enum OutputFormat {
    #[default]
    Auto,
    Table,
    Json,
    Jsonl,
    Csv,
    Tsv,
    Yaml,
    Plain,
}

impl OutputFormat {
    pub fn resolved(self) -> Self {
        match self {
            Self::Auto => {
                if std::io::stdout().is_terminal() {
                    Self::Table
                } else {
                    Self::Json
                }
            }
            other => other,
        }
    }

    pub fn is_machine_readable(self) -> bool {
        matches!(self.resolved(), Self::Json | Self::Jsonl | Self::Yaml)
    }
}

impl std::fmt::Display for OutputFormat {
    fn fmt(&self, formatter: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        let name = match self {
            Self::Auto => "auto",
            Self::Table => "table",
            Self::Json => "json",
            Self::Jsonl => "jsonl",
            Self::Csv => "csv",
            Self::Tsv => "tsv",
            Self::Yaml => "yaml",
            Self::Plain => "plain",
        };
        write!(formatter, "{name}")
    }
}

#[derive(Debug, Clone, Serialize)]
pub struct ResponseMeta {
    pub schema_version: &'static str,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub profile: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub site: Option<String>,
    #[serde(skip_serializing_if = "Option::is_none")]
    pub request_id: Option<String>,
}

impl ResponseMeta {
    pub fn from_global(global: &GlobalArgs) -> Self {
        Self {
            schema_version: "1",
            profile: global.profile.clone(),
            site: global.site.clone(),
            request_id: None,
        }
    }

    pub fn with_request_id(mut self, request_id: impl Into<String>) -> Self {
        self.request_id = Some(request_id.into());
        self
    }
}

pub fn print_value(data: &Value, meta: ResponseMeta, global: &GlobalArgs) -> Result<()> {
    if global.quiet {
        return Ok(());
    }

    let projected = match parse_fields(&global.fields)? {
        Some(fields) if !fields.is_empty() => project_fields(data, &fields),
        _ => data.clone(),
    };

    let rendered = render_value(&projected, meta, global)?;
    let mut stdout = std::io::stdout();
    stdout.write_all(rendered.as_bytes())?;
    if !rendered.ends_with('\n') {
        stdout.write_all(b"\n")?;
    }
    Ok(())
}

pub fn render_value(data: &Value, meta: ResponseMeta, global: &GlobalArgs) -> Result<String> {
    match global.output.resolved() {
        OutputFormat::Auto => unreachable!("output format should be resolved"),
        OutputFormat::Json => {
            let envelope = envelope(data.clone(), meta);
            if global.compact {
                Ok(serde_json::to_string(&envelope)?)
            } else {
                Ok(serde_json::to_string_pretty(&envelope)?)
            }
        }
        OutputFormat::Jsonl => render_jsonl(data, meta, global.compact),
        OutputFormat::Yaml => {
            let envelope = envelope(data.clone(), meta);
            Ok(serde_yaml::to_string(&envelope)?)
        }
        OutputFormat::Table => Ok(table::render(data)),
        OutputFormat::Csv => csv_fmt::render(data, b','),
        OutputFormat::Tsv => csv_fmt::render(data, b'\t'),
        OutputFormat::Plain => Ok(render_plain(data)),
    }
}

fn envelope(data: Value, meta: ResponseMeta) -> Value {
    json!({
        "ok": true,
        "data": data,
        "meta": meta,
    })
}

fn render_jsonl(data: &Value, meta: ResponseMeta, _compact: bool) -> Result<String> {
    let mut lines = Vec::new();

    match data {
        Value::Array(items) => {
            for item in items {
                let envelope = envelope(item.clone(), meta.clone());
                lines.push(serde_json::to_string(&envelope)?);
            }
        }
        item => {
            let envelope = envelope(item.clone(), meta);
            lines.push(serde_json::to_string(&envelope)?);
        }
    }

    Ok(lines.join("\n"))
}

pub fn project_fields(value: &Value, fields: &[String]) -> Value {
    match value {
        Value::Array(items) => Value::Array(
            items
                .iter()
                .map(|item| project_object(item, fields))
                .collect(),
        ),
        other => project_object(other, fields),
    }
}

fn project_object(value: &Value, fields: &[String]) -> Value {
    let mut out = serde_json::Map::new();
    for field in fields {
        if let Some(selected) = get_path(value, field) {
            insert_path(&mut out, field, selected.clone());
        }
    }
    Value::Object(out)
}

fn get_path<'a>(value: &'a Value, path: &str) -> Option<&'a Value> {
    let mut current = value;
    for part in path.split('.') {
        current = current.get(part)?;
    }
    Some(current)
}

fn insert_path(out: &mut serde_json::Map<String, Value>, path: &str, value: Value) {
    let parts: Vec<&str> = path.split('.').collect();
    insert_path_parts(out, &parts, value);
}

fn insert_path_parts(out: &mut serde_json::Map<String, Value>, parts: &[&str], value: Value) {
    if parts.len() == 1 {
        out.insert(parts[0].to_string(), value);
        return;
    }

    let entry = out
        .entry(parts[0].to_string())
        .or_insert_with(|| Value::Object(serde_json::Map::new()));

    if let Value::Object(map) = entry {
        insert_path_parts(map, &parts[1..], value);
    }
}

fn render_plain(value: &Value) -> String {
    match value {
        Value::Null => String::new(),
        Value::String(text) => text.clone(),
        Value::Array(items) => items
            .iter()
            .map(render_plain)
            .collect::<Vec<_>>()
            .join("\n"),
        Value::Object(map) => {
            if let Some(Value::String(text)) = map.get("text") {
                return text.clone();
            }
            serde_json::to_string(value).unwrap_or_default()
        }
        other => other.to_string(),
    }
}

pub fn parse_fields(raw: &Option<String>) -> Result<Option<Vec<String>>> {
    Ok(raw.as_ref().map(|fields| {
        fields
            .split(',')
            .map(str::trim)
            .filter(|field| !field.is_empty())
            .map(ToOwned::to_owned)
            .collect::<Vec<_>>()
    }))
}

pub fn require_body(body: Option<String>, body_file: Option<std::path::PathBuf>) -> Result<String> {
    match (body, body_file) {
        (Some(text), None) if text == "-" => {
            let mut input = String::new();
            std::io::Read::read_to_string(&mut std::io::stdin(), &mut input)?;
            Ok(input)
        }
        (Some(text), None) => Ok(text),
        (None, Some(path)) => Ok(std::fs::read_to_string(path)?),
        (Some(_), Some(_)) => Err(JiraCliError::validation(
            "use either --body or --body-file, not both",
        )),
        (None, None) => Err(JiraCliError::validation(
            "provide --body, --body-file, or --body - to read stdin explicitly",
        )),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn projects_dotted_fields() {
        let value = json!({
            "key": "ENG-1",
            "status": {"name": "Done", "category": "done"},
            "summary": "Ship it"
        });
        let projected = project_fields(&value, &["key".to_string(), "status.name".to_string()]);
        assert_eq!(projected["key"], "ENG-1");
        assert_eq!(projected["status"]["name"], "Done");
        assert!(projected.get("summary").is_none());
    }
}

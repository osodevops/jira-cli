use crate::error::{JiraCliError, Result};
use is_terminal::IsTerminal;
use serde_json::{json, Value};
use std::collections::BTreeMap;
use std::io::{Read, Write};
use std::path::{Path, PathBuf};

pub fn confirm_or_abort(action: &str, yes: bool, no_input: bool) -> Result<()> {
    if yes {
        return Ok(());
    }

    if no_input || !std::io::stdin().is_terminal() {
        return Err(JiraCliError::validation(format!(
            "{action} requires --yes in non-interactive mode"
        )));
    }

    eprint!("{action}. Continue? [y/N] ");
    let _ = std::io::stderr().flush();
    let mut input = String::new();
    std::io::stdin().read_line(&mut input)?;
    if is_confirmation_yes(&input) {
        Ok(())
    } else {
        Err(JiraCliError::validation("operation cancelled"))
    }
}

fn is_confirmation_yes(input: &str) -> bool {
    matches!(input.trim(), "y" | "Y" | "yes" | "YES")
}

pub fn read_explicit_stdin(disabled: bool) -> Result<String> {
    if disabled {
        return Err(JiraCliError::validation("--no-input forbids reading stdin"));
    }
    let mut input = String::new();
    std::io::stdin().read_to_string(&mut input)?;
    Ok(input)
}

pub fn body_from_args(
    value: Option<String>,
    file: Option<PathBuf>,
    no_input: bool,
    name: &str,
) -> Result<Option<String>> {
    match (value, file) {
        (Some(text), None) if text == "-" => Ok(Some(read_explicit_stdin(no_input)?)),
        (Some(text), None) => Ok(Some(text)),
        (None, Some(path)) => Ok(Some(std::fs::read_to_string(path)?)),
        (Some(_), Some(_)) => Err(JiraCliError::validation(format!(
            "use either --{name} or --{name}-file, not both"
        ))),
        (None, None) => Ok(None),
    }
}

pub fn parse_jsonish_set(values: &[String]) -> Result<BTreeMap<String, Value>> {
    let mut out = BTreeMap::new();
    for raw in values {
        let (key, value) = raw
            .split_once('=')
            .ok_or_else(|| JiraCliError::validation("--set values must use field=value syntax"))?;
        let parsed = serde_json::from_str(value).unwrap_or_else(|_| json!(value));
        out.insert(key.to_string(), parsed);
    }
    Ok(out)
}

pub fn parse_visibility(raw: Option<String>) -> Result<Option<Value>> {
    let Some(raw) = raw else {
        return Ok(None);
    };
    let (kind, value) = raw.split_once(':').ok_or_else(|| {
        JiraCliError::validation("visibility must use role:<name> or group:<name>")
    })?;
    if kind != "role" && kind != "group" {
        return Err(JiraCliError::validation(
            "visibility type must be `role` or `group`",
        ));
    }
    if value.trim().is_empty() {
        return Err(JiraCliError::validation("visibility value cannot be empty"));
    }
    Ok(Some(json!({"type": kind, "value": value})))
}

pub fn parse_duration_seconds(raw: &str) -> Result<u64> {
    if let Ok(seconds) = raw.parse::<u64>() {
        return Ok(seconds);
    }

    let mut total = 0_u64;
    let mut digits = String::new();
    let mut saw_unit = false;
    for ch in raw.chars() {
        if ch.is_ascii_digit() {
            digits.push(ch);
            continue;
        }
        if ch.is_whitespace() {
            continue;
        }
        let value = digits
            .parse::<u64>()
            .map_err(|_| JiraCliError::validation("invalid time duration"))?;
        digits.clear();
        match ch {
            'w' => total += value * 5 * 8 * 3600,
            'd' => total += value * 8 * 3600,
            'h' => total += value * 3600,
            'm' => total += value * 60,
            's' => total += value,
            _ => return Err(JiraCliError::validation("invalid time duration unit")),
        }
        saw_unit = true;
    }

    if !digits.is_empty() && saw_unit {
        return Err(JiraCliError::validation("duration is missing a unit"));
    }

    if total == 0 {
        return Err(JiraCliError::validation(
            "time duration must be greater than zero",
        ));
    }

    Ok(total)
}

pub fn safe_filename(name: &str) -> Result<String> {
    let path = Path::new(name);
    if path.components().count() != 1 {
        return Err(JiraCliError::validation(
            "attachment filename must not contain path separators",
        ));
    }
    let Some(file_name) = path.file_name().and_then(|name| name.to_str()) else {
        return Err(JiraCliError::validation("invalid attachment filename"));
    };
    if file_name == "." || file_name == ".." || file_name.trim().is_empty() {
        return Err(JiraCliError::validation("invalid attachment filename"));
    }
    Ok(file_name.to_string())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parses_duration_units() {
        assert_eq!(parse_duration_seconds("1h 30m").unwrap(), 5400);
        assert_eq!(parse_duration_seconds("45m").unwrap(), 2700);
    }

    #[test]
    fn rejects_unsafe_filename() {
        assert!(safe_filename("../secret").is_err());
        assert_eq!(safe_filename("log.txt").unwrap(), "log.txt");
    }

    #[test]
    fn parses_confirmation_answers() {
        assert!(is_confirmation_yes("y\n"));
        assert!(is_confirmation_yes("YES"));
        assert!(!is_confirmation_yes(""));
        assert!(!is_confirmation_yes("no"));
    }
}

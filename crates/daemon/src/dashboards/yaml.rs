//! Writing a dashboard the app's editor built out as YAML, the form the daemon keeps and agents read: block style,
//! keys in the reference's order, fields left at their defaults left out, and a string quoted only where YAML would
//! read it as something else. Pure; its tests read every written dashboard back with `check::parse`.

use hestia_proto::Dashboard;
use serde_json::{Map, Value};

use crate::error::DaemonError;

/// A dashboard's keys, in the order the reference gives them.
const PAGE_ORDER: [&str; 3] = ["name", "columns", "widgets"];
/// A widget's and a selector's keys, in the order the reference gives them; any other key follows, in name order.
const ORDER: [&str; 18] = [
    "type", "title", "icon", "span", "select", "id", "provider", "kind", "health", "metric", "reduce", "warn", "critical", "hours", "columns", "limit",
    "severity", "text",
];
/// The indent for each level.
const STEP: usize = 2;
/// Words YAML reads as something other than a string.
const RESERVED: [&str; 10] = ["true", "false", "null", "yes", "no", "on", "off", "y", "n", "~"];
/// Characters a plain string may not start with.
const LEADING: &str = "-?:,[]{}#&*!|>'\"%@`";
/// Characters a plain string may not hold, since a flow list or a comment would take them.
const INSIDE: &str = ",[]{}#";

/// The YAML for `dashboard`.
///
/// # Errors
/// [`DaemonError::Invalid`] when the dashboard cannot be written, which a dashboard read from JSON never meets.
pub fn write(dashboard: &Dashboard) -> Result<String, DaemonError> {
    let value = serde_json::to_value(dashboard).map_err(|error| DaemonError::Invalid(format!("the dashboard could not be written: {error}.")))?;
    let mut out = String::new();
    if let Value::Object(map) = &value {
        block(&mut out, map, 0, false);
    }
    Ok(out)
}

/// Writes `map`'s entries at `indent`; with `dash`, the first carries the `- ` of a list item.
fn block(out: &mut String, map: &Map<String, Value>, indent: usize, dash: bool) {
    for (nth, (key, value)) in ordered(map).into_iter().enumerate() {
        if dash && nth == 0 {
            out.push_str(&" ".repeat(indent - STEP));
            out.push_str("- ");
        } else {
            out.push_str(&" ".repeat(indent));
        }
        out.push_str(key);
        out.push(':');
        match value {
            Value::Object(inner) => {
                out.push('\n');
                block(out, inner, indent + STEP, false);
            }
            Value::Array(items) if items.iter().all(|item| !item.is_object() && !item.is_array()) => {
                let items: Vec<String> = items.iter().map(scalar).collect();
                out.push_str(" [");
                out.push_str(&items.join(", "));
                out.push_str("]\n");
            }
            Value::Array(items) => {
                out.push('\n');
                for item in items {
                    if let Value::Object(inner) = item {
                        block(out, inner, indent + 2 * STEP, true);
                    }
                }
            }
            scalar_value => {
                out.push(' ');
                out.push_str(&scalar(scalar_value));
                out.push('\n');
            }
        }
    }
}

/// The entries worth writing, in [`PAGE_ORDER`] for the dashboard (the map with widgets) and [`ORDER`] for the rest:
/// nulls, empty maps and empty lists are the defaults, so they are left out.
fn ordered(map: &Map<String, Value>) -> Vec<(&String, &Value)> {
    let mut entries: Vec<(&String, &Value)> = map
        .iter()
        .filter(|(_, value)| match value {
            Value::Null => false,
            Value::Object(inner) => !inner.is_empty(),
            Value::Array(items) => !items.is_empty(),
            _ => true,
        })
        .collect();
    let order: &[&str] = if map.contains_key("widgets") { &PAGE_ORDER } else { &ORDER };
    entries.sort_by_key(|(key, _)| order.iter().position(|known| known == key).unwrap_or(order.len()));
    entries
}

/// A number, a yes or no, or a string, plain where that reads back the same, else double quoted.
fn scalar(value: &Value) -> String {
    match value {
        Value::String(text) if plain(text) => text.clone(),
        Value::String(text) => serde_json::to_string(text).unwrap_or_default(),
        other => other.to_string(),
    }
}

/// True when `text` reads back as the same string without quotes.
fn plain(text: &str) -> bool {
    let Some(first) = text.chars().next() else { return false };
    text.trim() == text
        && !LEADING.contains(first)
        && !text.chars().any(|character| INSIDE.contains(character) || character.is_control())
        && !text.contains(": ")
        && !text.ends_with(':')
        && !RESERVED.contains(&text.to_ascii_lowercase().as_str())
        && text.parse::<f64>().is_err()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::dashboards::parse;

    const EXAMPLE: &str = "
name: 'Lab: overview'
widgets:
  - type: stat
    title: Machines down
    span: 3
    select: { kind: host, health: down }
  - type: chart
    span: 6
    select: { provider: SACHA-DESKTOP, name: '*-listener' }
    metric: cpu
    hours: 24
  - type: table
    columns: [provider, name, '42', 'true']
  - type: text
    text: \"Two lines,\\nwith # and [brackets]\"
";

    #[test]
    fn a_written_dashboard_reads_back_the_same() -> Result<(), DaemonError> {
        let dashboard = parse(EXAMPLE)?;
        let written = write(&dashboard)?;
        assert_eq!(parse(&written)?, dashboard, "{written}");
        Ok(())
    }

    #[test]
    fn it_is_written_in_block_style_with_defaults_left_out() -> Result<(), DaemonError> {
        let written = write(&parse("name: Plain\nwidgets:\n  - type: alerts\n  - columns: [name]\n    type: table\n")?)?;
        assert_eq!(written, "name: Plain\ncolumns: 12\nwidgets:\n  - type: alerts\n  - type: table\n    columns: [name]\n");
        Ok(())
    }

    #[test]
    fn strings_yaml_would_misread_are_quoted() {
        for (text, quoted) in [("cpu", false), ("*-listener", true), ("Lab: one", true), ("yes", true), ("12", true), ("", true), (" a", true)] {
            assert_eq!(!plain(text), quoted, "{text:?}");
        }
    }
}

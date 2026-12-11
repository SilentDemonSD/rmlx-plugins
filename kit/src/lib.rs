//! Helpers the ported plugins share: WZML-X's Python formatting, replies and buttons, and Telegraph pages.

pub mod telegraph;
pub mod upload;

use rmlx_plugin_api::types::{Button, Reply};
use serde_json::Value;

/// Python's `template.format(**fields)`: `{name}` filled in, `{{` and `}}` kept as braces. None for a name it
/// doesn't know or a broken brace, where WZML-X falls back to its default template.
#[must_use]
pub fn fill(template: &str, fields: &[(&str, String)]) -> Option<String> {
    let mut out = String::with_capacity(template.len() * 2);
    let mut rest = template;
    while let Some(at) = rest.find(['{', '}']) {
        out.push_str(&rest[..at]);
        let tail = &rest[at..];
        if tail.starts_with("{{") || tail.starts_with("}}") {
            out.push_str(&tail[..1]);
            rest = &tail[2..];
        } else if tail.starts_with('}') {
            return None;
        } else {
            let end = tail.find('}')?;
            let (_, value) = fields.iter().find(|(name, _)| *name == &tail[1..end])?;
            out.push_str(value);
            rest = &tail[end + 1..];
        }
    }
    out.push_str(rest);
    Some(out)
}

/// Python's `str()` of a JSON value: `None` for null, `True` and `False`, numbers as they are.
#[must_use]
pub fn py(value: &Value) -> String {
    match value {
        Value::Null => "None".into(),
        Value::Bool(true) => "True".into(),
        Value::Bool(false) => "False".into(),
        Value::String(text) => text.clone(),
        other => other.to_string(),
    }
}

/// Python's truthiness of a JSON value, for `x or default`.
#[must_use]
pub fn truthy(value: &Value) -> bool {
    match value {
        Value::Null => false,
        Value::Bool(b) => *b,
        Value::Number(n) => n.as_f64().is_some_and(|n| n != 0.0),
        Value::String(text) => !text.is_empty(),
        Value::Array(items) => !items.is_empty(),
        Value::Object(map) => !map.is_empty(),
    }
}

/// `str(value or default)`.
#[must_use]
pub fn or(value: &Value, default: &str) -> String {
    if truthy(value) { py(value) } else { default.into() }
}

/// Python's `str.capitalize()`: the first letter upper case, the rest lower case.
#[must_use]
pub fn capitalize(text: &str) -> String {
    let mut chars = text.chars();
    chars
        .next()
        .map(|first| first.to_uppercase().chain(chars.flat_map(char::to_lowercase)).collect())
        .unwrap_or_default()
}

/// At most `limit` characters, then `ellipsis` when it was cut.
#[must_use]
pub fn clip(text: &str, limit: usize, ellipsis: &str) -> String {
    match text.char_indices().nth(limit) {
        Some((at, _)) => format!("{}{ellipsis}", &text[..at]),
        None => text.into(),
    }
}

/// WZML-X's `get_readable_time`: `1d2h3m4s`, leaving out the zero parts.
#[must_use]
pub fn readable_time(mut seconds: u64) -> String {
    let mut out = String::new();
    for (name, size) in [("d", 86_400), ("h", 3_600), ("m", 60), ("s", 1)] {
        if seconds >= size {
            out.push_str(&format!("{}{name}", seconds / size));
            seconds %= size;
        }
    }
    out
}

/// WZML-X's `get_readable_file_size` (`status_utils.py:133-144`): `1.50MB`.
#[must_use]
pub fn readable_size(bytes: f64) -> String {
    const UNITS: [&str; 6] = ["B", "KB", "MB", "GB", "TB", "PB"];
    if bytes == 0.0 {
        return "0B".into();
    }
    if bytes < 0.0 {
        return "Unknown".into();
    }
    let (mut size, mut unit) = (bytes, 0);
    while size >= 1024.0 && unit < UNITS.len() - 1 {
        size /= 1024.0;
        unit += 1;
    }
    format!("{size:.2}{}", UNITS[unit])
}

/// `application/x-www-form-urlencoded`, for a form body or a query string.
#[must_use]
pub fn form(pairs: &[(&str, &str)]) -> String {
    let encode = |text: &str| -> String {
        text.bytes()
            .map(|b| match b {
                b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'*' | b'-' | b'.' | b'_' => char::from(b).to_string(),
                b' ' => "+".into(),
                _ => format!("%{b:02X}"),
            })
            .collect()
    };
    pairs.iter().map(|(k, v)| format!("{}={}", encode(k), encode(v))).collect::<Vec<_>>().join("&")
}

/// A country's flag from its two-letter code.
#[must_use]
pub fn flag(alpha2: &str) -> String {
    let letters = alpha2.bytes().filter(u8::is_ascii_alphabetic);
    letters.filter_map(|b| char::from_u32(0x1F1E6 + u32::from(b.to_ascii_uppercase() - b'A'))).collect()
}

/// Python's `urllib.parse.quote`: everything but letters, digits, `_.-~/` percent-encoded.
#[must_use]
pub fn quote(text: &str) -> String {
    text.bytes()
        .map(|b| match b {
            b'a'..=b'z' | b'A'..=b'Z' | b'0'..=b'9' | b'_' | b'.' | b'-' | b'~' | b'/' => char::from(b).to_string(),
            _ => format!("%{b:02X}"),
        })
        .collect()
}

#[must_use]
pub fn button(text: &str, data: String) -> Button {
    Button::data(text, &data)
}

/// WZML-X's `ButtonMaker.build_menu(n)`: `n` buttons a row.
#[must_use]
pub fn rows(buttons: Vec<Button>, n: usize) -> Vec<Vec<Button>> {
    buttons.chunks(n).map(<[Button]>::to_vec).collect()
}

#[must_use]
pub fn reply(text: impl Into<String>, buttons: Vec<Vec<Button>>, photo: Option<String>) -> Reply {
    Reply { text: text.into(), buttons, file: None, photo }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn python_formatting_matches() {
        let fields = [("title", "Dune".to_string())];
        assert_eq!(fill("<b>{title}</b> {{x}}", &fields).as_deref(), Some("<b>Dune</b> {x}"));
        assert_eq!(fill("{nope}", &fields), None);
        assert_eq!(fill("{title", &fields), None);
        assert_eq!(capitalize("SIDE_STORY"), "Side_story");
        assert_eq!(clip("葬送のフリーレン", 2, "...."), "葬送....");
        assert_eq!(readable_time(24 * 60), "24m");
        assert_eq!(readable_time(3_725), "1h2m5s");
        assert_eq!(flag("JP"), "🇯🇵");
        assert_eq!(quote("Slice of Life"), "Slice%20of%20Life");
    }
}

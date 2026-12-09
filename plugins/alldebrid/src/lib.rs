//! AllDebrid for `-ad` (`alldebrid_resolver.py`): a link unlocked, or a magnet or `.torrent` torrented by AllDebrid
//! and its files unlocked. The bot asks this plugin only for `-ad` tasks, which name it.

mod magnet;

use std::time::Duration;

use plugin_kit::{form, py, truthy};
use rmlx_plugin_api::config::{self, Value as Setting};
use rmlx_plugin_api::http::Request;
use rmlx_plugin_api::resolver::{Guest, export_resolver};
use rmlx_plugin_api::task;
use rmlx_plugin_api::types::{DirectFile, Error, ErrorKind, Resolution, Resolved, Source};
use serde_json::Value;

const API: &str = "https://api.alldebrid.com/v4";
const AGENT: &str = "wzmlx";
const USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/124.0.0.0 Safari/537.36";

/// `alldebrid_resolver.py:43-57`.
const FRIENDLY: &[(&str, &str)] = &[
    ("AUTH_BAD_APIKEY", "ALLDEBRID_API_KEY is invalid"),
    ("AUTH_BLOCKED", "AllDebrid account is blocked"),
    ("AUTH_USER_BANNED", "AllDebrid account is banned"),
    ("LINK_HOST_NOT_SUPPORTED", "host is not supported by AllDebrid"),
    ("LINK_HOST_LIMIT_REACHED", "AllDebrid daily limit reached for this host"),
    ("LINK_HOST_UNAVAILABLE", "host is temporarily unavailable on AllDebrid"),
    ("LINK_DOWN", "the file is no longer available"),
    ("LINK_PASS_PROTECTED", "password-protected links are not supported"),
    ("LINK_TEMPORARY_UNAVAILABLE", "the link is temporarily unavailable"),
    ("LINK_NOT_SUPPORTED", "this link is not supported by AllDebrid"),
    ("MAGNET_INVALID_URI", "the magnet URI is malformed"),
    ("MAGNET_INVALID_FILE", "the .torrent file is invalid"),
    ("MAGNET_TOO_MANY_ACTIVE", "too many active magnets on AllDebrid"),
];

fn fail(message: impl Into<String>) -> Error {
    let mut error = Error::failed("plugin_failed", message.into());
    if task::cancelled() {
        error.kind = ErrorKind::Cancelled;
    }
    error
}

/// `75-78`.
fn key() -> Result<String, Error> {
    match config::get("api_key") {
        Some(Setting::Text(key)) if !key.trim().is_empty() => Ok(key.trim().into()),
        _ => Err(fail("ERROR: ALLDEBRID_API_KEY is not configured")),
    }
}

/// `65-72`.
fn api_error(error: &Value, link: &str) -> String {
    let code = error.get("code").filter(|c| truthy(c)).map_or_else(|| "UNKNOWN".into(), |c| py(c).trim().to_owned());
    let message = error.get("message").filter(|m| truthy(m)).map_or_else(|| "Unknown AllDebrid error".into(), py);
    let friendly = FRIENDLY.iter().find(|(c, _)| *c == code).map_or(message, |(_, f)| (*f).into());
    if link.is_empty() {
        format!("AllDebrid: {friendly} ({code})")
    } else {
        format!("AllDebrid: {friendly} ({code}) for {link}")
    }
}

/// `81-114`, `data` of a successful answer. `query` follows `agent` and `apikey`; `link` names the link in an API
/// error. An HTTP error shows its status only: WZML-X's shows the URL, which holds the key.
fn call(path: &str, query: &[(&str, &str)], body: Option<(&str, Vec<u8>)>, link: &str) -> Result<Value, Error> {
    let key = key()?;
    let mut fields = vec![("agent", AGENT), ("apikey", key.as_str())];
    fields.extend_from_slice(query);
    let url = format!("{}?{}", path, form(&fields));
    let mut request = match body {
        Some((kind, body)) => Request::post(&url).header("Content-Type", kind).body(body),
        None => Request::get(&url),
    };
    request = request.header("User-Agent", USER_AGENT).timeout(Duration::from_secs(30));
    let response = request.send().map_err(|e| fail(format!("ERROR: AllDebrid network error: {}", e.detail)))?;
    if response.status >= 400 {
        return Err(fail(format!("ERROR: AllDebrid network error: HTTP {}", response.status)));
    }
    let payload: Value = serde_json::from_slice(&response.body)
        .map_err(|e| fail(format!("ERROR: AllDebrid returned malformed JSON: {e}")))?;
    if !payload.is_object() {
        return Err(fail("ERROR: AllDebrid returned an unexpected payload shape"));
    }
    if payload["status"] != "success" {
        let error = payload.get("error").filter(|e| truthy(e)).cloned().unwrap_or_default();
        return Err(fail(format!("ERROR: {}", api_error(&error, link))));
    }
    let data = payload.get("data").filter(|d| d.is_object()).cloned();
    data.ok_or_else(|| fail("ERROR: AllDebrid response missing 'data' object"))
}

/// A form `POST` (`117-121`).
fn post(path: &str, fields: &[(&str, &str)]) -> Result<Value, Error> {
    let body = form(fields).into_bytes();
    call(path, &[], Some(("application/x-www-form-urlencoded", body)), "")
}

/// `int(value or 0)`.
fn number(value: Option<&Value>) -> u64 {
    value
        .and_then(|v| v.as_u64().or_else(|| v.as_f64().map(|f| f as u64)).or_else(|| v.as_str()?.parse().ok()))
        .unwrap_or(0)
}

fn text(value: Option<&Value>) -> Option<&str> {
    value.and_then(Value::as_str).filter(|s| !s.is_empty())
}

/// `124-126`.
fn basename(link: &str) -> &str {
    let path = link.split(['?', '#']).next().unwrap_or(link);
    let path = path.split_once("://").map_or(path, |(_, rest)| rest.split_once('/').map_or("", |(_, path)| path));
    Some(path.trim_end_matches('/').rsplit('/').next().unwrap_or("")).filter(|n| !n.is_empty()).unwrap_or("file")
}

/// `129-167`. Streams land in a folder named after the link's file, where WZML-X also gives each one a folder of its
/// own name.
fn unlock(link: &str) -> Result<Vec<DirectFile>, Error> {
    let data = call(&format!("{API}/link/unlock"), &[("link", link)], None, link)?;
    let filename = text(data.get("filename")).unwrap_or_else(|| basename(link));
    if let Some(direct) = text(data.get("link")) {
        return Ok(vec![DirectFile { url: direct.into(), headers: Vec::new(), name: None, size: None, path: None }]);
    }
    let streams = data.get("streams").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default();
    let files: Vec<_> = streams
        .iter()
        .filter_map(|entry| {
            let url = text(entry.get("link")).or_else(|| text(entry.get("url")))?;
            Some(DirectFile {
                url: url.into(),
                headers: Vec::new(),
                name: Some(text(entry.get("filename")).unwrap_or(filename).into()),
                size: Some(number(entry.get("filesize"))),
                path: Some(filename.into()),
            })
        })
        .collect();
    if files.is_empty() {
        return Err(fail(format!("ERROR: AllDebrid did not return a usable download link for {link}")));
    }
    Ok(files)
}

struct AllDebrid;

impl Guest for AllDebrid {
    fn accepts(source: Source) -> Option<u8> {
        matches!(source, Source::Url(_) | Source::Magnet(_) | Source::Torrent(_)).then_some(10)
    }

    fn resolve(source: Source) -> Result<Resolution, Error> {
        let (files, release) = match source {
            Source::Url(link) => (unlock(&link)?, None),
            Source::Magnet(link) => magnet::magnet(&link)?,
            Source::Torrent(bytes) => magnet::torrent(bytes)?,
            Source::Nzb(_) => return Err(fail("ERROR: AllDebrid takes no .nzb")),
        };
        Ok(Resolution { resolved: Resolved::Direct(files), release })
    }

    /// The download failed: the magnet leaves the AllDebrid history (`task_listener.py:678-684`).
    fn release(handle: String) {
        magnet::delete(&handle);
    }
}

export_resolver!(AllDebrid);

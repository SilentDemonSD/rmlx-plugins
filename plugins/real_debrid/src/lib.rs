//! Resolves links and cached torrents through Real-Debrid once `api_key` is set. `accepts`: claims a link after
//! `debrid_link` and ahead of `direct_links`; `call`: one API request with the token in a header; `unrestrict`: turns
//! a host's link into a direct file; `release`: deletes a finished task's torrent from the account.

mod torrent;

use std::time::Duration;

use plugin_kit::{form, py};
use rmlx_plugin_api::config::{self, Value as Setting};
use rmlx_plugin_api::http::{Method, Request};
use rmlx_plugin_api::resolver::{Guest, export_resolver};
use rmlx_plugin_api::task;
use rmlx_plugin_api::types::{DirectFile, Error, ErrorKind, Resolution, Resolved, Source};
use serde_json::Value;

const API: &str = "https://api.real-debrid.com/rest/1.0";
const PRIORITY: u8 = 15;

fn key() -> Option<String> {
    match config::get("api_key") {
        Some(Setting::Text(key)) if !key.trim().is_empty() => Some(key.trim().into()),
        _ => None,
    }
}

fn fail(message: impl Into<String>) -> Error {
    let mut error = Error::failed("plugin_failed", message.into());
    if task::cancelled() {
        error.kind = ErrorKind::Cancelled;
    }
    error
}

fn call(method: Method, path: &str, body: Option<(&str, Vec<u8>)>) -> Result<Value, Error> {
    let key = key().ok_or_else(|| fail("ERROR: REAL_DEBRID_API is not set"))?;
    let mut request = Request::new(method, &format!("{API}/{path}"))
        .header("Authorization", &format!("Bearer {key}"))
        .timeout(Duration::from_secs(60));
    if let Some((kind, body)) = body {
        request = request.header("Content-Type", kind).body(body);
    }
    let response = request.send().map_err(|e| fail(format!("ERROR: Real-Debrid network error: {}", e.detail)))?;
    let answer: Value = serde_json::from_slice(&response.body).unwrap_or_default();
    if response.status < 400 {
        return Ok(answer);
    }
    Err(fail(match (answer["error_code"].as_i64(), &answer["error"]) {
        (Some(8), _) => "ERROR: Real-Debrid: REAL_DEBRID_API is invalid or expired".into(),
        (_, Value::String(error)) => format!("ERROR: Real-Debrid: {}", error.replace('_', " ")),
        _ => format!("ERROR: Real-Debrid: HTTP {}", response.status),
    }))
}

fn post(path: &str, fields: &[(&str, &str)]) -> Result<Value, Error> {
    call(Method::Post, path, Some(("application/x-www-form-urlencoded", form(fields).into_bytes())))
}

fn unrestrict(link: &str, path: Option<String>) -> Result<DirectFile, Error> {
    let answer = post("unrestrict/link", &[("link", link)])?;
    let url = answer["download"].as_str().filter(|url| !url.is_empty());
    let url = url.ok_or_else(|| fail("ERROR: Real-Debrid gave no download link"))?;
    Ok(DirectFile {
        url: url.into(),
        headers: Vec::new(),
        name: answer.get("filename").filter(|name| name.is_string()).map(py),
        size: answer["filesize"].as_u64().filter(|size| *size > 0),
        path,
    })
}

struct RealDebrid;

impl Guest for RealDebrid {
    fn accepts(source: Source) -> Option<u8> {
        (!matches!(source, Source::Nzb(_)) && key().is_some()).then_some(PRIORITY)
    }

    fn resolve(source: Source) -> Result<Resolution, Error> {
        match source {
            Source::Url(url) => {
                Ok(Resolution { resolved: Resolved::Direct(vec![unrestrict(&url, None)?]), release: None })
            }
            Source::Magnet(magnet) => torrent::magnet(magnet),
            Source::Torrent(bytes) => torrent::torrent(bytes),
            Source::Nzb(_) => Err(fail("ERROR: Real-Debrid takes no .nzb")),
        }
    }

    fn release(id: String) {
        torrent::delete(&id);
    }
}

export_resolver!(RealDebrid);

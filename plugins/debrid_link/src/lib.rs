//! Debrid-Link (`direct_link_generator.py:2565-2595`): a link to a host it supports, unlocked through its API. The
//! hosts are the manifest's `domains`; with `api_key` set it takes them before the site scrapers (`159-162`).

use plugin_kit::{form, py, truthy};
use rmlx_plugin_api::config::{self, Value as Setting};
use rmlx_plugin_api::http::Request;
use rmlx_plugin_api::resolver::{Guest, export_resolver};
use rmlx_plugin_api::task;
use rmlx_plugin_api::types::{DirectFile, Error, ErrorKind, Resolution, Resolved, Source};
use serde_json::Value;

/// Above `direct_links`' 10 and below the shortener bypass, in WZML-X's order.
const PRIORITY: u8 = 20;

fn key() -> Option<String> {
    match config::get("api_key") {
        Some(Setting::Text(key)) if !key.is_empty() => Some(key),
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

fn file(url: &Value, name: Option<&Value>, size: Option<&Value>, path: Option<&str>) -> Result<DirectFile, Error> {
    Ok(DirectFile {
        url: url.as_str().ok_or_else(|| fail("ERROR: 'downloadUrl'"))?.into(),
        headers: Vec::new(),
        name: name.map(py),
        size: size.and_then(Value::as_u64),
        path: path.map(Into::into),
    })
}

fn unlock(url: &str, key: &str) -> Result<Vec<DirectFile>, Error> {
    let api = format!("https://debrid-link.com/api/v2/downloader/add?access_token={key}");
    let request = Request::post(&api).header("Content-Type", "application/x-www-form-urlencoded");
    let response = request.body(form(&[("url", url)])).send().map_err(|e| fail(format!("ERROR: {}", e.detail)))?;
    let answer: Value = serde_json::from_slice(&response.body).map_err(|_| fail("ERROR: JSONDecodeError"))?;
    if !truthy(&answer["success"]) {
        return Err(fail(format!("ERROR: {} & ERROR ID: {}", py(&answer["error"]), py(&answer["error_id"]))));
    }
    match &answer["value"] {
        Value::Array(list) => {
            let title = url.trim_end_matches('/').rsplit('/').next().unwrap_or_default();
            let live = list.iter().filter(|dl| !dl.get("expired").is_some_and(truthy));
            live.map(|dl| file(&dl["downloadUrl"], dl.get("name"), dl.get("size"), Some(title))).collect()
        }
        one => Ok(vec![file(&one["downloadUrl"], None, None, None)?]),
    }
}

struct DebridLink;

impl Guest for DebridLink {
    fn accepts(source: Source) -> Option<u8> {
        (matches!(source, Source::Url(_)) && key().is_some()).then_some(PRIORITY)
    }

    fn resolve(source: Source) -> Result<Resolution, Error> {
        let Source::Url(url) = source else { return Err(fail("ERROR: Invalid URL")) };
        let key = key().ok_or_else(|| fail("ERROR: DEBRID_LINK_API is not set"))?;
        Ok(Resolution { resolved: Resolved::Direct(unlock(&url, &key)?), release: None })
    }

    fn release(_: String) {}
}

export_resolver!(DebridLink);

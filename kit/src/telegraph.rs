//! Telegraph pages through `api.telegra.ph`, built as nodes, never from HTML. `text`, `tag`, `br`: make nodes;
//! `create_page`: publishes them and returns the page's path; `token`: the plugin's own account, kept in `kv`; `call`:
//! sends one API request.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rmlx_plugin_api::http::Request;
use rmlx_plugin_api::kv;
use rmlx_plugin_api::types::Error;
use serde_json::{Value, json};

use crate::form;

pub type Node = Value;

const API: &str = "https://api.telegra.ph";
const TOKEN: &str = "telegraph_token";
const AUTHOR_NAME: &str = "WZML-X";
const AUTHOR_URL: &str = "https://t.me/WZML_X";

#[must_use]
pub fn text(text: impl Into<String>) -> Node {
    Value::String(text.into())
}

#[must_use]
pub fn tag(name: &str, children: Vec<Node>) -> Node {
    json!({ "tag": name, "children": children })
}

#[must_use]
pub fn br() -> Node {
    json!({ "tag": "br" })
}

pub fn create_page(title: &str, content: &[Node]) -> Result<String, Error> {
    let token = token()?;
    let content = Value::from(content.to_vec()).to_string();
    let params = [
        ("access_token", token.as_str()),
        ("title", title),
        ("author_name", AUTHOR_NAME),
        ("author_url", AUTHOR_URL),
        ("content", &content),
    ];
    let result = call("createPage", &params)?;
    result["path"].as_str().map(str::to_owned).ok_or_else(|| Error::failed("plugin_failed", "telegraph: no page path"))
}

fn token() -> Result<String, Error> {
    if let Some(token) = kv::get(TOKEN)? {
        return Ok(token);
    }
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let short_name = format!("{:010x}", nanos & 0xff_ffff_ffff);
    let params = [("short_name", short_name.as_str()), ("author_name", AUTHOR_NAME), ("author_url", AUTHOR_URL)];
    let result = call("createAccount", &params)?;
    let token =
        result["access_token"].as_str().ok_or_else(|| Error::failed("plugin_failed", "telegraph: no access token"))?;
    kv::set(TOKEN, token)?;
    Ok(token.to_owned())
}

fn call(method: &str, params: &[(&str, &str)]) -> Result<Value, Error> {
    let response = Request::post(&format!("{API}/{method}"))
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(form(params))
        .timeout(Duration::from_secs(20))
        .send()?;
    let mut answer: Value = serde_json::from_slice(&response.body)
        .map_err(|e| Error::failed("plugin_failed", format!("telegraph: {e}")))?;
    if answer["ok"] == true {
        return Ok(answer["result"].take());
    }
    Err(Error::failed("plugin_failed", format!("telegraph: {}", answer["error"])))
}

//! AniList's GraphQL API (`api.py`), with WZML-X's in-memory cache kept in `kv`: 300 s, at most `CACHE_MAX` entries.

use std::time::{SystemTime, UNIX_EPOCH};

use rmlx_plugin_api::http::{Method, Request};
use rmlx_plugin_api::kv;
use rmlx_plugin_api::log::{Level, log};
use serde_json::{Value, json};

const URL: &str = "https://graphql.anilist.co";
const ANIME: &str = include_str!("anime.graphql");
const CHARACTER: &str = include_str!("character.graphql");
const MANGA: &str = include_str!("manga.graphql");
const CACHE_TTL: u64 = 300;
/// 16 anime of ~15 KB stay well inside the plugin's 1 MiB of `kv`.
const CACHE_MAX: usize = 16;
const INDEX: &str = "cache";

/// An id when the query is all digits, as `query.isdigit()`, otherwise a search.
pub fn variables(query: &str) -> Value {
    match query.parse::<u64>() {
        Ok(id) if query.bytes().all(|b| b.is_ascii_digit()) => json!({ "id": id }),
        _ => json!({ "search": query }),
    }
}

/// `data.<field>`, or none on any failure, logged as WZML-X does.
fn graphql(query: &str, variables: &Value, field: &str) -> Option<Value> {
    let body = json!({ "query": query, "variables": variables }).to_string();
    let request = Request::post(URL).header("Content-Type", "application/json").header("Accept", "application/json");
    let response = match request.body(body).send() {
        Ok(response) if response.status == 200 => response,
        Ok(response) => {
            log(Level::Error, &format!("anilist: HTTP {}", response.status));
            return None;
        }
        Err(e) => {
            log(Level::Error, &format!("anilist: {}", e.detail));
            return None;
        }
    };
    let mut payload: Value = serde_json::from_slice(&response.body).ok()?;
    for problem in payload["errors"].as_array().into_iter().flatten() {
        log(Level::Error, &format!("anilist: {}", problem["message"].as_str().unwrap_or_default()));
    }
    payload.get_mut("data")?.get_mut(field).map(Value::take).filter(|v| !v.is_null())
}

fn now() -> u64 {
    SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs())
}

fn cached(key: &str) -> Option<Value> {
    let index: Vec<(String, u64)> = kv::get_json(INDEX).ok()??;
    let (_, at) = index.iter().find(|(k, _)| k == key)?;
    if now().saturating_sub(*at) > CACHE_TTL {
        return None;
    }
    kv::get_json(key).ok()?
}

/// Best effort: a full `kv` only means the next press asks AniList again.
fn store(key: &str, value: &Value) {
    let mut index: Vec<(String, u64)> = kv::get_json(INDEX).ok().flatten().unwrap_or_default();
    index.retain(|(k, _)| k != key);
    index.push((key.into(), now()));
    while index.len() > CACHE_MAX {
        let (old, _) = index.remove(0);
        let _ = kv::delete(&old);
    }
    if kv::set_json(key, value).is_ok() {
        let _ = kv::set_json(INDEX, &index);
    }
}

/// A search is asked every time; what it finds is kept by id for the presses on its buttons.
fn fetch(kind: &str, query: &str, variables: &Value, field: &str) -> Option<Value> {
    let key = variables.get("id").map(|id| format!("{kind}:{id}"));
    if let Some(hit) = key.as_deref().and_then(cached) {
        return Some(hit);
    }
    let value = graphql(query, variables, field)?;
    if let Some(id) = value.get("id") {
        store(&format!("{kind}:{id}"), &value);
    }
    Some(value)
}

pub fn anime(variables: &Value) -> Option<Value> {
    fetch("anime", ANIME, variables, "Media")
}

pub fn character(variables: &Value) -> Option<Value> {
    fetch("char", CHARACTER, variables, "Character")
}

pub fn manga(search: &str) -> Option<Value> {
    graphql(MANGA, &json!({ "search": search }), "Media")
}

/// img.anili.st's banner card for `id`, or `fallback` when it doesn't answer: Telegram fetches the photo itself and a
/// URL it can't fetch would lose the reply (`anilist.py:73-77`, `278-282`).
pub fn banner(id: &Value, fallback: Option<&str>) -> Option<String> {
    let url = format!("https://img.anili.st/media/{id}");
    match Request::new(Method::Head, &url).discard().send() {
        Ok(response) if response.status == 200 => Some(url),
        _ => fallback.map(String::from),
    }
}

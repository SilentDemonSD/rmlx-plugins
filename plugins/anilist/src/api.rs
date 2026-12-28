//! AniList's GraphQL API, with answers kept in `kv` for five minutes. `graphql`: sends a query and logs a failure;
//! `cached`, `store`: read and fill the cache; `anime`, `character`, `manga`: look one up by name or ID; `banner`: the
//! card image, or a fallback when it doesn't answer.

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
const CACHE_MAX: usize = 16;
const INDEX: &str = "cache";

pub fn variables(query: &str) -> Value {
    match query.parse::<u64>() {
        Ok(id) if query.bytes().all(|b| b.is_ascii_digit()) => json!({ "id": id }),
        _ => json!({ "search": query }),
    }
}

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

pub fn banner(id: &Value, fallback: Option<&str>) -> Option<String> {
    let url = format!("https://img.anili.st/media/{id}");
    match Request::new(Method::Head, &url).discard().send() {
        Ok(response) if response.status == 200 => Some(url),
        _ => fallback.map(String::from),
    }
}

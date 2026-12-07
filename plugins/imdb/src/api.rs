//! IMDb's GraphQL API, the one host imdbio reaches without a browser's TLS fingerprint.

use rmlx_plugin_api::http::Request;
use rmlx_plugin_api::log::{Level, log};
use serde_json::{Value, json};

const URL: &str = "https://api.graphql.imdb.com/";
const SEARCH: &str = include_str!("search.graphql");
const TITLE: &str = include_str!("title.graphql");

fn graphql(query: String) -> Option<Value> {
    let request = Request::post(URL)
        .header("Content-Type", "application/json")
        .header("x-imdb-user-country", "US")
        .header("Referer", "https://www.imdb.com/");
    let response = match request.body(json!({ "query": query }).to_string()).send() {
        Ok(response) if response.status == 200 => response,
        Ok(response) => {
            log(Level::Error, &format!("imdb: HTTP {}", response.status));
            return None;
        }
        Err(e) => {
            log(Level::Error, &format!("imdb: {}", e.detail));
            return None;
        }
    };
    let mut payload: Value = serde_json::from_slice(&response.body).ok()?;
    for problem in payload["errors"].as_array().into_iter().flatten() {
        log(Level::Error, &format!("imdb: {}", problem["message"].as_str().unwrap_or_default()));
    }
    payload.get_mut("data").map(Value::take)
}

/// `search_title(term).titles`: the term goes in as a quoted string, never spliced raw as imdbio does.
pub fn search(term: &str) -> Vec<Value> {
    let quoted = serde_json::to_string(term).unwrap_or_default();
    let Some(data) = graphql(SEARCH.replace("__TERM__", &quoted)) else { return Vec::new() };
    let edges = data["mainSearch"]["edges"].as_array().map_or(&[][..], Vec::as_slice);
    edges.iter().map(|edge| &edge["node"]["entity"]).filter(|title| title["id"].is_string()).cloned().collect()
}

/// `get_movie(digits)`.
pub fn title(digits: &str) -> Option<Value> {
    let digits = digits.trim_start_matches("tt");
    if digits.is_empty() || !digits.bytes().all(|b| b.is_ascii_digit()) {
        return None;
    }
    graphql(TITLE.replace("__ID__", &format!("tt{digits}")))
        .map(|mut data| data["title"].take())
        .filter(|t| !t.is_null())
}

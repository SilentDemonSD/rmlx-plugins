//! `/nzbsearch` (`/ns`): searches Hydra's newznab `api` and lists the results on a Telegraph page
//! (`plugins/nzb_search/nzb_search.py`).

use std::time::Duration;

use plugin_kit::telegraph::{self, Node, br, tag, text};
use plugin_kit::{form, readable_size};
use rmlx_plugin_api::command::{Guest, export_command};
use rmlx_plugin_api::config::{self, Value};
use rmlx_plugin_api::http::Request;
use rmlx_plugin_api::log::{self, Level};
use rmlx_plugin_api::markup::Text;
use rmlx_plugin_api::types::{ButtonPress, Error, ErrorKind, Invocation, Reply, Response};

const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/58.0.3029.110 Safari/537.3";

struct NzbSearch;

struct Item {
    title: String,
    link: String,
    size: u64,
}

fn setting(key: &str) -> String {
    match config::get(key) {
        Some(Value::Text(text)) => text,
        _ => String::new(),
    }
}

/// Hydra's items, or WZML-X's reason the search failed (`nzb_search.py:55-101`).
fn search(query: &str) -> Result<Vec<Item>, String> {
    let base = setting("hydra_url");
    if base.is_empty() {
        return Err("hydra_url is not set".into());
    }
    let key = setting("hydra_api_key");
    let params = form(&[("apikey", &key), ("t", "search"), ("q", query), ("limit", "50")]);
    let url = format!("{}/api?{params}", base.trim_end_matches('/'));
    let response =
        Request::get(&url).header("User-Agent", USER_AGENT).timeout(Duration::from_secs(15)).send().map_err(
            |e| match e.kind {
                ErrorKind::Timeout => "NZBHydra connection timed out".to_owned(),
                // The detail names the URL, which carries the API key.
                _ if key.is_empty() => e.detail,
                _ => e.detail.replace(&params, "…").replace(&key, "…"),
            },
        )?;
    let content = response.text();
    if response.status != 200 {
        let head: String = content.chars().take(300).collect();
        log::log(Level::Error, &format!("NZBHydra returned status {}: {head}", response.status));
        return Err(format!("NZBHydra returned HTTP {}", response.status));
    }
    let doc = roxmltree::Document::parse(&content).map_err(|_| "Invalid response from NZBHydra".to_owned())?;
    let root = doc.root_element();
    if let Some(error) = root.children().find(|n| n.has_tag_name("error")) {
        return Err(error.attribute("description").unwrap_or("Unknown error").into());
    }
    Ok(root
        .descendants()
        .filter(|n| n.has_tag_name("item"))
        .map(|item| Item {
            title: child(item, "title").unwrap_or("No Title Available").into(),
            link: child(item, "link").unwrap_or("No Link Available").into(),
            size: child(item, "size").and_then(|s| s.trim().parse().ok()).unwrap_or(0),
        })
        .collect())
}

fn child<'a>(item: roxmltree::Node<'a, '_>, name: &str) -> Option<&'a str> {
    item.children().find(|n| n.has_tag_name(name)).and_then(|n| n.text())
}

/// The page's nodes (`nzb_search.py:104-145`): the first 100 items, largest first.
fn page(mut items: Vec<Item>) -> Vec<Node> {
    items.truncate(100);
    items.sort_by_key(|item| std::cmp::Reverse(item.size));
    let mut nodes = vec![tag("b", vec![text("Search Results:")]), br(), br()];
    for (i, item) in items.iter().enumerate() {
        let id =
            item.link.split_once("getnzb/api/").map_or("Unknown", |(_, rest)| rest.split('?').next().unwrap_or(rest));
        nodes.extend([
            text(format!("{}. {}", i + 1, item.title)),
            br(),
            tag("b", vec![text("NZB ID:")]),
            text(" "),
            tag("code", vec![text(id)]),
            br(),
            tag("b", vec![text("Size:")]),
            text(format!(" {}", readable_size(item.size as f64))),
            br(),
            tag("b", vec![text("Mirror:")]),
            text(" "),
            tag("code", vec![text(format!("/nm {id}"))]),
            br(),
            tag("b", vec![text("Leech:")]),
            text(" "),
            tag("code", vec![text(format!("/nl {id}"))]),
            br(),
            text("━━━━━━━━━━━━━━━━━━━━━━"),
            br(),
            br(),
        ]);
    }
    nodes
}

fn reply(text: impl Into<String>) -> Reply {
    plugin_kit::reply(text, Vec::new(), None)
}

impl Guest for NzbSearch {
    fn invoke(invocation: Invocation) -> Result<Reply, Error> {
        let query = invocation.args.trim();
        if query.is_empty() {
            return Ok(reply(Text::plain("Please provide a search query. Example: `/nzbsearch movie title`.")));
        }
        let items = match search(query) {
            Ok(items) if items.is_empty() => return Ok(reply("No results found.")),
            Ok(items) => items,
            Err(error) => {
                log::log(Level::Error, &format!("NZBHydra search failed: {error}"));
                return Ok(reply(Text::default().bold("Search failed:").line().code(&error)));
            }
        };
        match telegraph::create_page(&format!("Search Results for '{query}'"), &page(items)) {
            Ok(path) => Ok(reply(
                Text::plain(&format!("Search results for '{query}' are available here"))
                    .line()
                    .link("Results", &format!("https://telegra.ph/{path}")),
            )),
            Err(error) => {
                log::log(Level::Error, &format!("Error in hydra_search: {}", error.detail));
                Ok(reply("Something went wrong."))
            }
        }
    }

    fn press(_: ButtonPress) -> Result<Response, Error> {
        Ok(Response { toast: None, alert: false, actions: Vec::new() })
    }
}

export_command!(NzbSearch);

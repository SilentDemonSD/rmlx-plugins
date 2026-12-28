//! The `/imdb` command. `invoke`: lists search results, or the one title an ID names; `press`: shows the picked title
//! or closes the list; `titles`: narrows results by year and type; `movie`: fills the owner's template, or the
//! built-in one, and sends the card; `title_id`: finds an ID in the text.

mod api;
mod card;

use plugin_kit::{button, fill, or, py, reply};
use rmlx_plugin_api::command::{Guest, export_command};
use rmlx_plugin_api::config::{self, Value as Setting};
use rmlx_plugin_api::types::{Action, ButtonPress, Error, Invocation, Reply, Response};
use serde_json::Value;

const DEFAULT_TEMPLATE: &str = "<b>Title: </b> {title} [{year}]
<b>Also Known As:</b> {aka}
<b>Rating ⭐️:</b> <i>{rating}</i>
<b>Release Info: </b> <a href=\"{url_releaseinfo}\">{release_date}</a>
<b>Genre: </b>{genres}
<b>IMDb URL:</b> {url}
<b>Language: </b>{languages}
<b>Country of Origin : </b> {countries}

<b>Story Line: </b><code>{plot}</code>

<a href=\"{url_cast}\">Read More ...</a>";

struct Imdb;

fn close() -> rmlx_plugin_api::types::Button {
    button("Close", "imdb:close".into())
}

fn pick(title: &Value) -> Vec<rmlx_plugin_api::types::Button> {
    let id = title["id"].as_str().unwrap_or_default().trim_start_matches("tt");
    let text = format!("{} ({})", py(&title["originalTitleText"]["text"]), py(&title["releaseYear"]["year"]));
    vec![button(&text, format!("imdb:movie:{id}"))]
}

fn title_id(query: &str) -> Option<&str> {
    let lower = query.to_ascii_lowercase();
    lower.match_indices("tt").find_map(|(at, _)| {
        let digits = &query[at + 2..];
        let end = digits.find(|c: char| !c.is_ascii_digit()).unwrap_or(digits.len());
        (end > 0).then(|| &digits[..end])
    })
}

fn titles(query: &str) -> Vec<Value> {
    let query = query.trim().to_lowercase();
    let tail: String = query.chars().rev().take(4).collect::<Vec<_>>().into_iter().rev().collect();
    let year =
        (tail.len() == 4 && tail.starts_with(['1', '2']) && tail.bytes().all(|b| b.is_ascii_digit())).then_some(tail);
    let year = year.filter(|year| !query.replace(year.as_str(), "").trim().is_empty());
    let title = year.as_deref().map_or(query.clone(), |year| query.replace(year, "").trim().to_string());
    let found = api::search(&title);
    let in_year: Vec<Value> = match &year {
        Some(year) => found.iter().filter(|t| or(&t["releaseYear"]["year"], "") == *year).cloned().collect(),
        None => Vec::new(),
    };
    let found = if in_year.is_empty() { found } else { in_year };
    let shows: Vec<Value> =
        found.iter().filter(|t| matches!(t["titleType"]["id"].as_str(), Some("movie" | "tvSeries"))).cloned().collect();
    if shows.is_empty() { found } else { shows }
}

fn search(query: &str) -> Reply {
    if query.is_empty() {
        let help = "<i>Send Movie / TV Series Name along with /imdb Command or send IMDB URL</i>";
        return reply(help, Vec::new(), None);
    }
    let mut buttons = match title_id(query) {
        Some(digits) => match api::title(digits) {
            Some(title) => vec![pick(&title)],
            None => return reply("<i>No Results Found</i>", Vec::new(), None),
        },
        None => {
            let found = titles(query);
            if found.is_empty() {
                return reply("<i>No Results Found</i>, Try Again or Use <b>Title ID</b>", Vec::new(), None);
            }
            found.iter().map(pick).collect()
        }
    };
    buttons.push(vec![close()]);
    reply("<b><i>Search Results found on IMDb.com</i></b>", buttons, None)
}

fn movie(digits: &str) -> Response {
    let Some(title) = api::title(digits) else {
        return Response { toast: Some("Not Found!".into()), alert: true, actions: vec![Action::Delete] };
    };
    let fields = card::fields(&title, digits);
    let field = |name: &str| fields.iter().find(|(n, _)| *n == name).map_or(String::new(), |(_, v)| v.clone());
    let template = match config::get("template") {
        Some(Setting::Text(text)) if !text.is_empty() => text,
        _ => DEFAULT_TEMPLATE.into(),
    };
    let caption = fill(&template, &fields).or_else(|| fill(DEFAULT_TEMPLATE, &fields)).unwrap_or_default();
    let text = format!("{caption}\n\n<a href=\"{}\">IMDb Trailer</a>", field("trailer"));
    let card = reply(text, vec![vec![close()]], Some(field("poster")));
    Response { toast: Some("Processing...".into()), alert: false, actions: vec![Action::Send(card), Action::Delete] }
}

impl Guest for Imdb {
    fn invoke(invocation: Invocation) -> Result<Reply, Error> {
        Ok(search(invocation.args.trim()))
    }

    fn press(press: ButtonPress) -> Result<Response, Error> {
        let mut parts = press.data.splitn(3, ':').skip(1);
        Ok(match (parts.next(), parts.next()) {
            (Some("movie"), Some(digits)) => movie(digits),
            _ => Response { toast: None, alert: false, actions: vec![Action::Delete] },
        })
    }
}

export_command!(Imdb);

//! `/mdl` (`/mydramalist`): search MyDramaList through kuryana, then a card for the picked drama (WZML-X
//! `plugins/mydramalist/mydramalist.py`, `render.py`).

use plugin_kit::{button, clip, fill, flag, or, py, quote, reply};
use rmlx_plugin_api::command::{Guest, export_command};
use rmlx_plugin_api::config::{self, Value as Setting};
use rmlx_plugin_api::http::Request;
use rmlx_plugin_api::log::{Level, log};
use rmlx_plugin_api::types::{Action, ButtonPress, Error, Invocation, Reply, Response};
use serde_json::Value;

const API: &str = "https://kuryana.vercel.app";
const FALLBACK_IMAGE: &str = "https://te.legra.ph/file/5af8d90a479b0d11df298.jpg";
/// Telegram's callback data limit.
const MAX_DATA: usize = 64;
const LIST_ITEMS: usize = 4;
/// `render.py:6-16`, its link's quotes doubled: §10.4's markup reads `href="…"` only.
const DEFAULT_TEMPLATE: &str = "<b>Title:</b> {title}
<b>Also Known As:</b> {aka}
<b>Rating ⭐️:</b> <i>{rating}</i>
<b>Release Info:</b> {aired_date}
<b>Genre:</b> {genres}
<b>MyDramaList URL:</b> {url}
<b>Country of Origin:</b> {country}

<b>Story Line:</b> {synopsis}

<a href=\"{url}\">Read More ...</a>";

struct MyDramaList;

fn get(path: &str) -> Option<Value> {
    match Request::get(&format!("{API}{path}")).send() {
        Ok(response) if response.status == 200 => serde_json::from_slice(&response.body).ok(),
        Ok(response) => {
            log(Level::Error, &format!("mydramalist: HTTP {} for {path}", response.status));
            None
        }
        Err(e) => {
            log(Level::Error, &format!("mydramalist: {}", e.detail));
            None
        }
    }
}

fn setting(key: &str, default: i64) -> i64 {
    match config::get(key) {
        Some(Setting::Integer(n)) => n,
        _ => default,
    }
}

fn genre_emoji(name: &str) -> &'static str {
    match name {
        "Action" => "🚀",
        "Adult" => "🔞",
        "Adventure" => "🌋",
        "Animation" => "🎠",
        "Biography" => "📜",
        "Comedy" => "🪗",
        "Crime" => "🔪",
        "Documentary" => "🎞",
        "Drama" => "🎭",
        "Family" => "👨‍👩‍👧‍👦",
        "Fantasy" => "🫧",
        "Film Noir" => "🎯",
        "Game Show" => "🎮",
        "History" => "🏛",
        "Horror" => "🧟",
        "Musical" => "🎻",
        "Music" => "🎸",
        "Mystery" => "🧳",
        "News" => "📰",
        "Reality-TV" => "🖥",
        "Romance" => "🥰",
        "Sci-Fi" => "🌠",
        "Short" => "📝",
        "Sport" => "⛳",
        "Talk-Show" => "👨‍🍳",
        "Thriller" => "🗡",
        "War" => "⚔",
        "Western" => "🪩",
        _ => "",
    }
}

/// pycountry's `countries.get(name=…)` for the countries MyDramaList lists; "South Korea", "Taiwan" and "Vietnam"
/// aren't pycountry names, so they get no flag there either.
/// ponytail: the countries MyDramaList uses, not all of ISO 3166; add a name when MyDramaList lists a new country.
fn flag_of(name: &str) -> String {
    let code = match name {
        "Japan" => "JP",
        "China" => "CN",
        "Thailand" => "TH",
        "Philippines" => "PH",
        "Hong Kong" => "HK",
        "Singapore" => "SG",
        "Malaysia" => "MY",
        "Indonesia" => "ID",
        "India" => "IN",
        _ => return String::new(),
    };
    flag(code)
}

fn items(value: &Value) -> &[Value] {
    value.as_array().map_or(&[], |items| &items[..items.len().min(LIST_ITEMS)])
}

/// `list_to_str` (`render.py:62-70`).
fn list_to_str(value: &Value) -> String {
    let items: Vec<String> = items(value).iter().map(py).collect();
    items.join(", ")
}

/// `list_to_hash` (`render.py:73-90`).
fn list_to_hash(values: &[Value], flags: bool, emoji: bool) -> String {
    let parts: Vec<String> = values
        .iter()
        .take(LIST_ITEMS)
        .filter_map(Value::as_str)
        .filter(|item| !item.is_empty())
        .map(|item| {
            let mut prefix = String::new();
            for mark in
                [flags.then(|| flag_of(item)), emoji.then(|| genre_emoji(item).to_string())].into_iter().flatten()
            {
                if !mark.is_empty() {
                    prefix.push_str(&mark);
                    prefix.push(' ');
                }
            }
            format!("{prefix}#{}", item.replace([' ', '-'], "_"))
        })
        .collect();
    parts.join(", ")
}

/// `drama_fields` (`render.py:93-126`).
fn drama_fields(drama: &Value, synopsis_limit: usize) -> Vec<(&'static str, String)> {
    let (details, others) = (&drama["details"], &drama["others"]);
    let cast: Vec<String> = items(&drama["casts"])
        .iter()
        .map(|c| format!("<a href=\"{}\">{}</a>", py(&c["link"]), py(&c["name"])))
        .collect();
    let poster = drama["poster"].as_str().unwrap_or_default().replace("c.jpg?v=1", "f.jpg?v=1").trim().to_string();
    vec![
        ("title", or(&drama["title"], "")),
        ("score", or(&details["score"], "")),
        ("aka", list_to_str(&drama["also_known_as"])),
        ("episodes", or(&details["episodes"], "")),
        ("type", or(&details["type"], "")),
        ("cast", cast.join(", ")),
        ("country", list_to_hash(std::slice::from_ref(&details["country"]), true, false)),
        ("aired_date", details.get("aired").map_or("N/A".into(), py)),
        ("aired_on", or(&details["aired_on"], "")),
        ("org_network", or(&details["original_network"], "")),
        ("duration", or(&details["duration"], "")),
        ("watchers", or(&details["watchers"], "")),
        ("ranked", or(&details["ranked"], "")),
        ("popularity", or(&details["popularity"], "")),
        ("related_content", list_to_str(&others["related_content"])),
        ("native_title", list_to_str(&others["native_title"])),
        ("director", list_to_str(&others["director"])),
        ("screenwriter", list_to_str(&others["screenwriter"])),
        ("genres", list_to_hash(others["genres"].as_array().map_or(&[], Vec::as_slice), false, true)),
        ("tags", list_to_str(&others["tags"])),
        ("poster", poster),
        ("synopsis", clip(drama["synopsis"].as_str().unwrap_or_default(), synopsis_limit, "...")),
        ("rating", format!("{} / 10", py(&drama["rating"]))),
        ("content_rating", or(&details["content_rating"], "")),
        ("url", or(&drama["link"], "")),
    ]
}

/// `mdl:drama:<slug>`, or the slug's MyDramaList id when the slug would pass Telegram's 64 bytes.
/// ponytail: assumes kuryana's `/id/<n>` takes the bare id as it takes `<n>-<name>`; unverified while kuryana is down.
fn pick(slug: &str) -> String {
    let data = format!("mydramalist:drama:{slug}");
    if data.len() <= MAX_DATA { data } else { format!("mydramalist:drama:{}", slug.split('-').next().unwrap_or(slug)) }
}

fn close() -> rmlx_plugin_api::types::Button {
    button("Close", "mydramalist:close".into())
}

/// `mydramalist.py:114-139`.
fn search(title: &str) -> Reply {
    if title.is_empty() {
        return reply("<b>Format :</b>\n<code>/mdl</code> <i>[movie or drama name]</i>", Vec::new(), None);
    }
    let found = get(&format!("/search/q/{}", quote(title)));
    let dramas = found.as_ref().and_then(|f| f["results"]["dramas"].as_array()).map_or(&[][..], Vec::as_slice);
    if dramas.is_empty() {
        return reply("<i>No results found. Try a different title.</i>", Vec::new(), None);
    }
    let count = usize::try_from(setting("results", 8)).unwrap_or(8);
    let mut buttons: Vec<_> = dramas
        .iter()
        .take(count)
        .map(|d| {
            vec![button(
                &format!("{} ({})", py(&d["title"]), py(&d["year"])),
                pick(d["slug"].as_str().unwrap_or_default()),
            )]
        })
        .collect();
    buttons.push(vec![close()]);
    reply("<b><i>Dramas found on MyDramaList</i></b>", buttons, None)
}

/// `mydramalist.py:142-181`: the card goes out as a new message and the list goes.
fn card(slug: &str) -> Vec<Action> {
    let Some(drama) =
        get(&format!("/id/{slug}")).and_then(|mut p| Some(p.get_mut("data")?.take())).filter(|d| !d.is_null())
    else {
        return vec![Action::Edit(reply("<i>MyDramaList did not answer.</i>", Vec::new(), None))];
    };
    let fields = drama_fields(&drama, usize::try_from(setting("synopsis_limit", 300)).unwrap_or(300));
    let template = match config::get("template") {
        Some(Setting::Text(text)) if !text.is_empty() => text,
        _ => DEFAULT_TEMPLATE.into(),
    };
    let caption = fill(&template, &fields).or_else(|| fill(DEFAULT_TEMPLATE, &fields)).unwrap_or_default();
    let poster = fields.iter().find(|(name, _)| *name == "poster").map(|(_, p)| p.clone()).filter(|p| !p.is_empty());
    let photo = poster.unwrap_or_else(|| FALLBACK_IMAGE.into());
    vec![Action::Send(reply(caption, vec![vec![close()]], Some(photo))), Action::Delete]
}

impl Guest for MyDramaList {
    fn invoke(invocation: Invocation) -> Result<Reply, Error> {
        Ok(search(invocation.args.trim()))
    }

    /// The server already refused a press by anyone but the menu's owner.
    fn press(press: ButtonPress) -> Result<Response, Error> {
        let mut parts = press.data.splitn(3, ':').skip(1);
        let actions = match (parts.next(), parts.next()) {
            (Some("drama"), Some(slug)) => card(slug),
            _ => vec![Action::Delete],
        };
        Ok(Response { toast: None, alert: false, actions })
    }
}

export_command!(MyDramaList);

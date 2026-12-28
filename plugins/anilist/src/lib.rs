//! The `/anime`, `/character`, `/manga` and `/animehelp` commands. `invoke`: routes a command; `press`: opens a detail
//! or goes back; `anime_view`, `character_view`: build the cards and their buttons; `manga`: the manga card; `links`:
//! site links shown under the text.

mod api;
mod render;

use plugin_kit::{button, clip, py, reply, rows};
use rmlx_plugin_api::command::{Guest, export_command};
use rmlx_plugin_api::config::{self, Value as Setting};
use rmlx_plugin_api::types::{Action, ButtonPress, Error, Invocation, Reply, Response};
use serde_json::Value;

const FALLBACK_IMAGE: &str = "https://te.legra.ph/file/8a5155c0fc61cc2b9728c.jpg";
const SPOILER_LIMIT: usize = 900;
const CHARACTER_LIMIT: usize = 700;
const MANGA_LIMIT: usize = 700;
const SECTIONS: [(&str, &str); 5] = [
    ("Reviews 📑", "rev"),
    ("Tags 🎯", "tags"),
    ("Relations 🧬", "rel"),
    ("Streaming Sites 📊", "sts"),
    ("Characters 👥", "cha"),
];
const HELP: &str = "⌬ <b><u>Anime Help</u></b>\n│\n┟ <b>/anime</b> → search AniList\n\
                    ┠ <b>/character</b> → search an AniList character\n┖ <b>/manga</b> → search manga";
const NO_ANSWER: &str = "<i>AniList did not answer.</i>";

struct AniList;

fn links(links: &[(&str, &str)]) -> String {
    let links: Vec<String> = links
        .iter()
        .filter(|(_, url)| !url.is_empty())
        .map(|(text, url)| format!("<a href=\"{url}\">{text}</a>"))
        .collect();
    if links.is_empty() { String::new() } else { format!("\n\n{}", links.join(" | ")) }
}

fn anime_view(media: &Value) -> Reply {
    let limit = match config::get("description_limit") {
        Some(Setting::Integer(n)) => usize::try_from(n).unwrap_or(500),
        _ => 500,
    };
    let template = match config::get("anime_template") {
        Some(Setting::Text(text)) => text,
        _ => String::new(),
    };
    let fields = render::anime_fields(media, limit);
    let field = |name: &str| fields.iter().find(|(n, _)| *n == name).map_or("", |(_, v)| v.as_str());
    let text = render::card(&template, &fields)
        + &links(&[("AniList Info 🎬", field("siteurl")), ("Trailer 🎞", field("trailer"))]);
    let id = py(&media["id"]);
    let buttons = SECTIONS.iter().map(|(label, key)| button(label, format!("anilist:{key}:{id}"))).collect();
    reply(text, rows(buttons, 3), None)
}

fn anime(query: &str) -> Reply {
    if query.is_empty() {
        return reply("<i>Provide AniList ID / Anime Name / MyAnimeList ID</i>", Vec::new(), None);
    }
    let Some(media) = api::anime(&api::variables(query)) else {
        return reply("<i>Nothing found on AniList.</i>", Vec::new(), None);
    };
    Reply { photo: api::banner(&media["id"], Some(FALLBACK_IMAGE)), ..anime_view(&media) }
}

fn character_view(person: &Value) -> Reply {
    let name = &person["name"];
    let header = format!(
        "<b>{}</b> (<code>{}</code>)\n\n",
        render::escape(&py(&name["full"])),
        render::escape(&py(&name["native"]))
    );
    let (hidden, visible) = render::spoiler_of(person["description"].as_str().unwrap_or_default());
    let buttons = if hidden.is_empty() {
        Vec::new()
    } else {
        vec![vec![button("🔍 View Spoiler", format!("anilist:spoil:{}", py(&person["id"])))]]
    };
    reply(header + &render::plain(&clip(visible, CHARACTER_LIMIT, "....")), buttons, None)
}

fn character(query: &str) -> Reply {
    if query.is_empty() {
        return reply("<b>Format :</b>\n<code>/character</code> <i>[search AniList Character]</i>", Vec::new(), None);
    }
    let Some(person) = api::character(&serde_json::json!({ "search": query })) else {
        return reply("<i>No character found.</i>", Vec::new(), None);
    };
    let photo = person["image"]["large"].as_str().filter(|url| !url.is_empty()).map(String::from);
    Reply { photo, ..character_view(&person) }
}

fn manga(query: &str) -> Reply {
    if query.is_empty() {
        return reply("<b>Format :</b>\n<code>/manga</code> <i>[search manga]</i>", Vec::new(), None);
    }
    let Some(media) = api::manga(query) else { return reply("<i>No manga found.</i>", Vec::new(), None) };
    let title = &media["title"];
    let mut first = format!("<b>{}</b>", render::escape(title["romaji"].as_str().unwrap_or_default()));
    if let Some(native) = title["native"].as_str().filter(|n| !n.is_empty()) {
        first.push_str(&format!(" (<code>{}</code>)", render::escape(native)));
    }
    let mut lines = vec![first];
    if let Some(year) = media["startDate"]["year"].as_u64() {
        lines.push(format!("<b>Start Date</b> → <code>{year}</code>"));
    }
    if let Some(status) = media["status"].as_str().filter(|s| !s.is_empty()) {
        lines.push(format!("<b>Status</b> → <code>{}</code>", render::escape(status)));
    }
    if let Some(score) = media["averageScore"].as_u64().filter(|s| *s > 0) {
        lines.push(format!("<b>Score</b> → <code>{score}</code>"));
    }
    let genres: Vec<String> =
        media["genres"].as_array().into_iter().flatten().map(|g| render::escape(&format!("#{}", py(g)))).collect();
    if !genres.is_empty() {
        lines.push(format!("<b>Genres</b> → {}", genres.join(", ")));
    }
    let description = render::synopsis(media["description"].as_str().unwrap_or_default(), MANGA_LIMIT);
    if !description.is_empty() {
        lines.push(format!("\n<i>{description}</i>"));
    }
    let site = render::escape(media["siteUrl"].as_str().unwrap_or_default());
    let text = lines.join("\n") + &links(&[("AniList Info", &site)]);
    reply(text, Vec::new(), api::banner(&media["id"], None))
}

fn back(action: &str, id: &str) -> Vec<Vec<rmlx_plugin_api::types::Button>> {
    vec![vec![button("⌫ Back", format!("anilist:{action}:{id}"))]]
}

fn edit(reply: Reply) -> Vec<Action> {
    vec![Action::Edit(reply)]
}

impl Guest for AniList {
    fn invoke(invocation: Invocation) -> Result<Reply, Error> {
        let query = invocation.args.trim();
        Ok(match invocation.command.as_str() {
            "anime" => anime(query),
            "character" => character(query),
            "manga" => manga(query),
            _ => reply(HELP, Vec::new(), None),
        })
    }

    fn press(press: ButtonPress) -> Result<Response, Error> {
        let mut parts = press.data.splitn(3, ':').skip(1);
        let (action, id) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
        let variables = serde_json::json!({ "id": id.parse::<u64>().unwrap_or_default() });
        let mut response = Response { toast: None, alert: false, actions: Vec::new() };
        if matches!(action, "spoil" | "chome") {
            let Some(person) = api::character(&variables) else {
                response.actions = edit(reply(NO_ANSWER, Vec::new(), None));
                return Ok(response);
            };
            response.actions = edit(if action == "chome" {
                character_view(&person)
            } else {
                response.toast = Some("Alert !! Shh".into());
                let (hidden, _) = render::spoiler_of(person["description"].as_str().unwrap_or_default());
                let hidden = clip(&hidden, SPOILER_LIMIT, "...");
                let text = format!("<b>Spoiler Ahead :</b>\n\n<tg-spoiler>{}</tg-spoiler>", render::plain(&hidden));
                reply(text, back("chome", id), None)
            });
            return Ok(response);
        }
        let Some(media) = api::anime(&variables) else {
            response.actions = edit(reply(NO_ANSWER, Vec::new(), None));
            return Ok(response);
        };
        response.actions = match action {
            "home" => edit(anime_view(&media)),
            _ => render::section(action, &media)
                .map(|text| edit(reply(text, back("home", id), None)))
                .unwrap_or_default(),
        };
        Ok(response)
    }
}

export_command!(AniList);

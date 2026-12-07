//! The anime card's fields and template (`render.py`), the detail sections (`anilist.py:80-143`) and AniList's
//! markdown (`anilist.py:37-38`).

use plugin_kit::{capitalize, clip, fill, flag, or, py, quote, readable_time, truthy};
use pulldown_cmark::{Parser, html};
use serde_json::Value;

pub const DEFAULT_TEMPLATE: &str = "<b>{ro_title}</b>({na_title})
<b>Format</b>: <code>{format}</code>
<b>Status</b>: <code>{status}</code>
<b>Start Date</b>: <code>{startdate}</code>
<b>End Date</b>: <code>{enddate}</code>
<b>Season</b>: <code>{season}</code>
<b>Country</b>: {country}
<b>Episodes</b>: <code>{episodes}</code>
<b>Duration</b>: <code>{duration}</code>
<b>Average Score</b>: <code>{avgscore}</code>
<b>Genres</b>: {genres}
<b>Hashtag</b>: {hashtag}
<b>Studios</b>: {studios}

<b>Description</b>: <i>{description}</i>";

const MONTHS: [&str; 12] = [
    "January",
    "February",
    "March",
    "April",
    "May",
    "June",
    "July",
    "August",
    "September",
    "October",
    "November",
    "December",
];

/// `queries.py:3-23`; where WZML-X picks one of several at random, the first.
fn genre_emoji(name: &str) -> &'static str {
    match name {
        "Action" => "👊",
        "Adventure" => "🪂",
        "Comedy" => "🤣",
        "Drama" => " 🎭",
        "Ecchi" => "💋",
        "Fantasy" => "🧞",
        "Hentai" => "🔞",
        "Horror" => "☠",
        "Mahou Shoujo" => "☯",
        "Mecha" => "🤖",
        "Music" => "🎸",
        "Mystery" => "🔮",
        "Psychological" => "♟",
        "Romance" => "💞",
        "Sci-Fi" => "🛸",
        "Slice of Life" => "☘",
        "Sports" => "⚽️",
        "Supernatural" => "🫧",
        "Thriller" => "🥶",
        _ => "",
    }
}

fn hashtag(name: &str) -> String {
    name.replace([' ', '-'], "_")
}

fn date(block: &Value) -> String {
    let (Some(day), Some(year)) = (block["day"].as_u64(), block["year"].as_u64()) else { return String::new() };
    let month = block["month"].as_u64().and_then(|m| MONTHS.get(usize::try_from(m).ok()?.checked_sub(1)?));
    format!("{} {day}, {year}", month.unwrap_or(&""))
}

/// pycountry's name for the countries AniList gives (`countryOfOrigin` is one of these four).
fn country(code: &Value) -> String {
    let Some(code) = code.as_str().filter(|c| !c.is_empty()) else { return String::new() };
    let name = match code {
        "JP" => "Japan",
        "KR" => "Korea, Republic of",
        "CN" => "China",
        "TW" => "Taiwan, Province of China",
        _ => return format!("#{code}"),
    };
    format!("{} #{}", flag(code), hashtag(name))
}

/// `datetime.fromtimestamp(t).strftime("%d %B, %Y")`, in UTC.
fn day_of(timestamp: i64) -> String {
    let days = timestamp.div_euclid(86_400) + 719_468;
    let (era, doe) = (days.div_euclid(146_097), days.rem_euclid(146_097));
    let yoe = (doe - doe / 1_460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let name = usize::try_from(month - 1).ok().and_then(|m| MONTHS.get(m)).unwrap_or(&"");
    format!("{day:02} {name}, {year}")
}

/// `anime_fields` (`render.py:56-99`).
pub fn anime_fields(media: &Value, description_limit: usize) -> Vec<(&'static str, String)> {
    let title = &media["title"];
    let trailer = &media["trailer"];
    let trailer = match (trailer["site"].as_str(), trailer["id"].as_str()) {
        (Some("youtube"), Some(id)) if !id.is_empty() => format!("https://youtu.be/{id}"),
        _ => String::new(),
    };
    let season = media["season"].as_str().filter(|s| !s.is_empty());
    let genres = media["genres"].as_array().map(Vec::as_slice).unwrap_or_default();
    let genres: Vec<String> =
        genres.iter().filter_map(Value::as_str).map(|g| format!("{} #{}", genre_emoji(g), hashtag(g))).collect();
    let studios = media["studios"]["nodes"].as_array().map(Vec::as_slice).unwrap_or_default();
    let studios: Vec<String> =
        studios.iter().map(|n| format!("<a href=\"{}\">{}</a>", py(&n["siteUrl"]), py(&n["name"]))).collect();
    let synonyms = media["synonyms"].as_array().map(Vec::as_slice).unwrap_or_default();
    let synonyms: Vec<&str> = synonyms.iter().filter_map(Value::as_str).collect();
    let text = |v: &Value| v.as_str().unwrap_or_default().to_string();
    vec![
        ("ro_title", text(&title["romaji"])),
        ("na_title", text(&title["native"])),
        ("en_title", text(&title["english"])),
        ("format", capitalize(media["format"].as_str().unwrap_or_default())),
        ("status", capitalize(media["status"].as_str().unwrap_or_default())),
        ("year", or(&media["seasonYear"], "N/A")),
        ("startdate", date(&media["startDate"])),
        ("enddate", date(&media["endDate"])),
        ("season", season.map(|s| format!("{} {}", capitalize(s), py(&media["seasonYear"]))).unwrap_or_default()),
        ("country", country(&media["countryOfOrigin"])),
        ("episodes", or(&media["episodes"], "N/A")),
        ("duration", media["duration"].as_u64().filter(|d| *d > 0).map_or("N/A".into(), |d| readable_time(d * 60))),
        (
            "avgscore",
            if truthy(&media["averageScore"]) { format!("{}%", py(&media["averageScore"])) } else { String::new() },
        ),
        ("genres", genres.join(", ")),
        ("studios", studios.join(", ")),
        ("source", or(&media["source"], "-")),
        ("hashtag", or(&media["hashtag"], "N/A")),
        ("synonyms", synonyms.join(", ")),
        ("siteurl", or(&media["siteUrl"], "")),
        ("trailer", trailer),
        ("postup", media["updatedAt"].as_i64().filter(|t| *t != 0).map(day_of).unwrap_or_default()),
        ("description", clip(media["description"].as_str().unwrap_or_default(), description_limit, "....")),
        ("popularity", or(&media["popularity"], "")),
        ("trending", or(&media["trending"], "")),
        ("favourites", or(&media["favourites"], "")),
        ("siteid", py(&media["id"])),
        ("bannerimg", or(&media["bannerImage"], "")),
        ("coverimg", or(&media["coverImage"]["large"], "")),
    ]
}

/// The owner's template, or the built-in one when it is unset or doesn't fill (`render.py:102-106`).
pub fn card(template: &str, fields: &[(&str, String)]) -> String {
    let template = if template.is_empty() { DEFAULT_TEMPLATE } else { template };
    fill(template, fields).or_else(|| fill(DEFAULT_TEMPLATE, fields)).unwrap_or_default().replace("<br>", "")
}

fn list(value: &Value, take: usize) -> impl Iterator<Item = &Value> {
    value.as_array().into_iter().flatten().take(take)
}

/// The text of a detail button: `tags`, `sts`, `rev`, `rel` or `cha`.
pub fn section(action: &str, media: &Value) -> Option<String> {
    let (head, rows, sep): (&str, Vec<String>, &str) = match action {
        "tags" => {
            let rows = list(&media["tags"], usize::MAX).map(|tag| {
                let name = tag["name"].as_str().unwrap_or_default();
                format!(
                    "<a href=\"https://anilist.co/search/anime?genres={}\">{name}</a> {}%",
                    quote(name),
                    py(&tag["rank"])
                )
            });
            ("<b>Tags :</b>", rows.collect(), "\n")
        }
        "sts" => {
            let rows = list(&media["externalLinks"], usize::MAX)
                .map(|link| format!("<a href=\"{}\">{}</a>", py(&link["url"]), py(&link["site"])));
            ("<b>External & Streaming Links :</b>", rows.collect(), "\n")
        }
        "rev" => {
            let rows = list(&media["reviews"]["nodes"], 8).map(|item| {
                format!(
                    "<a href=\"{}\">{}</a>\n<b>Score :</b> <code>{} / 100</code>\n<i>By {}</i>",
                    py(&item["siteUrl"]),
                    py(&item["summary"]),
                    py(&item["score"]),
                    py(&item["user"]["name"])
                )
            });
            ("<b>Reviews :</b>", rows.collect(), "\n\n")
        }
        "rel" => {
            let rows = list(&media["relations"]["edges"], usize::MAX).map(|edge| {
                let (node, title) = (&edge["node"], &edge["node"]["title"]);
                let name = if truthy(&title["english"]) { &title["english"] } else { &title["romaji"] };
                let cap = |v: &Value| capitalize(v.as_str().unwrap_or_default());
                format!(
                    "<a href=\"{}\">{}</a> ({})\n<b>Format</b>: <code>{}</code>\n<b>Status</b>: <code>{}</code>\n\
                     <b>Average Score</b>: <code>{}%</code>\n<b>Source</b>: <code>{}</code>\n\
                     <b>Relation Type</b>: <code>{}</code>",
                    py(&node["siteUrl"]),
                    py(name),
                    py(&title["romaji"]),
                    cap(&node["format"]),
                    cap(&node["status"]),
                    py(&node["averageScore"]),
                    cap(&node["source"]),
                    capitalize(&or(&edge["relationType"], "N/A"))
                )
            });
            ("<b>Relations :</b>", rows.collect(), "\n\n")
        }
        "cha" => {
            let rows = list(&media["characters"]["edges"], 8).map(|edge| {
                let (node, name) = (&edge["node"], &edge["node"]["name"]);
                format!(
                    "• <a href=\"{}\">{}</a> ({})\n<b>Role :</b> {}",
                    py(&node["siteUrl"]),
                    py(&name["full"]),
                    py(&name["native"]),
                    capitalize(edge["role"].as_str().unwrap_or_default())
                )
            });
            ("<b>List of Characters :</b>", rows.collect(), "\n\n")
        }
        _ => return None,
    };
    Some(format!("{head}\n\n{}", rows.join(sep)))
}

/// A character's description split into its `~!spoiler!~` and the rest before it (`anilist.py:171-180`).
pub fn spoiler_of(description: &str) -> (String, &str) {
    let (Some((visible, after)), true) = (description.split_once("~!"), description.contains("!~")) else {
        return (String::new(), description);
    };
    let hidden = after.rsplit_once("!~").map_or(after, |(hidden, _)| hidden);
    (hidden.replace("~!", "").replace("!~", ""), visible)
}

/// `markdown(text)` without its paragraphs, with the tags §10.4's markup reads (`anilist.py:37-38`). Other tags
/// (`<br>`, lists, headings) are dropped, as Telegram's HTML parser drops them for WZML-X.
pub fn plain(text: &str) -> String {
    let mut html = String::new();
    html::push_html(&mut html, Parser::new(text));
    let html = html.trim_end().replace("<strong>", "<b>").replace("</strong>", "</b>");
    let html = html.replace("<em>", "<i>").replace("</em>", "</i>");
    let mut out = String::with_capacity(html.len());
    let mut rest = html.as_str();
    while let Some(start) = rest.find('<') {
        out.push_str(&rest[..start]);
        let Some(end) = rest[start..].find('>') else { break };
        let tag = &rest[start..=start + end];
        let name: String =
            tag[1..].trim_start_matches('/').chars().take_while(|c| c.is_ascii_alphanumeric() || *c == '-').collect();
        if MARKUP_TAGS.contains(&name.as_str()) {
            out.push_str(tag);
        }
        rest = &rest[start + end + 1..];
    }
    out.push_str(rest);
    out
}

const MARKUP_TAGS: [&str; 9] = ["b", "i", "u", "s", "code", "pre", "a", "blockquote", "tg-spoiler"];

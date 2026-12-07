//! The card's fields (`imdb.py:94-301`) and WZML-X's list helpers (`304-359`).

use plugin_kit::{capitalize, clip, or, readable_time};
use serde_json::Value;

const LIST_ITEMS: usize = 4;
pub const NO_POSTER: &str = "https://telegra.ph/file/5af8d90a479b0d11df298.jpg";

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

/// `list_to_str`: one item as it is, more as `a, b, c, d ...`.
pub fn list_to_str(items: &[String]) -> String {
    match items {
        [] => String::new(),
        [one] => one.clone(),
        _ => format!("{} ...", items[..items.len().min(LIST_ITEMS)].join(", ")),
    }
}

/// `list_to_plain`.
fn list_to_plain(items: &[String]) -> String {
    items[..items.len().min(10)].join(", ")
}

/// `list_to_hash` without flags, which the card never asks for.
fn list_to_hash(items: &[String], emoji: bool) -> String {
    let tag = |item: &String| {
        let tag = item.replace([' ', '-'], "_");
        if emoji { format!("{} #{tag}", genre_emoji(item)) } else { format!("#{tag}") }
    };
    let tags: Vec<String> = items.iter().take(LIST_ITEMS).map(tag).collect();
    tags.join(", ")
}

fn texts(value: &Value, list: &str, field: &str) -> Vec<String> {
    let items = value[list].as_array().map_or(&[][..], Vec::as_slice);
    items.iter().filter_map(|item| item[field].as_str()).map(String::from).collect()
}

fn credits(title: &Value, category: &str) -> Vec<String> {
    let groups = title["principalCredits"].as_array().map_or(&[][..], Vec::as_slice);
    let group = groups.iter().find(|g| g["category"]["id"] == category);
    let credits = group.and_then(|g| g["credits"].as_array()).map_or(&[][..], Vec::as_slice);
    credits.iter().filter_map(|c| c["name"]["nameText"]["text"].as_str()).map(String::from).collect()
}

/// imdbio's `_release_date`: `2010-07-16`, or as much of it as IMDb knows.
fn release_date(date: &Value) -> Option<String> {
    let year = date["year"].as_u64()?;
    Some(match (date["month"].as_u64(), date["day"].as_u64()) {
        (None, _) => year.to_string(),
        (Some(month), None) => format!("{year}-{month:02}"),
        (Some(month), Some(day)) => format!("{year}-{month:02}-{day:02}"),
    })
}

/// `get_poster(id, id=True)`'s fields, from what the GraphQL title carries; the rest are WZML-X's empty values.
pub fn fields(title: &Value, digits: &str) -> Vec<(&'static str, String)> {
    let not = |text: String, default: &str| if text.is_empty() { default.to_string() } else { text };
    let year = &title["releaseYear"];
    let plot_full = title["plot"]["plotText"]["plainText"].as_str().unwrap_or_default().to_string();
    let plot = clip(&plot_full, 300, "...");
    let trailer = title["primaryVideos"]["edges"][0]["node"]["id"].as_str();
    let nodes = title["akas"]["edges"].as_array().map_or(&[][..], Vec::as_slice);
    let mut akas: Vec<String> = Vec::new();
    for text in nodes.iter().filter_map(|e| e["node"]["text"].as_str()) {
        if akas.len() < LIST_ITEMS && !akas.iter().any(|a| a.to_lowercase() == text.to_lowercase()) {
            akas.push(text.into());
        }
    }
    let end_year = year["endYear"].as_u64().map(|y| format!("-{y}")).unwrap_or_default();
    let kind = match title["titleType"]["id"].as_str().unwrap_or_default() {
        "tvSeries" | "tvMiniSeries" => "Series".into(),
        "tvEpisode" => "Episode".into(),
        other => capitalize(other),
    };
    let genres = texts(&title["genres"], "genres", "text");
    let countries = texts(&title["countriesOfOrigin"], "countries", "text");
    let languages = texts(&title["spokenLanguages"], "spokenLanguages", "text");
    let minutes = title["runtime"]["seconds"].as_u64().unwrap_or_default() / 60;
    let release = release_date(&title["releaseDate"]);
    let rating = &title["ratingsSummary"]["aggregateRating"];
    vec![
        ("title", or(&title["originalTitleText"]["text"], "N/A")),
        ("trailer", trailer.map_or("https://imdb.com/".into(), |id| format!("https://www.imdb.com/video/{id}"))),
        ("votes", or(&title["ratingsSummary"]["voteCount"], "N/A")),
        ("aka", not(list_to_str(&akas), "N/A")),
        ("seasons", "N/A".into()),
        ("box_office", "N/A".into()),
        ("localized_title", or(&title["titleText"]["text"], "N/A")),
        ("kind", kind),
        ("imdb_id", format!("tt{digits}")),
        ("cast", not(list_to_str(&credits(title, "cast")), "N/A")),
        ("runtime", not(readable_time(minutes * 60), "N/A")),
        ("countries", not(list_to_hash(&countries, false), "N/A")),
        ("languages", not(list_to_hash(&languages, false), "N/A")),
        ("director", not(list_to_str(&credits(title, "director")), "N/A")),
        ("writer", not(list_to_str(&credits(title, "writer")), "N/A")),
        ("producer", "N/A".into()),
        ("composer", "N/A".into()),
        ("cinematographer", "N/A".into()),
        ("music_team", "N/A".into()),
        ("release_date", release.unwrap_or_else(|| or(&year["year"], "N/A"))),
        ("year", or(&year["year"], "N/A")),
        ("genres", not(list_to_hash(&genres, true), "N/A")),
        ("genres_plain", not(list_to_plain(&genres), "N/A")),
        ("countries_plain", not(list_to_plain(&countries), "N/A")),
        ("languages_plain", not(list_to_plain(&languages), "N/A")),
        ("poster", title["primaryImage"]["url"].as_str().filter(|u| !u.is_empty()).unwrap_or(NO_POSTER).into()),
        ("plot", not(plot, "N/A")),
        ("plot_full", not(plot_full, "N/A")),
        ("rating", format!("{} / 10", or(rating, "N/A"))),
        ("url", format!("https://www.imdb.com/title/tt{digits}/")),
        ("url_cast", format!("https://www.imdb.com/title/tt{digits}/fullcredits#cast")),
        ("url_releaseinfo", format!("https://www.imdb.com/title/tt{digits}/releaseinfo")),
        ("awards", "N/A".into()),
        ("production", "N/A".into()),
        ("metascore", title["metacritic"]["metascore"]["score"].as_u64().map(|s| s.to_string()).unwrap_or_default()),
        ("year_text", format!("{}{end_year}", or(&year["year"], "N/A"))),
        ("end_year", end_year),
        ("certificate", or(&title["certificate"]["rating"], "")),
        ("keywords", String::new()),
        ("creators", "N/A".into()),
        ("budget", String::new()),
        ("box_opening", String::new()),
        ("box_domestic", String::new()),
        ("release_country", or(&title["releaseDate"]["country"]["text"], "")),
        ("production_companies", "[]".into()),
    ]
}

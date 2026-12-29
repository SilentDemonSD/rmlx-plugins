//! Runs the built plugin on recorded AniList answers and checks the anime, character and manga cards, their buttons
//! and their spoilers.

#![cfg(test)]

use std::path::Path;

use rmlx_plugin_template::http::Method;
use rmlx_plugin_template::types::{Action, ButtonPress, Invocation, Reply};
use rmlx_plugin_template::{Answer, Mock, build};

const GRAPHQL: &str = "https://graphql.anilist.co";

fn answer(method: Method, url: &str, status: u16, body: &str) -> Answer {
    Answer { method, url: url.into(), status, headers: Vec::new(), body: body.as_bytes().to_vec() }
}

fn graphql(mock: &mut Mock, status: u16, body: &str) {
    mock.fakes.answers = vec![
        answer(Method::Post, GRAPHQL, status, body),
        answer(Method::Head, "https://img.anili.st/media/154587", 200, ""),
    ];
}

fn invocation(command: &str, args: &str) -> Invocation {
    Invocation { command: command.into(), args: args.into(), user: 7, attachment: None }
}

async fn edited(mock: &mut Mock, data: &str) -> (Option<String>, Reply) {
    let response = mock.press(&ButtonPress { data: data.into(), user: 7 }).await.unwrap().unwrap();
    match response.actions.as_slice() {
        [Action::Edit(reply)] => (response.toast, reply.clone()),
        other => panic!("{data}: {other:?}"),
    }
}

#[tokio::test]
async fn anime_character_and_manga_read_like_wzml_x() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let wasm = build(&dir.join("../../Cargo.toml"), "anilist").unwrap();
    let mut mock = Mock::load(&wasm, &std::fs::read_to_string(dir.join("plugin.toml")).unwrap()).unwrap();
    let recorded = |name: &str| std::fs::read_to_string(dir.join("tests/answers").join(name)).unwrap();

    graphql(&mut mock, 404, &recorded("anime_none.json"));
    let none = mock.invoke(&invocation("anime", "zzzxqqnotananime"), None).await.unwrap().unwrap();
    assert_eq!(none.text, "<i>Nothing found on AniList.</i>");

    graphql(&mut mock, 200, &recorded("anime.json"));
    let card = mock.invoke(&invocation("anime", "Frieren"), None).await.unwrap().unwrap();
    for line in [
        "<b>Sousou no Frieren</b>(葬送のフリーレン)\n<b>Format</b>: <code>Tv</code>\n<b>Status</b>: <code>Finished</code>",
        "<b>Start Date</b>: <code>September 29, 2023</code>\n<b>End Date</b>: <code>March 22, 2024</code>",
        "<b>Season</b>: <code>Fall 2023</code>\n<b>Country</b>: 🇯🇵 #Japan\n<b>Episodes</b>: <code>28</code>",
        "<b>Duration</b>: <code>24m</code>",
        "<b>Genres</b>: 🪂 #Adventure,  🎭 #Drama, 🧞 #Fantasy",
        "\n\n<a href=\"https://anilist.co/anime/154587\">AniList Info 🎬</a> | <a href=\"https://youtu.be/",
    ] {
        assert!(card.text.contains(line), "{line}\nnot in\n{}", card.text);
    }
    assert!(!card.text.contains("<br>"));
    assert_eq!(card.photo.as_deref(), Some("https://img.anili.st/media/154587"));
    let labels: Vec<Vec<&str>> = card.buttons.iter().map(|row| row.iter().map(|b| b.text.as_str()).collect()).collect();
    assert_eq!(labels, [vec!["Reviews 📑", "Tags 🎯", "Relations 🧬"], vec!["Streaming Sites 📊", "Characters 👥"]]);

    mock.fakes.answers.clear();
    let (_, tags) = edited(&mut mock, "anilist:tags:154587").await;
    assert!(
        tags.text.starts_with("<b>Tags :</b>\n\n<a href=\"https://anilist.co/search/anime?genres="),
        "{}",
        tags.text
    );
    assert_eq!(tags.buttons[0][0].data, "anilist:home:154587");
    assert_eq!(mock.fakes.requests.len(), 3, "the press read the card from kv: {:?}", mock.fakes.requests);

    mock.fakes.answers = vec![answer(Method::Post, GRAPHQL, 200, &recorded("character_spoiler.json"))];
    let lelouch = mock.invoke(&invocation("character", "Lelouch"), None).await.unwrap().unwrap();
    assert!(
        lelouch
            .text
            .starts_with("<b>Lelouch Lamperouge</b> (<code>ルルーシュ・ランペルージ</code>)\n\n<b>Nationality:</b>")
    );
    assert!(lelouch.text.contains("<a href=\"https://anilist.co/character/1807\">Sayoko Shinozaki</a>"));
    assert!(!lelouch.text.contains("eleventh prince"), "the spoiler stays hidden");
    assert!(!lelouch.text.contains("<br"), "tags the markup doesn't read are dropped");
    assert_eq!(lelouch.buttons[0][0].text, "🔍 View Spoiler");
    let (toast, spoiler) = edited(&mut mock, &lelouch.buttons[0][0].data).await;
    assert_eq!(toast.as_deref(), Some("Alert !! Shh"));
    assert!(spoiler.text.starts_with("<b>Spoiler Ahead :</b>\n\n<tg-spoiler>Lelouch is the son"), "{}", spoiler.text);

    mock.fakes.answers = vec![answer(Method::Post, GRAPHQL, 200, &recorded("manga.json"))];
    let manga = mock.invoke(&invocation("manga", "Berserk"), None).await.unwrap().unwrap();
    assert!(manga.text.starts_with("<b>Berserk</b> (<code>ベルセルク</code>)\n<b>Start Date</b> → <code>1989</code>"));
    assert_eq!(manga.photo, None, "img.anili.st didn't answer and the manga goes without a photo");

    graphql(&mut mock, 200, &recorded("anime.json"));
    mock.check_command(&invocation("anime", "154587")).await.unwrap();
}

fn visible(markup: &str) -> String {
    let mut out = String::new();
    let mut tag = false;
    for c in markup.chars() {
        match c {
            '<' => tag = true,
            '>' => tag = false,
            _ if !tag => out.push(c),
            _ => {}
        }
    }
    out.replace("&lt;", "<").replace("&gt;", ">").replace("&quot;", "\"").replace("&amp;", "&")
}

#[tokio::test]
async fn site_text_is_escaped_and_captions_fit() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let wasm = build(&dir.join("../../Cargo.toml"), "anilist").unwrap();
    let mut mock = Mock::load(&wasm, &std::fs::read_to_string(dir.join("plugin.toml")).unwrap()).unwrap();

    let edge = r#"{"relationType":"SEQUEL","node":{"siteUrl":"https://anilist.co/anime/1","title":{"english":"A <b> & B","romaji":"R"}}}"#;
    let edges = vec![edge; 30].join(",");
    let body = format!(r#"{{"data":{{"Media":{{"id":999,"relations":{{"edges":[{edges}]}}}}}}}}"#);
    graphql(&mut mock, 200, &body);
    let (_, relations) = edited(&mut mock, "anilist:rel:999").await;
    assert!(relations.text.contains(">A &lt;b&gt; &amp; B</a> (R)"), "{}", relations.text);
    assert!(visible(&relations.text).encode_utf16().count() <= 1000, "{}", visible(&relations.text).len());
    assert!(relations.text.ends_with("<code>Sequel</code>"), "whole rows only: {}", relations.text);

    graphql(&mut mock, 200, r#"{"data":{"Media":{"id":5,"format":"A<B","genres":["R&B"]}}}"#);
    let card = mock.invoke(&invocation("anime", "5"), None).await.unwrap().unwrap();
    assert!(card.text.contains("<code>A&lt;b</code>") && card.text.contains("#R&amp;B"), "{}", card.text);

    let long = format!("Tom &amp; <i>Jerry</i><br>{}", "x".repeat(1500));
    let body = format!(
        r#"{{"data":{{"Media":{{"id":2,"title":{{"romaji":"I <3 & you"}},"siteUrl":"https://anilist.co/manga/2","description":"{long}"}}}}}}"#
    );
    graphql(&mut mock, 200, &body);
    let manga = mock.invoke(&invocation("manga", "x"), None).await.unwrap().unwrap();
    assert!(manga.text.starts_with("<b>I &lt;3 &amp; you</b>"), "{}", manga.text);
    assert!(manga.text.contains("<i>Tom &amp; Jerryx"), "{}", manga.text);
    assert!(manga.text.ends_with("x....</i>\n\n<a href=\"https://anilist.co/manga/2\">AniList Info</a>"));
    assert!(visible(&manga.text).encode_utf16().count() <= 1024);
}

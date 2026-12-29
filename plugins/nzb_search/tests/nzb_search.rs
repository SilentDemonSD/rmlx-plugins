//! Runs the built plugin on a recorded Hydra answer: results land on a Telegraph page, and an empty search says so.

use std::path::Path;

use rmlx_plugin_template::http::Method;
use rmlx_plugin_template::manifest::Value;
use rmlx_plugin_template::types::Invocation;
use rmlx_plugin_template::{Answer, Mock, build};

const HYDRA: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<rss version="2.0"><channel><title>NZBHydra2</title>
<item><title>Small.Show.S01E01</title><link>https://hydra.test/getnzb/api/111?apikey=k</link><size>1048576</size></item>
<item><title>Big &amp; Loud 2160p</title><link>https://hydra.test/getnzb/api/222?apikey=k</link><size>5368709120</size></item>
</channel></rss>"#;

fn post(url: &str, body: &str) -> Answer {
    Answer { method: Method::Post, url: url.into(), status: 200, headers: Vec::new(), body: body.into() }
}

fn search(query: &str) -> Invocation {
    Invocation { command: "nzbsearch".into(), args: query.into(), user: 1, attachment: None }
}

#[tokio::test]
async fn hydra_results_land_on_a_telegraph_page() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let wasm = build(&dir.join("../../Cargo.toml"), "nzb_search").unwrap();
    let mut mock = Mock::load(&wasm, &std::fs::read_to_string(dir.join("plugin.toml")).unwrap()).unwrap();

    let unset = mock.invoke(&search("dune"), None).await.unwrap().unwrap();
    assert_eq!(unset.text, "<b>Search failed:</b>\n<code>hydra_url is not set</code>");

    mock.fakes.settings.insert("hydra_url".into(), Value::Text("https://hydra.test/".into()));
    mock.fakes.settings.insert("hydra_api_key".into(), Value::Text("k".into()));
    mock.fakes.answer("https://hydra.test/api?apikey=k&t=search&q=big+loud&limit=50", HYDRA);
    mock.fakes.answer("https://hydra.test/api?apikey=k&t=search&q=nothing&limit=50", "<rss><channel/></rss>");
    mock.fakes
        .answers
        .push(post("https://api.telegra.ph/createAccount", r#"{"ok":true,"result":{"access_token":"t"}}"#));
    mock.fakes
        .answers
        .push(post("https://api.telegra.ph/createPage", r#"{"ok":true,"result":{"path":"Results-12-07"}}"#));

    mock.fakes.settings.insert("hydra_api_key".into(), Value::Text("secret-key".into()));
    let down = mock.invoke(&search("big loud"), None).await.unwrap().unwrap();
    assert!(down.text.starts_with("<b>Search failed:</b>") && !down.text.contains("secret-key"), "{}", down.text);
    mock.fakes.settings.insert("hydra_api_key".into(), Value::Text("k".into()));

    let none = mock.invoke(&search("nothing"), None).await.unwrap().unwrap();
    assert_eq!(none.text, "No results found.");

    let found = mock.invoke(&search("big loud"), None).await.unwrap().unwrap();
    assert_eq!(
        found.text,
        "Search results for &#39;big loud&#39; are available here\n<a href=\"https://telegra.ph/Results-12-07\">Results</a>"
            .replace("&#39;", "'")
    );
    assert_eq!(mock.fakes.kv.get("telegraph_token").map(String::as_str), Some("t"));
    mock.check_command(&search("big loud")).await.unwrap();
}

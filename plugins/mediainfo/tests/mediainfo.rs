//! Runs the built plugin on the mock host: a replied file and a link each get a Telegraph page.

use std::path::Path;

use rmlx_plugin_template::http::Method;
use rmlx_plugin_template::types::Invocation;
use rmlx_plugin_template::{Answer, Mock, build};

fn post(url: &str, body: &str) -> Answer {
    Answer { method: Method::Post, url: url.into(), status: 200, headers: Vec::new(), body: body.into() }
}

fn mediainfo(args: &str) -> Invocation {
    Invocation { command: "mediainfo".into(), args: args.into(), user: 1, attachment: None }
}

#[tokio::test]
async fn a_replied_file_gets_a_mediainfo_page() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let wasm = build(&dir.join("../../Cargo.toml"), "mediainfo").unwrap();
    let mut mock = Mock::load(&wasm, &std::fs::read_to_string(dir.join("plugin.toml")).unwrap()).unwrap();

    let help = mock.invoke(&mediainfo(""), None).await.unwrap().unwrap();
    assert!(help.text.starts_with("<b>By replying to media:</b>"), "{}", help.text);

    mock.fakes
        .answers
        .push(post("https://api.telegra.ph/createAccount", r#"{"ok":true,"result":{"access_token":"t"}}"#));
    mock.fakes
        .answers
        .push(post("https://api.telegra.ph/createPage", r#"{"ok":true,"result":{"path":"MediaInfo-X-12-07"}}"#));
    let sample = std::fs::read(dir.join("tests/sample.mkv")).unwrap();
    let media = mock.fakes.task_folder.join("Dune.mkv");
    std::fs::write(&media, &sample).unwrap();

    let reply = mock.invoke(&mediainfo(""), Some(&media)).await.unwrap().unwrap();
    assert_eq!(reply.text, "<b>MediaInfo:</b>\n\n➲ <b>Link :</b> https://graph.org/MediaInfo-X-12-07");
    assert!(mock.fakes.runs.is_empty());

    let range = [("content-range".to_owned(), format!("bytes 0-{}/734003200", sample.len() - 1))];
    let file = Answer {
        method: Method::Get,
        headers: range.into(),
        body: sample,
        ..post("https://files.test/v/Dune.mkv", "")
    };
    mock.fakes.answers.push(file);
    let linked = mock.invoke(&mediainfo("https://files.test/v/Dune.mkv"), None).await.unwrap().unwrap();
    assert_eq!(linked.text, reply.text);

    let gone = Answer { method: Method::Get, status: 404, ..post("https://files.test/gone.mkv", "<html>Not here") };
    mock.fakes.answers.push(gone);
    let failed = mock.invoke(&mediainfo("https://files.test/gone.mkv"), None).await.unwrap().unwrap();
    assert_eq!(failed.text, "MediaInfo Stopped due to the link answered HTTP 404");
}

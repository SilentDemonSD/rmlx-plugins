use std::path::Path;

use rmlx_plugin_mock::http::Method;
use rmlx_plugin_mock::types::Invocation;
use rmlx_plugin_mock::{Answer, Mock, build};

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
        .tool("mediainfo", "General\nComplete name : /srv/bot/data/tmp/plugin-1/Dune.mkv\n\nVideo\nFormat : AVC\n");
    mock.fakes
        .answers
        .push(post("https://api.telegra.ph/createAccount", r#"{"ok":true,"result":{"access_token":"t"}}"#));
    mock.fakes
        .answers
        .push(post("https://api.telegra.ph/createPage", r#"{"ok":true,"result":{"path":"MediaInfo-X-12-07"}}"#));
    let media = mock.fakes.task_folder.join("Dune.mkv");
    std::fs::write(&media, b"\x1a\x45\xdf\xa3").unwrap();

    let reply = mock.invoke(&mediainfo(""), Some(&media)).await.unwrap().unwrap();
    assert_eq!(reply.text, "<b>MediaInfo:</b>\n\n➲ <b>Link :</b> https://graph.org/MediaInfo-X-12-07");
    assert_eq!(mock.fakes.runs, [("mediainfo".to_owned(), vec![media.display().to_string()])]);

    let range = [("content-range".to_owned(), "bytes 0-3/734003200".to_owned())];
    let file = Answer { headers: range.into(), ..post("https://files.test/v/Dune.mkv", "Eß£") };
    mock.fakes.answers.push(Answer { method: Method::Get, ..file });
    let linked = mock.invoke(&mediainfo("https://files.test/v/Dune.mkv"), None).await.unwrap().unwrap();
    assert_eq!(linked.text, reply.text);
    assert_eq!(std::fs::read_dir(&mock.fakes.data_folder).unwrap().count(), 0);
}

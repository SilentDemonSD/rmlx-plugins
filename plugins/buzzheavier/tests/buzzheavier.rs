//! Runs the built plugin on the mock host: a folder uploads as a tree, a bad or missing token fails clearly, and no
//! error shows the token.

#![allow(clippy::unwrap_used, reason = "the helpers load the plugin for tests")]

use std::path::Path;

use rmlx_plugin_template::http::Method;
use rmlx_plugin_template::{Answer, Mock, build};

fn load() -> Mock {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let wasm = build(&dir.join("../../Cargo.toml"), "buzzheavier").unwrap();
    Mock::load(&wasm, &std::fs::read_to_string(dir.join("plugin.toml")).unwrap()).unwrap()
}

fn answer(mock: &mut Mock, method: Method, url: &str, status: u16, body: &str) {
    mock.fakes.answers.push(Answer {
        method,
        url: url.into(),
        status,
        headers: Vec::new(),
        body: body.as_bytes().to_vec(),
    });
}

#[tokio::test]
async fn a_folder_uploads_as_a_tree_under_the_root() {
    let mut mock = load();
    std::fs::create_dir_all(mock.fakes.task_folder.join("Show/s")).unwrap();
    std::fs::write(mock.fakes.task_folder.join("Show/a.bin"), b"abc").unwrap();
    std::fs::write(mock.fakes.task_folder.join("Show/s/b.bin"), b"de").unwrap();
    answer(&mut mock, Method::Get, "https://buzzheavier.com/api/account", 200, r#"{"rootDirectoryId":"ROOT"}"#);
    answer(&mut mock, Method::Post, "https://buzzheavier.com/api/fs/ROOT", 200, r#"{"id":"MAIN"}"#);
    answer(&mut mock, Method::Post, "https://buzzheavier.com/api/fs/MAIN", 200, r#"{"id":"MAIN"}"#);
    answer(&mut mock, Method::Put, "https://w.buzzheavier.com/MAIN/a.bin", 200, r#""FILEID""#);
    answer(&mut mock, Method::Put, "https://w.buzzheavier.com/MAIN/b.bin", 200, r#""FILEID""#);

    let uploaded = mock
        .upload(&["Show/a.bin", "Show/s/b.bin"], "Show", Some(r#"{"BUZZHEAVIER_TOKEN":"T"}"#))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(uploaded.links[0].url, "https://buzzheavier.com/MAIN");
    assert_eq!(uploaded.links[0].name, "Show");
    assert_eq!(
        mock.fakes.requests,
        [
            "METHOD::GET HTTPS://BUZZHEAVIER.COM/API/ACCOUNT",
            "METHOD::GET HTTPS://BUZZHEAVIER.COM/API/ACCOUNT",
            "METHOD::POST HTTPS://BUZZHEAVIER.COM/API/FS/ROOT",
            "METHOD::POST HTTPS://BUZZHEAVIER.COM/API/FS/MAIN",
            "METHOD::PUT HTTPS://W.BUZZHEAVIER.COM/MAIN/A.BIN",
            "METHOD::PUT HTTPS://W.BUZZHEAVIER.COM/MAIN/B.BIN",
        ]
    );
}

#[tokio::test]
async fn a_bad_key_or_no_token_fails_with_wzmlx_texts() {
    let mut mock = load();
    std::fs::write(mock.fakes.task_folder.join("a.bin"), b"x").unwrap();
    answer(&mut mock, Method::Get, "https://buzzheavier.com/api/account", 401, "denied");

    let error = mock.upload(&["a.bin"], "a.bin", Some(r#"{"BUZZHEAVIER_TOKEN":"BAD"}"#)).await.unwrap().unwrap_err();
    assert_eq!(error.detail, "Invalid BuzzHeavier API Key, please check your token!");
    let error = mock.upload(&["a.bin"], "a.bin", None).await.unwrap().unwrap_err();
    assert_eq!(
        error.detail,
        "BuzzHeavier API token not configured! Please set your BuzzHeavier token in user settings or configure a global token."
    );
}

#[tokio::test]
async fn a_failing_folder_creation_never_shows_the_token() {
    let mut mock = load();
    std::fs::create_dir_all(mock.fakes.task_folder.join("Show")).unwrap();
    std::fs::write(mock.fakes.task_folder.join("Show/a.bin"), b"x").unwrap();
    answer(&mut mock, Method::Get, "https://buzzheavier.com/api/account", 200, r#"{"rootDirectoryId":"ROOT"}"#);
    answer(&mut mock, Method::Post, "https://buzzheavier.com/api/fs/ROOT", 500, r#"{"detail":"bad key SECRETKEY123"}"#);

    let error = mock
        .upload(&["Show/a.bin"], "Show", Some(r#"{"BUZZHEAVIER_TOKEN":"SECRETKEY123"}"#))
        .await
        .unwrap()
        .unwrap_err();
    assert!(
        error.detail.contains("Create Folder Failed") && !error.detail.contains("SECRETKEY123"),
        "{}",
        error.detail
    );
    assert!(mock.fakes.logs.iter().all(|(_, line)| !line.contains("SECRETKEY123")));
    assert!(mock.fakes.requests.iter().all(|request| !request.contains("SECRETKEY123")));
}

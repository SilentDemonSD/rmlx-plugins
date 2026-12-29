//! Runs the built plugin on the mock host: a file uploads with or without a key, a folder needs one and becomes a
//! list, and no error shows the key.

#![allow(clippy::unwrap_used, reason = "the helpers load the plugin for tests")]

use std::path::Path;

use rmlx_plugin_template::http::Method;
use rmlx_plugin_template::{Answer, Mock, build};

fn load() -> Mock {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let wasm = build(&dir.join("../../Cargo.toml"), "pixeldrain").unwrap();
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
async fn a_file_uploads_anonymously_and_with_a_key() {
    let mut mock = load();
    std::fs::write(mock.fakes.task_folder.join("a b.bin"), b"data!").unwrap();
    answer(&mut mock, Method::Put, "https://pixeldrain.com/api/file/a.b.bin", 200, r#"{"success":true,"id":"F1"}"#);

    let uploaded = mock.upload(&["a b.bin"], "a b.bin", None).await.unwrap().unwrap();
    assert_eq!(uploaded.links[0].url, "https://pixeldrain.com/u/F1");
    assert_eq!(uploaded.links[0].name, "a b.bin");
    assert_eq!(uploaded.links[0].size, Some(5));
    assert_eq!(mock.fakes.requests, ["METHOD::PUT HTTPS://PIXELDRAIN.COM/API/FILE/A.B.BIN"]);
    assert_eq!(mock.fakes.progress, [(0, Some(5)), (5, Some(5))]);

    let with_key = mock.upload(&["a b.bin"], "a b.bin", Some(r#"{"PIXELDRAIN_KEY":"K"}"#)).await.unwrap().unwrap();
    assert_eq!(with_key.links[0].url, "https://pixeldrain.com/u/F1");
}

#[tokio::test]
async fn a_folder_without_a_key_fails() {
    let mut mock = load();
    std::fs::create_dir_all(mock.fakes.task_folder.join("MyFolder")).unwrap();
    std::fs::write(mock.fakes.task_folder.join("MyFolder/a.bin"), b"x").unwrap();

    let error = mock.upload(&["MyFolder/a.bin"], "MyFolder", None).await.unwrap().unwrap_err();
    assert_eq!(error.detail, "PixelDrain API Key is required for folder (List) uploads.");
}

#[tokio::test]
async fn a_folder_with_a_key_uploads_every_file_then_creates_the_list() {
    let mut mock = load();
    std::fs::create_dir_all(mock.fakes.task_folder.join("MyFolder/sub")).unwrap();
    std::fs::write(mock.fakes.task_folder.join("MyFolder/a b.bin"), b"abc").unwrap();
    std::fs::write(mock.fakes.task_folder.join("MyFolder/sub/c.bin"), b"de").unwrap();
    answer(&mut mock, Method::Put, "https://pixeldrain.com/api/file/a.b.bin", 201, r#"{"success":true,"id":"FA"}"#);
    answer(&mut mock, Method::Put, "https://pixeldrain.com/api/file/c.bin", 201, r#"{"id":"FC"}"#);
    answer(&mut mock, Method::Post, "https://pixeldrain.com/api/list", 200, r#"{"success":true,"id":"L1"}"#);

    let uploaded = mock
        .upload(&["MyFolder/a b.bin", "MyFolder/sub/c.bin"], "MyFolder", Some(r#"{"PIXELDRAIN_KEY":"K"}"#))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(uploaded.links[0].url, "https://pixeldrain.com/l/L1");
    assert_eq!(uploaded.links[0].name, "MyFolder");
    assert_eq!(
        mock.fakes.requests,
        [
            "METHOD::PUT HTTPS://PIXELDRAIN.COM/API/FILE/A.B.BIN",
            "METHOD::PUT HTTPS://PIXELDRAIN.COM/API/FILE/C.BIN",
            "METHOD::POST HTTPS://PIXELDRAIN.COM/API/LIST",
        ]
    );
}

#[tokio::test]
async fn a_failing_list_never_shows_the_key() {
    let mut mock = load();
    std::fs::create_dir_all(mock.fakes.task_folder.join("MyFolder")).unwrap();
    std::fs::write(mock.fakes.task_folder.join("MyFolder/a.bin"), b"x").unwrap();
    answer(&mut mock, Method::Put, "https://pixeldrain.com/api/file/a.bin", 200, r#"{"success":true,"id":"FA"}"#);
    answer(&mut mock, Method::Post, "https://pixeldrain.com/api/list", 403, r#"{"message":"bad key SECRETKEY123"}"#);

    let error = mock
        .upload(&["MyFolder/a.bin"], "MyFolder", Some(r#"{"PIXELDRAIN_KEY":"SECRETKEY123"}"#))
        .await
        .unwrap()
        .unwrap_err();
    assert!(
        error.detail.contains("List Creation Failed") && !error.detail.contains("SECRETKEY123"),
        "{}",
        error.detail
    );
    assert!(mock.fakes.logs.iter().all(|(_, line)| !line.contains("SECRETKEY123")));
    assert!(mock.fakes.requests.iter().all(|request| !request.contains("SECRETKEY123")));
}

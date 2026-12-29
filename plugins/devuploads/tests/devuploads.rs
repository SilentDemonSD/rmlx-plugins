//! Runs the built plugin on the mock host: a folder's links land on a Telegraph page, a missing key or refused server
//! fails clearly, and the key never reaches an error or the log.

#![allow(clippy::unwrap_used, reason = "the helpers load the plugin for tests")]

use std::path::Path;

use rmlx_plugin_template::http::Method;
use rmlx_plugin_template::{Answer, Mock, build};

fn load() -> Mock {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let wasm = build(&dir.join("../../Cargo.toml"), "devuploads").unwrap();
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
async fn a_folder_uploads_every_file_and_collects_the_links_on_a_telegraph_page() {
    let mut mock = load();
    for name in ["MyFolder/a.bin", "MyFolder/b.bin", "MyFolder/c.bin"] {
        let path = mock.fakes.task_folder.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"x").unwrap();
    }
    answer(
        &mut mock,
        Method::Get,
        "https://devuploads.com/api/upload/server?key=DEVKEY9",
        200,
        r#"{"status":200,"sess_id":"S","result":"https://s1.devuploads.com/upload"}"#,
    );
    answer(&mut mock, Method::Post, "https://s1.devuploads.com/upload", 200, r#"{"file_code":"abc"}"#);
    answer(
        &mut mock,
        Method::Post,
        "https://api.telegra.ph/createAccount",
        200,
        r#"{"ok":true,"result":{"access_token":"tok"}}"#,
    );
    answer(
        &mut mock,
        Method::Post,
        "https://api.telegra.ph/createPage",
        200,
        r#"{"ok":true,"result":{"path":"Page-12-01"}}"#,
    );

    let uploaded = mock
        .upload(
            &["MyFolder/a.bin", "MyFolder/b.bin", "MyFolder/c.bin"],
            "MyFolder",
            Some(r#"{"DEVUPLOADS_KEY":"DEVKEY9"}"#),
        )
        .await
        .unwrap()
        .unwrap();
    assert_eq!(uploaded.links[0].url, "https://telegra.ph/Page-12-01");
    assert_eq!(uploaded.links[0].name, "MyFolder");
    assert_eq!(
        mock.fakes.requests.iter().filter(|request| request.ends_with("POST HTTPS://S1.DEVUPLOADS.COM/UPLOAD")).count(),
        3
    );
}

#[tokio::test]
async fn a_missing_key_or_a_refused_server_fails_with_wzml_xs_messages() {
    let mut mock = load();
    std::fs::write(mock.fakes.task_folder.join("a.bin"), b"x").unwrap();

    let error = mock.upload(&["a.bin"], "a.bin", None).await.unwrap().unwrap_err();
    assert_eq!(error.detail, "DevUploads API Key not configured! Please set DEVUPLOADS_KEY.");

    answer(&mut mock, Method::Get, "https://devuploads.com/api/upload/server?key=DEVKEY9", 200, r#"{"status":403}"#);
    let error = mock.upload(&["a.bin"], "a.bin", Some(r#"{"DEVUPLOADS_KEY":"DEVKEY9"}"#)).await.unwrap().unwrap_err();
    assert_eq!(error.detail, "Invalid DevUploads API Key or failed to get upload server!");
}

#[tokio::test]
async fn the_key_never_reaches_an_error_or_a_log_line() {
    let mut mock = load();
    std::fs::write(mock.fakes.task_folder.join("a.bin"), b"x").unwrap();
    let key = r#"{"DEVUPLOADS_KEY":"SECRETKEY123"}"#;
    answer(
        &mut mock,
        Method::Get,
        "https://devuploads.com/api/upload/server?key=SECRETKEY123",
        500,
        r#"{"status":500,"message":"bad key SECRETKEY123"}"#,
    );

    let error = mock.upload(&["a.bin"], "a.bin", Some(key)).await.unwrap().unwrap_err();
    assert!(!error.detail.contains("SECRETKEY123"), "{}", error.detail);
    assert!(mock.fakes.logs.iter().all(|(_, line)| !line.contains("SECRETKEY123")));

    let mut mock = load();
    std::fs::write(mock.fakes.task_folder.join("a.bin"), b"x").unwrap();
    let error = mock.upload(&["a.bin"], "a.bin", Some(key)).await.unwrap().unwrap_err();
    assert!(error.detail.contains("no answer recorded"), "{}", error.detail);
    assert!(!error.detail.contains("SECRETKEY123"));
    assert!(mock.fakes.logs.iter().all(|(_, line)| !line.contains("SECRETKEY123")));
}

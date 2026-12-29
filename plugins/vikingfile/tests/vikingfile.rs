//! Runs the built plugin on the mock host: a folder's links land on a Telegraph page, a single file gives its own
//! link, and no error shows the account hash.

#![allow(clippy::unwrap_used, reason = "the helpers load the plugin for tests")]

use std::path::Path;

use rmlx_plugin_template::http::Method;
use rmlx_plugin_template::{Answer, Mock, build};

fn load() -> Mock {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let wasm = build(&dir.join("../../Cargo.toml"), "vikingfile").unwrap();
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
async fn a_folder_uploads_each_file_and_collects_the_links_on_a_telegraph_page() {
    let mut mock = load();
    std::fs::create_dir_all(mock.fakes.task_folder.join("Show/s")).unwrap();
    std::fs::write(mock.fakes.task_folder.join("Show/a.bin"), b"x").unwrap();
    std::fs::write(mock.fakes.task_folder.join("Show/s/b.bin"), b"y").unwrap();
    answer(
        &mut mock,
        Method::Get,
        "https://vikingfile.com/api/get-server",
        200,
        r#"{"server":"https://u1.vikingfile.com/up"}"#,
    );
    answer(&mut mock, Method::Post, "https://u1.vikingfile.com/up", 200, r#"{"url":"https://vikingfile.com/f/x"}"#);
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
        r#"{"ok":true,"result":{"path":"Page-1"}}"#,
    );

    let uploaded = mock
        .upload(&["Show/a.bin", "Show/s/b.bin"], "Show", Some(r#"{"VIKINGFILE_HASH":"H","VIKINGFILE_FOLDER":"Mine"}"#))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(uploaded.links[0].url, "https://telegra.ph/Page-1");
    assert_eq!(uploaded.links[0].name, "Show");
    assert_eq!(
        mock.fakes.requests,
        [
            "METHOD::GET HTTPS://VIKINGFILE.COM/API/GET-SERVER",
            "METHOD::POST HTTPS://U1.VIKINGFILE.COM/UP",
            "METHOD::POST HTTPS://U1.VIKINGFILE.COM/UP",
            "METHOD::POST HTTPS://API.TELEGRA.PH/CREATEACCOUNT",
            "METHOD::POST HTTPS://API.TELEGRA.PH/CREATEPAGE",
        ]
    );
}

#[tokio::test]
async fn a_single_file_gives_its_url_directly_and_anonymous_uploads_work() {
    let mut mock = load();
    std::fs::write(mock.fakes.task_folder.join("a.bin"), b"x").unwrap();
    answer(
        &mut mock,
        Method::Get,
        "https://vikingfile.com/api/get-server",
        200,
        r#"{"server":"https://u1.vikingfile.com/up"}"#,
    );
    answer(&mut mock, Method::Post, "https://u1.vikingfile.com/up", 200, r#"{"url":"https://vikingfile.com/f/y"}"#);

    let uploaded = mock
        .upload(&["a.bin"], "a.bin", Some(r#"{"VIKINGFILE_HASH":"H","VIKINGFILE_FOLDER":"Mine"}"#))
        .await
        .unwrap()
        .unwrap();
    assert_eq!(uploaded.links[0].url, "https://vikingfile.com/f/y");
    assert_eq!(uploaded.links[0].name, "a.bin");

    let anonymous = mock.upload(&["a.bin"], "a.bin", None).await.unwrap().unwrap();
    assert_eq!(anonymous.links[0].url, "https://vikingfile.com/f/y");
}

#[tokio::test]
async fn an_answer_without_a_url_fails_and_never_shows_the_hash() {
    let mut mock = load();
    std::fs::write(mock.fakes.task_folder.join("a.bin"), b"x").unwrap();
    answer(
        &mut mock,
        Method::Get,
        "https://vikingfile.com/api/get-server",
        200,
        r#"{"server":"https://u1.vikingfile.com/up"}"#,
    );
    answer(&mut mock, Method::Post, "https://u1.vikingfile.com/up", 200, r#"{"error":"bad user SECRETKEY123"}"#);

    let error =
        mock.upload(&["a.bin"], "a.bin", Some(r#"{"VIKINGFILE_HASH":"SECRETKEY123"}"#)).await.unwrap().unwrap_err();
    assert!(error.detail.contains("Upload failed:"), "{}", error.detail);
    assert!(!error.detail.contains("SECRETKEY123"), "{}", error.detail);
    assert!(mock.fakes.logs.iter().all(|(_, line)| !line.contains("SECRETKEY123")));
}

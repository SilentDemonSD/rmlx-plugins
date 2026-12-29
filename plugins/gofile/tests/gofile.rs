//! Runs the built plugin on the mock host: a folder is made public and filled in order, a missing token fails first,
//! and no error shows the token.

#![allow(clippy::unwrap_used, reason = "the helpers load the plugin for tests")]

use std::path::Path;

use rmlx_plugin_template::http::Method;
use rmlx_plugin_template::{Answer, Mock, build};

fn load() -> Mock {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let wasm = build(&dir.join("../../Cargo.toml"), "gofile").unwrap();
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
async fn a_folder_is_created_public_and_filled_in_path_order() {
    let mut mock = load();
    std::fs::create_dir_all(mock.fakes.task_folder.join("Show/s")).unwrap();
    std::fs::write(mock.fakes.task_folder.join("Show/a.bin"), b"abc").unwrap();
    std::fs::write(mock.fakes.task_folder.join("Show/s/b.bin"), b"de").unwrap();
    answer(
        &mut mock,
        Method::Get,
        "https://api.gofile.io/accounts/website",
        200,
        r#"{"status":"ok","data":{"rootFolder":"R"}}"#,
    );
    answer(
        &mut mock,
        Method::Post,
        "https://api.gofile.io/contents/createfolder",
        200,
        r#"{"status":"ok","data":{"id":"F","code":"CODE"}}"#,
    );
    answer(&mut mock, Method::Put, "https://api.gofile.io/contents/F/update", 200, r#"{"status":"ok","data":{}}"#);
    answer(
        &mut mock,
        Method::Get,
        "https://api.gofile.io/servers",
        200,
        r#"{"status":"ok","data":{"servers":[{"name":"store1"}]}}"#,
    );
    answer(
        &mut mock,
        Method::Post,
        "https://store1.gofile.io/uploadfile",
        200,
        r#"{"status":"ok","data":{"downloadPage":"https://gofile.io/d/x"}}"#,
    );

    let uploaded =
        mock.upload(&["Show/a.bin", "Show/s/b.bin"], "Show", Some(r#"{"GOFILE_TOKEN":"T"}"#)).await.unwrap().unwrap();
    assert_eq!(uploaded.links[0].url, "https://gofile.io/d/CODE");
    assert_eq!(uploaded.links[0].name, "Show");
    assert_eq!(uploaded.links[0].size, None);
    assert_eq!(
        mock.fakes.requests,
        [
            "METHOD::GET HTTPS://API.GOFILE.IO/ACCOUNTS/WEBSITE",
            "METHOD::POST HTTPS://API.GOFILE.IO/CONTENTS/CREATEFOLDER",
            "METHOD::PUT HTTPS://API.GOFILE.IO/CONTENTS/F/UPDATE",
            "METHOD::GET HTTPS://API.GOFILE.IO/SERVERS",
            "METHOD::POST HTTPS://STORE1.GOFILE.IO/UPLOADFILE",
            "METHOD::POST HTTPS://API.GOFILE.IO/CONTENTS/CREATEFOLDER",
            "METHOD::PUT HTTPS://API.GOFILE.IO/CONTENTS/F/UPDATE",
            "METHOD::GET HTTPS://API.GOFILE.IO/SERVERS",
            "METHOD::POST HTTPS://STORE1.GOFILE.IO/UPLOADFILE",
        ]
    );
}

#[tokio::test]
async fn without_a_token_it_fails_first() {
    let mut mock = load();
    std::fs::write(mock.fakes.task_folder.join("a.bin"), b"x").unwrap();

    let error = mock.upload(&["a.bin"], "a.bin", None).await.unwrap().unwrap_err();
    assert_eq!(
        error.detail,
        "GoFile API token not configured! Please set your GoFile token in user settings or configure a global token."
    );
    assert!(mock.fakes.requests.is_empty());
}

#[tokio::test]
async fn an_account_error_never_shows_the_token() {
    let mut mock = load();
    std::fs::write(mock.fakes.task_folder.join("a.bin"), b"x").unwrap();
    answer(&mut mock, Method::Get, "https://api.gofile.io/accounts/website", 401, "invalid token SECRETKEY123");

    let error =
        mock.upload(&["a.bin"], "a.bin", Some(r#"{"GOFILE_TOKEN":"SECRETKEY123"}"#)).await.unwrap().unwrap_err();
    assert!(
        error.detail.starts_with("GoFile Account Error:") && !error.detail.contains("SECRETKEY123"),
        "{}",
        error.detail
    );
    assert!(mock.fakes.logs.iter().all(|(_, line)| !line.contains("SECRETKEY123")));
}

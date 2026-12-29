//! Runs the built plugin on the mock host: a folder's videos land in a new folder and on a Telegraph page, other files
//! are left out, and the login and key never reach an error or the log.

#![allow(clippy::unwrap_used, reason = "the helpers load the plugin for tests")]

use std::path::Path;

use rmlx_plugin_template::http::Method;
use rmlx_plugin_template::manifest::Value;
use rmlx_plugin_template::{Answer, Mock, build};

const API: &str = "https://api.streamtape.com/file";
const KEYS: &str = r#"{"STREAMTAPE_LOGIN":"LOGIN77","STREAMTAPE_KEY":"KEY99"}"#;

fn load(files: &[&str]) -> Mock {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let wasm = build(&dir.join("../../Cargo.toml"), "streamtape").unwrap();
    let mock = Mock::load(&wasm, &std::fs::read_to_string(dir.join("plugin.toml")).unwrap()).unwrap();
    for name in files {
        let path = mock.fakes.task_folder.join(name);
        std::fs::create_dir_all(path.parent().unwrap()).unwrap();
        std::fs::write(path, b"x").unwrap();
    }
    mock
}

fn answer(mock: &mut Mock, method: Method, url: &str, status: u16, body: &str) {
    let body = body.as_bytes().to_vec();
    mock.fakes.answers.push(Answer { method, url: url.into(), status, headers: Vec::new(), body });
}

fn api(path: &str) -> String {
    let (method, rest) = path.split_once('?').map_or((path, String::new()), |(m, q)| (m, format!("&{q}")));
    format!("{API}/{method}?login=LOGIN77&key=KEY99{rest}")
}

#[tokio::test]
async fn a_folders_videos_go_to_a_new_folder_and_a_telegraph_page() {
    let files = ["Show/a.mkv", "Show/b.MP4", "Show/notes.txt"];
    let mut mock = load(&files);
    let root = r#"{"status":200,"msg":"OK","result":{"folders":[{"id":"X","name":"Show"}],"files":[]}}"#;
    answer(&mut mock, Method::Get, &api("listfolder"), 200, root);
    let made = r#"{"status":200,"msg":"OK","result":{"folderid":"F1"}}"#;
    answer(&mut mock, Method::Get, &api("createfolder?name=1+Show"), 200, made);
    let server = r#"{"status":200,"msg":"OK","result":{"url":"https://7.tapecontent.net/upload/T"}}"#;
    answer(&mut mock, Method::Get, &api("ul?folder=F1"), 200, server);
    answer(&mut mock, Method::Post, "https://7.tapecontent.net/upload/T", 200, "OK");
    let listed = r#"{"status":200,"msg":"OK","result":{"folders":[],"files":[
        {"name":"b.MP4","linkid":"bbb"},{"name":"a.mkv","linkid":"aaa"}]}}"#;
    answer(&mut mock, Method::Get, &api("listfolder?folder=F1"), 200, listed);
    let account = r#"{"ok":true,"result":{"access_token":"tok"}}"#;
    answer(&mut mock, Method::Post, "https://api.telegra.ph/createAccount", 200, account);
    let page = r#"{"ok":true,"result":{"path":"Page-12-01"}}"#;
    answer(&mut mock, Method::Post, "https://api.telegra.ph/createPage", 200, page);

    let uploaded = mock.upload(&files, "Show", Some(KEYS)).await.unwrap().unwrap();
    assert_eq!(uploaded.links[0].url, "https://telegra.ph/Page-12-01");
    let sent = mock.fakes.requests.iter().filter(|r| r.ends_with("POST HTTPS://7.TAPECONTENT.NET/UPLOAD/T")).count();
    assert_eq!(sent, 2);
    assert!(mock.fakes.logs.iter().any(|(_, line)| line.contains("notes.txt")));
}

#[tokio::test]
async fn one_video_gives_its_link_with_the_plugins_own_settings() {
    let mut mock = load(&["a.mkv"]);
    assert_eq!(
        mock.upload(&["a.mkv"], "a.mkv", None).await.unwrap().unwrap_err().detail,
        "Streamtape login and key not configured!"
    );
    mock.fakes.settings.insert("login".into(), Value::Text("LOGIN77".into()));
    mock.fakes.settings.insert("key".into(), Value::Text("KEY99".into()));
    let root = r#"{"status":200,"result":{"folders":[],"files":[]}}"#;
    answer(&mut mock, Method::Get, &api("listfolder"), 200, root);
    answer(&mut mock, Method::Get, &api("createfolder?name=a"), 200, r#"{"status":200,"result":{"folderid":"F1"}}"#);
    let server = r#"{"status":200,"result":{"url":"https://tapecontent.net/upload/T"}}"#;
    answer(&mut mock, Method::Get, &api("ul?folder=F1"), 200, server);
    answer(&mut mock, Method::Post, "https://tapecontent.net/upload/T", 200, "OK");
    let listed = r#"{"status":200,"result":{"folders":[],"files":[{"name":"a","linkid":"aaa"}]}}"#;
    answer(&mut mock, Method::Get, &api("listfolder?folder=F1"), 200, listed);

    let uploaded = mock.upload(&["a.mkv"], "a.mkv", None).await.unwrap().unwrap();
    assert_eq!(uploaded.links[0].url, "https://streamtape.com/v/aaa");
    mock.check_uploader(&["a.mkv"], Some(KEYS)).await.unwrap();
}

#[tokio::test]
async fn no_video_or_a_refused_key_fails_and_shows_no_secret() {
    let mut mock = load(&["a.mkv", "notes.txt"]);
    let error = mock.upload(&["notes.txt"], "notes.txt", Some(KEYS)).await.unwrap().unwrap_err();
    assert_eq!(error.detail, "Streamtape takes only video files");
    assert!(mock.fakes.requests.is_empty());

    let refused = r#"{"status":403,"msg":"Authentication failed for LOGIN77 KEY99","result":null}"#;
    answer(&mut mock, Method::Get, &api("listfolder"), 200, refused);
    let error = mock.upload(&["a.mkv"], "a.mkv", Some(KEYS)).await.unwrap().unwrap_err();
    assert_eq!(error.detail, "Streamtape: Authentication failed for … …");
    mock.fakes.answers.clear();
    let error = mock.upload(&["a.mkv"], "a.mkv", Some(KEYS)).await.unwrap().unwrap_err();
    let shown = |text: &str| text.contains("LOGIN77") || text.contains("KEY99");
    assert!(!shown(&error.detail) && !mock.fakes.logs.iter().any(|(_, line)| shown(line)), "{}", error.detail);
}

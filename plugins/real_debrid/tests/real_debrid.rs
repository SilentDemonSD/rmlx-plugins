//! Runs the built plugin on the mock host: a link unlocks, a bad token says so, a cached torrent gives its files with
//! their folders, and one that isn't cached comes back as it was and leaves the account.

#![allow(clippy::unwrap_used, clippy::panic, reason = "the helpers load the plugin for tests")]

use std::path::Path;

use rmlx_plugin_template::http::Method;
use rmlx_plugin_template::manifest::Value;
use rmlx_plugin_template::types::{Resolved, Source};
use rmlx_plugin_template::{Answer, Mock, build};

const API: &str = "https://api.real-debrid.com/rest/1.0";

fn load() -> Mock {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let wasm = build(&dir.join("../../Cargo.toml"), "real_debrid").unwrap();
    Mock::load(&wasm, &std::fs::read_to_string(dir.join("plugin.toml")).unwrap()).unwrap()
}

fn answer(mock: &mut Mock, method: Method, path: &str, status: u16, body: &str) {
    let (url, body) = (format!("{API}/{path}"), body.as_bytes().to_vec());
    mock.fakes.answers.push(Answer { method, url, status, headers: Vec::new(), body });
}

fn asked(mock: &Mock, request: &str) -> bool {
    mock.fakes.requests.iter().any(|r| r.ends_with(&request.to_uppercase()))
}

#[tokio::test]
async fn a_link_unlocks_after_debrid_link_and_a_bad_token_says_so() {
    let mut mock = load();
    let link = Source::Url("https://rapidgator.net/file/x".into());
    assert_eq!(mock.accepts(&link).await.unwrap(), None);
    mock.fakes.settings.insert("api_key".into(), Value::Text("SECRETTOKEN".into()));
    assert_eq!(mock.accepts(&link).await.unwrap(), Some(15));

    answer(&mut mock, Method::Post, "unrestrict/link", 401, r#"{"error":"bad_token","error_code":8}"#);
    let error = mock.resolve(&link).await.unwrap().unwrap_err();
    assert_eq!(error.detail, "ERROR: Real-Debrid: REAL_DEBRID_API is invalid or expired");

    mock.fakes.answers.clear();
    answer(&mut mock, Method::Post, "unrestrict/link", 503, r#"{"error":"hoster_unavailable","error_code":19}"#);
    assert_eq!(mock.resolve(&link).await.unwrap().unwrap_err().detail, "ERROR: Real-Debrid: hoster unavailable");

    mock.fakes.answers.clear();
    let unlocked =
        r#"{"id":"A","filename":"x.zip","filesize":5,"download":"https://1.download.real-debrid.com/x.zip"}"#;
    answer(&mut mock, Method::Post, "unrestrict/link", 200, unlocked);
    let Resolved::Direct(files) = mock.resolve(&link).await.unwrap().unwrap().resolved else { panic!("not direct") };
    assert_eq!(files[0].url, "https://1.download.real-debrid.com/x.zip");
    assert_eq!((files[0].name.as_deref(), files[0].size), (Some("x.zip"), Some(5)));
    assert!(mock.fakes.requests.iter().all(|request| !request.contains("SECRETTOKEN")));
    mock.check_resolver(&link).await.unwrap();
}

#[tokio::test]
async fn a_cached_magnet_gives_its_files_and_is_deleted_on_release() {
    let mut mock = load();
    mock.fakes.settings.insert("api_key".into(), Value::Text("K".into()));
    answer(&mut mock, Method::Post, "torrents/addMagnet", 201, r#"{"id":"T1","uri":"u"}"#);
    let info = r#"{"id":"T1","original_filename":"Show","status":"downloaded","files":[
        {"id":1,"path":"/a.mkv","bytes":5,"selected":1},{"id":2,"path":"/skip.txt","bytes":1,"selected":0},
        {"id":3,"path":"/Extras/b.mkv","bytes":5,"selected":1}],
        "links":["https://real-debrid.com/d/1","https://real-debrid.com/d/2"]}"#;
    answer(&mut mock, Method::Get, "torrents/info/T1", 200, info);
    let unlocked = r#"{"filename":"f.mkv","filesize":5,"download":"https://1.download.real-debrid.com/f"}"#;
    answer(&mut mock, Method::Post, "unrestrict/link", 200, unlocked);
    answer(&mut mock, Method::Delete, "torrents/delete/T1", 204, "");

    let magnet = Source::Magnet("magnet:?xt=urn:btih:ABC".into());
    let resolution = mock.resolve(&magnet).await.unwrap().unwrap();
    let Resolved::Direct(files) = resolution.resolved else { panic!("not direct") };
    assert_eq!(files.iter().map(|f| f.path.as_deref()).collect::<Vec<_>>(), [Some("Show"), Some("Show/Extras")]);
    assert!(!asked(&mock, &format!("DELETE {API}/torrents/delete/T1")));
    mock.release(&resolution.release.unwrap()).await.unwrap();
    assert!(asked(&mock, &format!("DELETE {API}/torrents/delete/T1")));
}

#[tokio::test]
async fn a_torrent_that_is_not_cached_comes_back_and_leaves_the_account() {
    let mut mock = load();
    mock.fakes.settings.insert("api_key".into(), Value::Text("K".into()));
    answer(&mut mock, Method::Put, "torrents/addTorrent", 201, r#"{"id":"T2","uri":"u"}"#);
    answer(&mut mock, Method::Get, "torrents/info/T2", 200, r#"{"id":"T2","status":"waiting_files_selection"}"#);
    answer(&mut mock, Method::Post, "torrents/selectFiles/T2", 204, "");
    answer(&mut mock, Method::Delete, "torrents/delete/T2", 204, "");

    let resolution = mock.resolve(&Source::Torrent(b"d4:infoe".to_vec())).await.unwrap().unwrap();
    assert!(matches!(resolution.resolved, Resolved::Torrent(bytes) if bytes == b"d4:infoe"));
    assert_eq!(resolution.release, None);
    let select = format!("POST {API}/torrents/selectFiles/T2").to_uppercase();
    assert_eq!(mock.fakes.requests.iter().filter(|request| request.ends_with(&select)).count(), 1);
    assert!(asked(&mock, &format!("DELETE {API}/torrents/delete/T2")));
}

//! Runs the built plugin on the mock host: a link unlocks, a bad key says so, and a magnet with no seeders times out
//! and is deleted.

use std::path::Path;

use rmlx_plugin_template::http::Method;
use rmlx_plugin_template::manifest::Value;
use rmlx_plugin_template::types::{Resolved, Source};
use rmlx_plugin_template::{Answer, Mock, build};

fn answer(mock: &mut Mock, method: Method, url: &str, body: &str) {
    let body = body.as_bytes().to_vec();
    mock.fakes.answers.push(Answer { method, url: url.into(), status: 200, headers: Vec::new(), body });
}

#[tokio::test]
async fn a_link_unlocks_a_bad_key_says_so_and_a_seedless_magnet_times_out_and_is_deleted() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let wasm = build(&dir.join("../../Cargo.toml"), "alldebrid").unwrap();
    let mut mock = Mock::load(&wasm, &std::fs::read_to_string(dir.join("plugin.toml")).unwrap()).unwrap();
    let error = |r: Result<_, rmlx_plugin_template::types::Error>| r.map(drop).unwrap_err().detail;

    let link = Source::Url("https://rapidgator.net/file/x".into());
    let unlock =
        "https://api.alldebrid.com/v4/link/unlock?agent=wzmlx&apikey={}&link=https%3A%2F%2Frapidgator.net%2Ffile%2Fx";
    let bad = r#"{"status":"error","error":{"code":"AUTH_BAD_APIKEY","message":"The auth apikey is invalid"}}"#;
    answer(&mut mock, Method::Get, &unlock.replace("{}", "BAD"), bad);
    answer(
        &mut mock,
        Method::Get,
        &unlock.replace("{}", "K"),
        r#"{"status":"success","data":{"link":"https://d.alldebrid.com/f"}}"#,
    );
    mock.fakes.settings.insert("api_key".into(), Value::Text("BAD".into()));
    assert_eq!(
        error(mock.resolve(&link).await.unwrap()),
        "ERROR: AllDebrid: ALLDEBRID_API_KEY is invalid (AUTH_BAD_APIKEY) for https://rapidgator.net/file/x"
    );
    mock.fakes.settings.insert("api_key".into(), Value::Text("K".into()));
    let Resolved::Direct(files) = mock.resolve(&link).await.unwrap().unwrap().resolved else { panic!("not direct") };
    assert_eq!(files[0].url, "https://d.alldebrid.com/f");

    mock.fakes.settings.insert("no_seed_timeout".into(), Value::Integer(1));
    let ok = |data: &str| format!(r#"{{"status":"success","data":{data}}}"#);
    let api = |path: &str| format!("https://api.alldebrid.com/{path}?agent=wzmlx&apikey=K");
    answer(&mut mock, Method::Post, &api("v4/magnet/upload"), &ok(r#"{"magnets":[{"id":7,"name":"Show"}]}"#));
    let stalled = r#"{"magnets":{"statusCode":1,"seeders":0,"downloaded":0,"size":100}}"#;
    answer(&mut mock, Method::Post, &api("v4.1/magnet/status"), &ok(stalled));
    answer(&mut mock, Method::Post, &api("v4/magnet/delete"), &ok("{}"));
    let magnet = Source::Magnet("magnet:?xt=urn:btih:ABC&dn=Show".into());
    assert_eq!(error(mock.resolve(&magnet).await.unwrap()), "ERROR: AllDebrid no-seed timeout after 1s");
    let last = mock.fakes.requests.last().unwrap();
    assert!(last.ends_with(&format!("POST {}", api("v4/magnet/delete")).to_uppercase()), "{last}");
}

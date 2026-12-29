//! Runs the built plugin on recorded pages: an ouo link resolves to its target, and other links are declined.

use std::path::Path;

use rmlx_plugin_template::http::Method;
use rmlx_plugin_template::types::{Resolved, Source};
use rmlx_plugin_template::{Answer, Mock, build};

fn answer(method: Method, url: &str, status: u16, headers: &[(&str, &str)], body: &str) -> Answer {
    let headers = headers.iter().map(|(k, v)| ((*k).into(), (*v).into())).collect();
    Answer { method, url: url.into(), status, headers, body: body.into() }
}

#[tokio::test]
async fn an_ouo_link_resolves_to_its_target() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let wasm = build(&dir.join("../../Cargo.toml"), "shortener_bypass").unwrap();
    let mut mock = Mock::load(&wasm, &std::fs::read_to_string(dir.join("plugin.toml")).unwrap()).unwrap();
    let cookie = [("set-cookie", "ouoio_session=s1; path=/; httponly")];
    mock.fakes.answers.extend([
        answer(
            Method::Get,
            "https://ouo.io/AbCd",
            200,
            &cookie,
            r#"<form><input type="hidden" name="_token" value="t1"></form>"#,
        ),
        answer(Method::Post, "https://ouo.io/go/AbCd", 200, &[], r#"<input value="t2" name="_token" type="hidden">"#),
        answer(
            Method::Post,
            "https://ouo.io/xreallcygo/AbCd",
            302,
            &[("location", "https://mediafire.test/file/x")],
            "",
        ),
    ]);

    let link = Source::Url("https://ouo.press/AbCd".into());
    assert!(mock.accepts(&Source::Url("https://bit.ly/AbCd".into())).await.unwrap().is_none());
    assert!(mock.accepts(&link).await.unwrap().is_some());
    let resolved = mock.resolve(&link).await.unwrap().unwrap().resolved;
    assert!(matches!(resolved, Resolved::Folder(links) if links == ["https://mediafire.test/file/x"]));
    assert_eq!(mock.fakes.requests.len(), 3);
    mock.check_resolver(&link).await.unwrap();
}

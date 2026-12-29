//! Runs the built plugin on the mock host: with a key it claims a link first and gives a list's files with their
//! folder.

use std::path::Path;

use rmlx_plugin_template::http::Method;
use rmlx_plugin_template::manifest::Value;
use rmlx_plugin_template::types::{Resolved, Source};
use rmlx_plugin_template::{Answer, Mock, build};

#[tokio::test]
async fn with_a_key_it_takes_a_link_first_and_gives_a_lists_files_with_their_folder() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let wasm = build(&dir.join("../../Cargo.toml"), "debrid_link").unwrap();
    let mut mock = Mock::load(&wasm, &std::fs::read_to_string(dir.join("plugin.toml")).unwrap()).unwrap();
    let link = Source::Url("https://rapidgator.net/folder/abc/Show/".into());
    assert_eq!(mock.accepts(&link).await.unwrap(), None);

    mock.fakes.settings.insert("api_key".into(), Value::Text("K".into()));
    assert!(mock.accepts(&link).await.unwrap().is_some_and(|priority| priority > 10));
    let list = r#"{"success":true,"value":[
        {"name":"a.mkv","downloadUrl":"https://dl.debrid.it/a","size":5},
        {"name":"old.mkv","downloadUrl":"https://dl.debrid.it/old","expired":true},
        {"name":"b.mkv","downloadUrl":"https://dl.debrid.it/b"}]}"#;
    let api = "https://debrid-link.com/api/v2/downloader/add?access_token=K";
    let body = list.as_bytes().to_vec();
    mock.fakes.answers.push(Answer { method: Method::Post, url: api.into(), status: 200, headers: vec![], body });

    let Resolved::Direct(files) = mock.resolve(&link).await.unwrap().unwrap().resolved else { panic!("not direct") };
    let got: Vec<_> = files.iter().map(|f| (f.path.as_deref(), f.name.as_deref(), f.url.as_str(), f.size)).collect();
    assert_eq!(
        got,
        [
            (Some("Show"), Some("a.mkv"), "https://dl.debrid.it/a", Some(5)),
            (Some("Show"), Some("b.mkv"), "https://dl.debrid.it/b", None),
        ]
    );
    mock.check_resolver(&link).await.unwrap();
}

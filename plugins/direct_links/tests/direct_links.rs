//! Runs the built plugin on recorded pages: passwords, forms, folders, cookie files, API keys and redirects each give
//! the right files, and a dead or unknown site gives the right message.

#![cfg(test)]

use std::path::Path;

use rmlx_plugin_template::http::Method;
use rmlx_plugin_template::types::{DirectFile, Resolved, Source};
use rmlx_plugin_template::{Answer, Mock, build};

const PASSWORD: &str = "\nThis link requires a password!\n- Insert :: after the link and write the password after \
                        the sign.\n\nExample: link::my password\n";

fn mock() -> Mock {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let wasm = build(&dir.join("../../Cargo.toml"), "direct_links").unwrap();
    Mock::load(&wasm, &std::fs::read_to_string(dir.join("plugin.toml")).unwrap()).unwrap()
}

fn answer(mock: &mut Mock, method: Method, url: &str, body: &str) {
    let body = body.as_bytes().to_vec();
    mock.fakes.answers.push(Answer { method, url: url.into(), status: 200, headers: Vec::new(), body });
}

async fn resolve(mock: &mut Mock, link: &str) -> Result<Vec<DirectFile>, String> {
    match mock.resolve(&Source::Url(link.into())).await.unwrap() {
        Ok(resolution) => match resolution.resolved {
            Resolved::Direct(files) => Ok(files),
            other => panic!("not direct: {other:?}"),
        },
        Err(error) => Err(error.detail),
    }
}

fn urls(files: &[DirectFile]) -> Vec<&str> {
    files.iter().map(|f| f.url.as_str()).collect()
}

#[tokio::test]
async fn a_locked_page_asks_for_the_password_and_gives_its_link_with_it() {
    let mut mock = mock();
    let page = "https://www.mediafire.com/file/abc/f.zip/file";
    answer(&mut mock, Method::Get, page, r#"<div class="passwordPrompt"><form method="post"></form></div>"#);
    let link = "https://download1234.mediafire.com/abc/def/f.zip";
    let unlocked = format!(r#"<a class="input popsok" aria-label="Download file" href="{link}" id="downloadButton">"#);
    answer(&mut mock, Method::Post, page, &unlocked);

    assert_eq!(resolve(&mut mock, &format!("{page}?dkey=x")).await.unwrap_err(), format!("ERROR: {PASSWORD}"));
    assert_eq!(urls(&resolve(&mut mock, &format!("{page}?dkey=x::pw")).await.unwrap()), [link]);
}

#[tokio::test]
async fn a_form_post_gives_the_link() {
    let mut mock = mock();
    let page = r#"<form id="dl-form" action="/download/abc" method='post'>
        <input type="hidden" id="dl-token" name="token" value="t&amp;k"></form>"#;
    answer(&mut mock, Method::Get, "https://krakenfiles.com/view/abc/file.html", page);
    let reply = r#"{"status":"ok","url":"https://s1.krakenfiles.com/f.zip"}"#;
    answer(&mut mock, Method::Post, "https://krakenfiles.com/download/abc", reply);

    let files = resolve(&mut mock, "https://krakenfiles.com/view/abc/file.html").await.unwrap();
    assert_eq!(urls(&files), ["https://s1.krakenfiles.com/f.zip"]);
    mock.check_resolver(&Source::Url("https://krakenfiles.com/view/abc/file.html".into())).await.unwrap();
}

#[tokio::test]
async fn a_folder_gives_each_file_with_its_path_and_the_token_cookie() {
    let mut mock = mock();
    answer(&mut mock, Method::Post, "https://api.gofile.io/accounts", r#"{"status":"ok","data":{"token":"T"}}"#);
    let root = r#"{"status":"ok","data":{"type":"folder","name":"Show","children":{
        "1":{"type":"file","name":"a.mkv","link":"https://store1.gofile.io/a.mkv","size":10},
        "2":{"type":"folder","name":"Extras","public":true,"id":"def"},
        "3":{"type":"folder","name":"Hidden","public":false,"id":"no"}}}}"#;
    answer(&mut mock, Method::Get, "https://api.gofile.io/contents/abc?cache=true", root);
    let extras = r#"{"status":"ok","data":{"type":"folder","name":"Extras","children":{
        "4":{"type":"file","name":"b.mkv","link":"https://store1.gofile.io/b.mkv","size":"20"}}}}"#;
    answer(&mut mock, Method::Get, "https://api.gofile.io/contents/def?cache=true", extras);

    let files = resolve(&mut mock, "https://gofile.io/d/abc").await.unwrap();
    let got: Vec<_> = files.iter().map(|f| (f.path.as_deref(), f.name.as_deref(), f.url.as_str(), f.size)).collect();
    assert_eq!(
        got,
        [
            (Some("Show"), Some("a.mkv"), "https://store1.gofile.io/a.mkv", Some(10)),
            (Some("Show/Extras"), Some("b.mkv"), "https://store1.gofile.io/b.mkv", Some(20)),
        ]
    );
    assert!(files.iter().all(|f| f.headers == [("Cookie".to_owned(), "accountToken=T".to_owned())]));
}

#[tokio::test]
async fn a_cookie_file_in_the_data_folder_is_sent() {
    let mut mock = mock();
    let link = "https://hxfile.co/abc.html";
    assert_eq!(resolve(&mut mock, link).await.unwrap_err(), "ERROR: hxfile.txt (cookies) Not Found!");

    let jar = "# Netscape HTTP Cookie File\n#HttpOnly_.hxfile.co\tTRUE\t/\tTRUE\t0\txfss\tsecret\n";
    std::fs::write(mock.fakes.data_folder.join("hxfile.txt"), jar).unwrap();
    answer(&mut mock, Method::Post, "https://hxfile.co/abc", r#"<a class="btn btn-dow" href="https://s.hxfile.co/f">"#);
    let files = resolve(&mut mock, link).await.unwrap();
    assert_eq!(urls(&files), ["https://s.hxfile.co/f"]);
    assert_eq!(files[0].headers, [("Referer".to_owned(), "https://hxfile.co/abc".to_owned())]);
}

#[tokio::test]
async fn a_dead_site_says_so_and_an_unknown_one_keeps_the_link() {
    let mut mock = mock();
    assert_eq!(resolve(&mut mock, "https://uptobox.com/abc").await.unwrap_err(), "ERROR: R.I.P uptobox.com");
    assert_eq!(resolve(&mut mock, "https://fembed.com/v/abc").await.unwrap_err(), "ERROR: R.I.P fembed.com");
    let page = "https://my.workers.dev/about/";
    assert!(resolve(&mut mock, page).await.unwrap_err().starts_with("No Direct link function found"));
    let unknown = resolve(&mut mock, "https://example.com/abc").await.unwrap_err();
    assert_eq!(unknown, "No Direct link function found for https://example.com/abc");
    assert!(mock.fakes.requests.is_empty());
}

#[tokio::test]
async fn a_video_api_needs_its_key_and_a_quality() {
    use rmlx_plugin_template::manifest::Value;

    let mut mock = mock();
    let link = "https://filelions.to/v/abc";
    assert_eq!(
        resolve(&mut mock, link).await.unwrap_err(),
        "ERROR: API is not provided get it from https://filelions.to"
    );

    mock.fakes.settings.insert("filelion_api".into(), Value::Text("K".into()));
    let versions = r#"{"status":200,"result":{"versions":[
        {"name":"n","url":"https://cdn.example/n.mp4"},{"name":"h","url":"https://cdn.example/h.mp4"}]}}"#;
    answer(&mut mock, Method::Get, "https://vidhideapi.com/api/file/direct_link?key=K&file_code=abc&hls=1", versions);
    let asked = resolve(&mut mock, link).await.unwrap_err();
    assert_eq!(
        asked,
        "ERROR: \nProvide a quality to download the video\nAvailable Quality:\nNormal \
         https://filelions.to/abc_n\nHD https://filelions.to/abc_h"
    );
    assert_eq!(urls(&resolve(&mut mock, &format!("{link}_h")).await.unwrap()), ["https://cdn.example/h.mp4"]);
}

#[tokio::test]
async fn a_redirect_is_read_not_followed() {
    let mut mock = mock();
    let api = "https://us-central1-affiliate2apk.cloudfunctions.net/get_data?shortid=abc";
    answer(&mut mock, Method::Get, api, r#"{"download_data":"tok"}"#);
    let target = "https://cdn.elsewhere.example/f.bin";
    let headers = vec![("Location".to_owned(), target.to_owned())];
    let download = "https://shrdsk.me/download/tok";
    mock.fakes.answers.push(Answer { method: Method::Get, url: download.into(), status: 302, headers, body: vec![] });

    assert_eq!(urls(&resolve(&mut mock, "https://shrdsk.me/abc").await.unwrap()), [target]);
}

#[tokio::test]
async fn send_cm_gives_the_redirect_with_a_referer_and_asks_for_a_locked_files_password() {
    let mut mock = mock();
    let page = r#"<form><input type="hidden" name="id" value="abc"><input type="password" name="password"></form>"#;
    let target = "https://s9.send.cm/d/abc/f.zip";
    let locked = |mock: &mut Mock, status, headers: Vec<(String, String)>| {
        answer(mock, Method::Get, "https://send.cm/d/abc", page);
        let body = vec![];
        mock.fakes.answers.push(Answer { method: Method::Post, url: "https://send.cm/".into(), status, headers, body });
    };
    locked(&mut mock, 200, vec![]);
    assert_eq!(resolve(&mut mock, "https://send.cm/d/abc").await.unwrap_err(), format!("ERROR:\n{PASSWORD}"));

    mock.fakes.answers.clear();
    locked(&mut mock, 302, vec![("Location".into(), target.into())]);
    let files = resolve(&mut mock, "https://send.cm/d/abc::pw").await.unwrap();
    assert_eq!(urls(&files), [target]);
    assert_eq!(files[0].headers, [("Referer".to_owned(), "https://send.cm/".to_owned())]);
}

#[tokio::test]
async fn a_drive_index_folder_gives_its_files_and_subfolders_or_the_indexs_message() {
    let mut mock = mock();
    let root = r#"{"nextPageToken":null,"curPageIndex":0,"data":{"files":[
        {"name":"a b.mkv","mimeType":"video/x-matroska","size":"10","link":"/download.aspx?file=X&mac=Y"},
        {"name":"Extra s","mimeType":"application/vnd.google-apps.folder"}]}}"#;
    answer(&mut mock, Method::Post, "https://idx.me.workers.dev/0:/My%20Show/", root);
    let extras = r#"{"nextPageToken":null,"data":{"files":[
        {"name":"c.mkv","mimeType":"video/x-matroska","link":"https://dl.example/c"}]}}"#;
    answer(&mut mock, Method::Post, "https://idx.me.workers.dev/0:/My%20Show/Extra%20s/", extras);
    let files = resolve(&mut mock, "https://idx.me.workers.dev/0:/My%20Show/").await.unwrap();
    let got: Vec<_> = files.iter().map(|f| (f.path.as_deref(), f.name.as_deref(), f.url.as_str(), f.size)).collect();
    assert_eq!(
        got,
        [
            (Some("My Show"), Some("a b.mkv"), "https://idx.me.workers.dev/download.aspx?file=X&mac=Y", Some(10)),
            (Some("My Show/Extra s"), Some("c.mkv"), "https://dl.example/c", None),
        ]
    );

    mock.fakes.answers.clear();
    let locked = r#"{"error":{"code":401,"message":"This folder needs a password."}}"#;
    answer(&mut mock, Method::Post, "https://idx.me.workers.dev/0:/", locked);
    let error = resolve(&mut mock, "https://idx.me.workers.dev/0:/").await.unwrap_err();
    assert_eq!(error, "ERROR: This folder needs a password.");
}

#[tokio::test]
async fn gofile_refuses_an_unknown_status_and_a_file_without_a_link() {
    let mut mock = mock();
    answer(&mut mock, Method::Post, "https://api.gofile.io/accounts", r#"{"status":"ok","data":{"token":"T"}}"#);
    let limited = r#"{"status":"error-rateLimit","data":{}}"#;
    answer(&mut mock, Method::Get, "https://api.gofile.io/contents/abc?cache=true", limited);
    let bare = r#"{"status":"ok","data":{"type":"file","name":"a.mkv","link":""}}"#;
    answer(&mut mock, Method::Get, "https://api.gofile.io/contents/def?cache=true", bare);

    let error = resolve(&mut mock, "https://gofile.io/d/abc").await.unwrap_err();
    assert_eq!(error, "ERROR: Gofile: error-rateLimit");
    let error = resolve(&mut mock, "https://gofile.io/d/def").await.unwrap_err();
    assert_eq!(error, "ERROR: Gofile gave no download link");
}

#[tokio::test]
async fn terabox_keeps_each_size_and_sends_only_its_own_cookies() {
    let mut mock = mock();
    let jar = ".evilterabox.example\tTRUE\t/\tTRUE\t0\tstolen\tx\n.terabox.com\tTRUE\t/\tTRUE\t0\tndus\tv\n";
    std::fs::write(mock.fakes.data_folder.join("terabox.txt"), jar).unwrap();
    answer(&mut mock, Method::Get, "https://www.terabox.com/sharing/link?surl=abc", r#"fn("AB12")"#);
    let api = "app_id=250528&web=1&channel=dubox&clienttype=0&jsToken=AB12";
    let info = format!("https://www.terabox.com/api/shorturlinfo?{api}&shorturl=1abc&root=1&page=1&num=20");
    answer(&mut mock, Method::Get, &info, r#"{"errno":0}"#);
    let list = format!(
        "https://dm.terabox.com/share/list?{api}&pcftoken=0&shorturl=abc&page=1&num=200&by=name&order=asc&scene=&root=1"
    );
    let items = r#"{"errno":0,"list":[{"isdir":0,"path":"/a.mkv","server_filename":"a.mkv",
        "dlink":"https://d.terabox.com/a","fs_id":"7","size":"1234"}]}"#;
    answer(&mut mock, Method::Get, &list, items);

    let files = resolve(&mut mock, "https://terabox.com/s/1abc").await.unwrap();
    assert_eq!(files[0].size, Some(1234));
    assert_eq!(files[0].headers[0], ("Cookie".to_owned(), "ndus=v".to_owned()));
}

#[tokio::test]
async fn a_mediafire_folder_is_read_to_its_last_chunk_and_never_loops() {
    let mut mock = mock();
    let api = "https://www.mediafire.com/api/1.5/folder";
    let info = r#"{"response":{"folder_info":{"folderkey":"KEY","name":"Top"}}}"#;
    answer(&mut mock, Method::Post, &format!("{api}/get_info.php"), info);
    let chunk = |kind: &str, n: u32| {
        format!(
            "{api}/get_content.php?content_type={kind}&folder_key=KEY&response_format=json&chunk={n}&chunk_size=1000"
        )
    };
    let again = r#"{"response":{"folder_content":{"folders":[{"folderkey":"KEY","name":"again"}]}}}"#;
    answer(&mut mock, Method::Get, &chunk("folders", 1), again);
    for (n, name, more) in [(1, "a", "yes"), (2, "b", "no")] {
        let page = format!("https://www.mediafire.com/file/{name}");
        let files = format!(
            r#"{{"response":{{"folder_content":{{"more_chunks":"{more}","files":[
                {{"filename":"{name}","size":"1","links":{{"normal_download":"{page}"}}}}]}}}}}}"#
        );
        answer(&mut mock, Method::Get, &chunk("files", n), &files);
        let button = format!(r#"<a id="downloadButton" href="https://download1.mediafire.com/{name}">"#);
        answer(&mut mock, Method::Get, &page, &button);
    }
    let files = resolve(&mut mock, "https://www.mediafire.com/folder/KEY/top").await.unwrap();
    assert_eq!(urls(&files), ["https://download1.mediafire.com/a", "https://download1.mediafire.com/b"]);

    let looping = "https://www.mediafire.com/file/loop";
    let link = r#"<a aria-label="Download file" href="//www.mediafire.com/file/loop">"#;
    answer(&mut mock, Method::Get, looping, link);
    let error = resolve(&mut mock, looping).await.unwrap_err();
    assert_eq!(error, "ERROR: No links found in this page Try Again");
}

#[tokio::test]
async fn a_linkbox_folder_without_an_id_is_an_error() {
    let mut mock = mock();
    let api = "https://www.linkbox.to/api/file/share_out_list?shareToken=tok&pageSize=1000&pid=0";
    answer(&mut mock, Method::Get, api, r#"{"data":{"dirName":"d","list":[{"type":"dir","name":"sub"}]}}"#);
    let error = resolve(&mut mock, "https://linkbox.to/a/s/tok").await.unwrap_err();
    assert_eq!(error, "ERROR: Folder id not found");
}

#[tokio::test]
async fn a_send_cm_id_link_takes_its_password_off_the_id() {
    let mut mock = mock();
    answer(&mut mock, Method::Post, "https://send.cm/", "");
    let error = resolve(&mut mock, "https://send.cm/abc::pw").await.unwrap_err();
    assert_eq!(error, format!("ERROR:\n{PASSWORD}"));
}

#[tokio::test]
async fn a_long_answer_is_cut_in_the_error() {
    let mut mock = mock();
    let url = "https://www.swisstransfer.com/api/links/abc".to_owned();
    let body = "x".repeat(1000).into_bytes();
    mock.fakes.answers.push(Answer { method: Method::Get, url, status: 500, headers: Vec::new(), body });
    let error = resolve(&mut mock, "https://www.swisstransfer.com/d/abc").await.unwrap_err();
    assert_eq!(error, format!("ERROR: Error fetching file details 500, {}...", "x".repeat(200)));
}

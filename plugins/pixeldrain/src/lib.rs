//! PixelDrain (`pixeldrain_uploader.py`): a file PUT to `pixeldrain.com/api/file/{name}`, or a folder uploaded
//! file by file and collected into a list at `api/list`. Anonymous uploads work; a list needs `PIXELDRAIN_KEY`.

use std::time::Duration;

use plugin_kit::truthy;
use plugin_kit::upload::{self, Entry, Layout, Params};
use rmlx_plugin_api::http::{Method, Request};
use rmlx_plugin_api::task;
use rmlx_plugin_api::types::{Error, Link, LinkKind, UploadJob, Uploaded};
use rmlx_plugin_api::uploader::{Guest, export_uploader};
use serde_json::{Value, json};

const API: &str = "https://pixeldrain.com/api";

/// aiohttp's `BasicAuth(user, pass)`: base64 of `user:pass` (`base64.py`).
fn basic(user: &str, pass: &str) -> String {
    const TABLE: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";
    let raw: Vec<u8> = format!("{user}:{pass}").into_bytes();
    let mut out = String::new();
    for chunk in raw.chunks(3) {
        let block = [chunk[0], *chunk.get(1).unwrap_or(&0), *chunk.get(2).unwrap_or(&0)];
        let n = u32::from(block[0]) << 16 | u32::from(block[1]) << 8 | u32::from(block[2]);
        out.push(TABLE[(n >> 18 & 63) as usize] as char);
        out.push(TABLE[(n >> 12 & 63) as usize] as char);
        out.push(if chunk.len() > 1 { TABLE[(n >> 6 & 63) as usize] as char } else { '=' });
        out.push(if chunk.len() > 2 { TABLE[(n & 63) as usize] as char } else { '=' });
    }
    format!("Basic {out}")
}

/// The PUT a file uploads with (`upload_aiohttp`), anonymous when the key is empty.
fn put(name: &str, key: &str) -> Request {
    let mut request =
        Request::new(Method::Put, &format!("{API}/file/{}", upload::dotted(name))).timeout(Duration::from_secs(300));
    if !key.is_empty() {
        request = request.header("Authorization", &basic("", key));
    }
    request
}

/// `__resp_handler`: the reply's `id`, or WZML-X's error for it.
fn file_id(answer: &Value, secrets: &[&str]) -> Result<String, Error> {
    if answer.get("success").is_some_and(truthy) || answer.as_object().is_some_and(|o| o.contains_key("id")) {
        return answer["id"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| upload::fail("Failed to upload file to PixelDrain", secrets));
    }
    if answer["value"] == "file_not_found" {
        return Err(upload::fail("File not found.", secrets));
    }
    Err(upload::fail(format!("Error: {}", answer["message"].as_str().unwrap_or("Unknown Error")), secrets))
}

/// `upload_aiohttp` with its tenacity retry, for one `Entry`.
fn upload_entry(entry: &Entry, key: &str) -> Result<String, Error> {
    let secrets = [key];
    upload::retry(|| {
        let response = upload::put_file(put(entry.name, key), entry.file, &secrets)?;
        if response.status != 200 && response.status != 201 {
            return Err(upload::http_error(&response, &secrets));
        }
        let answer: Value = serde_json::from_slice(&response.body).map_err(|e| upload::fail(e, &secrets))?;
        file_id(&answer, &secrets)
    })
}

/// `create_list`: the list's `id`.
fn create_list(folder: &str, files: Vec<Value>, key: &str) -> Result<String, Error> {
    let secrets = [key];
    let body = json!({"title": folder, "files": files, "anonymous": false}).to_string();
    let request = Request::post(&format!("{API}/list"))
        .header("Authorization", &basic("", key))
        .header("Content-Type", "application/json")
        .body(body);
    let response = upload::send(request, &secrets)?;
    let answer: Value = serde_json::from_slice(&response.body).unwrap_or_default();
    let id = (response.status == 200 || response.status == 201)
        .then(|| (answer["success"] == true).then(|| answer["id"].as_str()).flatten())
        .flatten();
    id.map(str::to_owned).ok_or_else(|| upload::fail(format!("List Creation Failed: {}", response.text()), &secrets))
}

struct PixelDrain;

impl Guest for PixelDrain {
    fn upload(job: UploadJob) -> Result<Uploaded, Error> {
        let key = Params::parse(job.destination.as_deref()).text("PIXELDRAIN_KEY").to_owned();
        let secrets = [key.as_str()];
        let Layout { single, folder, entries } = upload::layout(&job.files, &job.name);
        let total = upload::total(&job.files);
        let link = |name: &str, url: String, size| Uploaded {
            links: vec![Link { name: name.into(), url, kind: LinkKind::Cloud, size }],
            path: None,
        };

        if let Some(entry) = entries.first().filter(|_| single) {
            task::progress(0, Some(total));
            let id = upload_entry(entry, &key)?;
            task::progress(total, Some(total));
            return Ok(link(entry.name, format!("https://pixeldrain.com/u/{id}"), Some(entry.file.size)));
        }

        if key.is_empty() {
            return Err(upload::fail("PixelDrain API Key is required for folder (List) uploads.", &secrets));
        }
        let mut uploaded = Vec::new();
        let mut done = 0;
        task::progress(done, Some(total));
        for entry in &entries {
            upload::check_cancelled()?;
            let id = upload_entry(entry, &key)?;
            done += entry.file.size;
            task::progress(done, Some(total));
            let mut path: Vec<&str> = entry.dirs.clone();
            path.push(entry.name);
            uploaded.push(json!({"id": id, "description": path.join("/")}));
        }
        if uploaded.is_empty() {
            return Err(upload::fail("No files uploaded from directory.", &secrets));
        }
        let id = create_list(&folder, uploaded, &key)?;
        Ok(link(&folder, format!("https://pixeldrain.com/l/{id}"), Some(total)))
    }
}

export_uploader!(PixelDrain);

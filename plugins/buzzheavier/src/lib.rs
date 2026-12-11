//! BuzzHeavier (`buzzheavier_uploader.py`): a file PUT to `w.buzzheavier.com/{parent}/{name}` (the account's root
//! when no `BUZZHEAVIER_FOLDER_ID`), or a folder as a real folder tree under that parent.

use std::time::Duration;

use plugin_kit::upload::{self, Entry, Layout, Params};
use rmlx_plugin_api::http::{Method, Request};
use rmlx_plugin_api::task;
use rmlx_plugin_api::types::{Error, Link, LinkKind, UploadJob, Uploaded};
use rmlx_plugin_api::uploader::{Guest, export_uploader};
use serde_json::{Value, json};

const API: &str = "https://buzzheavier.com/api";
const UPLOAD: &str = "https://w.buzzheavier.com";

/// `common.py`'s `extract_id`: a JSON string parsed first (unparsable: the trimmed text without quotes), then an
/// object's `id`, else `data.id`, else the value itself.
fn extract_id(value: &Value) -> Value {
    let parsed = match value {
        Value::String(text) => serde_json::from_str::<Value>(text)
            .unwrap_or_else(|_| Value::String(text.trim().trim_matches('"').to_owned())),
        other => other.clone(),
    };
    let object = parsed.as_object();
    if let Some(id) = object
        .and_then(|o| o.get("id"))
        .or_else(|| object.and_then(|o| o.get("data")).and_then(Value::as_object).and_then(|data| data.get("id")))
    {
        return id.clone();
    }
    parsed
}

/// Python's `str(id).strip()` of an `extract_id` answer.
fn id_text(value: &Value) -> String {
    plugin_kit::py(value).trim().to_owned()
}

/// `__get_root_id`: the account's `rootDirectoryId` (or `data.rootDirectoryId`), else `extract_id` of `/api/fs`.
fn root_id(token: &str, secrets: &[&str]) -> Result<Option<String>, Error> {
    let bearer = format!("Bearer {token}");
    let account = upload::send(Request::get(&format!("{API}/account")).header("Authorization", &bearer), secrets)?;
    if account.status == 200
        && let Ok(answer) = serde_json::from_slice::<Value>(&account.body)
    {
        let id = answer
            .get("rootDirectoryId")
            .or_else(|| answer.get("data").and_then(|data| data.get("rootDirectoryId")))
            .filter(|id| !id.is_null());
        if let Some(id) = id {
            return Ok(Some(plugin_kit::py(id)));
        }
    }
    let fs = upload::send(Request::get(&format!("{API}/fs")).header("Authorization", &bearer), secrets)?;
    if fs.status == 200
        && let Ok(answer) = serde_json::from_slice::<Value>(&fs.body)
    {
        let id = id_text(&extract_id(&answer));
        return Ok(if id.is_empty() { None } else { Some(id) });
    }
    Ok(None)
}

/// `create_folder`: `POST /api/fs/{parent}` with the folder's name; the JSON answer.
fn create_folder(parent: &str, name: &str, token: &str, secrets: &[&str]) -> Result<Value, Error> {
    let request = Request::post(&format!("{API}/fs/{parent}"))
        .header("Authorization", &format!("Bearer {token}"))
        .header("Content-Type", "application/json")
        .body(json!({"name": name}).to_string());
    let response = upload::send(request, secrets)?;
    if response.status != 200 && response.status != 201 {
        return Err(upload::fail(format!("Create Folder Failed: {}", response.text()), secrets));
    }
    serde_json::from_slice::<Value>(&response.body).map_err(|e| upload::fail(e, secrets))
}

/// `upload_aiohttp` with its tenacity retry (`upload_file` 124-136): the file PUT as `w.buzzheavier.com`'s body,
/// giving `extract_id` of the answer.
fn upload_entry(entry: &Entry, parent: &str, token: &str, secrets: &[&str]) -> Result<String, Error> {
    upload::retry(|| {
        let name = upload::dotted(entry.name);
        let url = if parent.is_empty() { format!("{UPLOAD}/{name}") } else { format!("{UPLOAD}/{parent}/{name}") };
        let request = Request::new(Method::Put, &url)
            .header("Authorization", &format!("Bearer {token}"))
            .timeout(Duration::from_secs(300));
        let response = upload::put_file(request, entry.file, secrets)?;
        if response.status != 200 && response.status != 201 {
            return Err(upload::http_error(&response, secrets));
        }
        let answer = serde_json::from_slice::<Value>(&response.body).unwrap_or_else(|_| Value::String(response.text()));
        Ok(id_text(&extract_id(&answer)))
    })
}

struct BuzzHeavier;

impl Guest for BuzzHeavier {
    fn upload(job: UploadJob) -> Result<Uploaded, Error> {
        let params = Params::parse(job.destination.as_deref());
        let token = params.text("BUZZHEAVIER_TOKEN").to_owned();
        let secrets = [token.as_str()];
        if token.is_empty() {
            return Err(upload::fail(
                "BuzzHeavier API token not configured! Please set your BuzzHeavier token in user settings or configure a global token.",
                &secrets,
            ));
        }
        // `is_buzzapi`, the key check before anything else.
        let account = upload::send(
            Request::get(&format!("{API}/account")).header("Authorization", &format!("Bearer {token}")),
            &secrets,
        )?;
        if account.status != 200 {
            return Err(upload::fail("Invalid BuzzHeavier API Key, please check your token!", &secrets));
        }
        let folder_param = params.text("BUZZHEAVIER_FOLDER_ID").to_owned();
        let Layout { single, folder, entries } = upload::layout(&job.files, &job.name);
        let total = upload::total(&job.files);
        let link = |name: &str, url: String, size| Uploaded {
            links: vec![Link { name: name.into(), url, kind: LinkKind::Cloud, size }],
            path: None,
        };

        if let Some(entry) = entries.first().filter(|_| single) {
            task::progress(0, Some(total));
            upload::check_cancelled()?;
            let parent = if folder_param.is_empty() {
                root_id(&token, &secrets)?.unwrap_or_default()
            } else {
                folder_param.clone()
            };
            let id = upload_entry(entry, &parent, &token, &secrets)?;
            if id.is_empty() {
                return Err(upload::fail("Failed to upload file to BuzzHeavier", &secrets));
            }
            if id.contains('{') || id.contains('}') {
                return Err(upload::fail(format!("Invalid file ID received: {id}"), &secrets));
            }
            let url = if id.starts_with("http") { id } else { format!("https://buzzheavier.com/{id}") };
            task::progress(total, Some(total));
            return Ok(link(entry.name, url, Some(entry.file.size)));
        }

        let parent =
            if folder_param.is_empty() { root_id(&token, &secrets)?.unwrap_or_default() } else { folder_param.clone() };
        if parent.is_empty() {
            return Err(upload::fail("Failed to retrieve Root Directory ID for folder upload", &secrets));
        }
        let main = create_folder(&parent, &folder, &token, &secrets)?;
        let main_id = id_text(&extract_id(&main));
        if main_id.is_empty() {
            return Err(upload::fail(format!("Could not retrieve folder ID from response: {main}"), &secrets));
        }
        // Every subfolder, created once per joined `dirs` path under its parent folder.
        let mut wanted: Vec<String> = Vec::new();
        for entry in &entries {
            let mut prefix = String::new();
            for dir in &entry.dirs {
                if !prefix.is_empty() {
                    prefix.push('/');
                }
                prefix.push_str(dir);
                if !wanted.contains(&prefix) {
                    wanted.push(prefix.clone());
                }
            }
        }
        let mut ids: Vec<(String, String)> = Vec::new();
        for path in &wanted {
            let (head, last) = path.rsplit_once('/').map_or(("", path.as_str()), |(head, last)| (head, last));
            let sub_parent = ids.iter().find(|(key, _)| key == head).map_or(&main_id, |(_, id)| id);
            let answer = create_folder(sub_parent, last, &token, &secrets)?;
            let sub_id = id_text(&extract_id(&answer));
            if sub_id.is_empty() {
                return Err(upload::fail(format!("Could not retrieve subfolder ID from response: {answer}"), &secrets));
            }
            ids.push((path.clone(), sub_id));
        }
        task::progress(0, Some(total));
        let mut done = 0;
        for entry in &entries {
            upload::check_cancelled()?;
            let current = ids.iter().find(|(key, _)| key == &entry.dirs.join("/")).map_or(&main_id, |(_, id)| id);
            upload_entry(entry, current, &token, &secrets)?;
            done += entry.file.size;
            task::progress(done, Some(total));
        }
        Ok(link(&folder, format!("https://buzzheavier.com/{main_id}"), Some(total)))
    }
}

export_uploader!(BuzzHeavier);

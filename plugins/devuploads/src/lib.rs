//! DevUploads (`devuploads_uploader.py`): a file or folder POSTed to the upload server the API hands out,
//! a folder's links collected on a Telegraph page.

use std::time::Duration;

use plugin_kit::form;
use plugin_kit::upload::{self, Entry, Layout, Params};
use rmlx_plugin_api::http::Request;
use rmlx_plugin_api::log::{Level, log};
use rmlx_plugin_api::task;
use rmlx_plugin_api::types::{Error, Link, LinkKind, UploadJob, Uploaded};
use rmlx_plugin_api::uploader::{Guest, export_uploader};
use serde_json::Value;

const API: &str = "https://devuploads.com/api";

/// `__get_upload_server`: the key in the query gives `sess_id` and the upload `result` URL.
fn upload_server(key: &str) -> Result<(String, String), Error> {
    let secrets = [key];
    let query = form(&[("key", key)]);
    let response = upload::send(
        Request::get(&format!("{API}/upload/server?{query}")).timeout(Duration::from_secs(300)),
        &secrets,
    )?;
    let answer: Value = serde_json::from_slice(&response.body).map_err(|e| upload::fail(e, &secrets))?;
    let server = match (answer["status"].as_i64(), answer["sess_id"].as_str(), answer["result"].as_str()) {
        (Some(200), Some(sess_id), Some(url)) if url.starts_with("https://") => (sess_id.to_owned(), url.to_owned()),
        _ => return Err(upload::fail("Invalid DevUploads API Key or failed to get upload server!", &secrets)),
    };
    Ok(server)
}

/// `upload_file` with its tenacity retry: the multipart POST whose `file_code` is the file's link.
fn upload_file(entry: &Entry, sess_id: &str, server: &str, secrets: &[&str]) -> Result<String, Error> {
    upload::retry(|| {
        let request = Request::post(server).timeout(Duration::from_secs(3600));
        let response = upload::post_form(
            request,
            &[("sess_id", sess_id), ("utype", "reg")],
            "file",
            entry.name,
            entry.file,
            secrets,
        )?;
        let answer: Value = serde_json::from_slice(&response.body).map_err(|e| upload::fail(e, secrets))?;
        let file = answer.as_array().and_then(|list| list.first()).unwrap_or(&answer);
        file["file_code"].as_str().filter(|code| !code.is_empty()).map(str::to_owned).ok_or_else(|| {
            let message =
                file.get("message").and_then(Value::as_str).map(str::to_owned).unwrap_or_else(|| file.to_string());
            upload::fail(format!("Upload failed: {message}"), secrets)
        })
    })
}

/// `__set_file_folder`: a failure only warns, and never names the key the URL carries.
fn set_folder(key: &str, code: &str, folder: &str) {
    let query = form(&[("key", key), ("file_code", code), ("fld_id", folder)]);
    let request = Request::get(&format!("{API}/file/set_folder?{query}")).timeout(Duration::from_secs(300));
    match upload::send(request, &[key]) {
        Ok(response) => {
            let answer: Value = serde_json::from_slice(&response.body).unwrap_or_default();
            if answer["status"].as_i64() != Some(200) {
                log(Level::Warn, &format!("DevUploads set_folder failed: status {}", response.status));
            }
        }
        Err(_) => log(Level::Warn, "DevUploads set_folder failed"),
    }
}

struct DevUploads;

impl Guest for DevUploads {
    fn upload(job: UploadJob) -> Result<Uploaded, Error> {
        let params = Params::parse(job.destination.as_deref());
        let key = params.text("DEVUPLOADS_KEY").to_owned();
        let user_folder = params.text("DEVUPLOADS_FOLDER").to_owned();
        if key.is_empty() {
            return Err(upload::fail("DevUploads API Key not configured! Please set DEVUPLOADS_KEY.", &[]));
        }
        let (sess_id, server) = upload_server(&key)?;
        let secrets = [key.as_str(), sess_id.as_str()];
        let Layout { single, entries, .. } = upload::layout(&job.files, &job.name);
        let total = upload::total(&job.files);
        let entry_link = |entry: &Entry| -> Result<String, Error> {
            let code = upload_file(entry, &sess_id, &server, &secrets)?;
            if !user_folder.is_empty() {
                set_folder(&key, &code, &user_folder);
            }
            Ok(format!("https://devuploads.com/{code}"))
        };
        let link = |name: &str, url: String, size: Option<u64>| Uploaded {
            links: vec![Link { name: name.into(), url, kind: LinkKind::Cloud, size }],
            path: None,
        };

        if let Some(entry) = entries.first().filter(|_| single) {
            task::progress(0, Some(total));
            let url = entry_link(entry)?;
            task::progress(total, Some(total));
            return Ok(link(entry.name, url, Some(entry.file.size)));
        }

        let mut links: Vec<(String, String)> = Vec::new();
        let mut done = 0;
        task::progress(done, Some(total));
        for entry in &entries {
            upload::check_cancelled()?;
            let url = entry_link(entry)?;
            done += entry.file.size;
            task::progress(done, Some(total));
            links.push((entry.name.to_owned(), url));
        }
        let url = match links.as_slice() {
            [] => return Err(upload::fail("Failed to upload folder to DevUploads", &secrets)),
            [(_, only)] => only.clone(),
            _ => upload::links_page(&job.name, &links)?,
        };
        Ok(link(&job.name, url, Some(total)))
    }
}

export_uploader!(DevUploads);

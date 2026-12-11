//! VikingFile (`vikingfile_uploader.py`): a file or folder POSTed to the upload server the API hands out,
//! a folder's links collected on a Telegraph page. Anonymous uploads work without the hash.

use std::time::Duration;

use plugin_kit::upload::{self, Entry, Layout, Params};
use rmlx_plugin_api::http::Request;
use rmlx_plugin_api::task;
use rmlx_plugin_api::types::{Error, Link, LinkKind, UploadJob, Uploaded};
use rmlx_plugin_api::uploader::{Guest, export_uploader};
use serde_json::Value;

const SERVER_API: &str = "https://vikingfile.com/api/get-server";
const DEFAULT_SERVER: &str = "https://upload.vikingfile.com";

/// `__get_server`: the API's `server`, fetched once per job; only an `https://` answer is used, else the default.
fn get_server(server: &mut Option<String>, secrets: &[&str]) -> Result<String, Error> {
    if let Some(server) = server {
        return Ok(server.clone());
    }
    let response = upload::send(Request::get(SERVER_API).timeout(Duration::from_secs(300)), secrets)?;
    let answer: Value = serde_json::from_slice(&response.body).map_err(|e| upload::fail(e, secrets))?;
    let found = answer["server"].as_str().filter(|s| s.starts_with("https://")).unwrap_or(DEFAULT_SERVER).to_owned();
    *server = Some(found.clone());
    Ok(found)
}

/// `_upload_dir`'s `folder_path`: the top folder and the entry's subfolders, under the user folder when set.
fn remote_path(user_folder: &str, folder: &str, dirs: &[&str]) -> String {
    let rel_root = dirs.iter().fold(folder.to_owned(), |root, dir| format!("{root}/{dir}"));
    if user_folder.is_empty() { rel_root } else { format!("{user_folder}/{rel_root}") }
}

/// `upload_file` with its tenacity retry: the multipart POST whose answer's `url` is the link.
fn upload_file(
    entry: &Entry,
    server: &mut Option<String>,
    hash: &str,
    path: &str,
    secrets: &[&str],
) -> Result<String, Error> {
    upload::retry(|| {
        let server = get_server(server, secrets)?;
        let mut fields = vec![("user", hash)];
        if !path.is_empty() {
            fields.push(("path", path));
        }
        let request = Request::post(&server).timeout(Duration::from_secs(3600));
        let response = upload::post_form(request, &fields, "file", entry.name, entry.file, secrets)?;
        let answer: Value = serde_json::from_slice(&response.body).map_err(|e| upload::fail(e, secrets))?;
        answer["url"]
            .as_str()
            .map(str::to_owned)
            .ok_or_else(|| upload::fail(format!("Upload failed: {answer}"), secrets))
    })
}

struct VikingFile;

impl Guest for VikingFile {
    fn upload(job: UploadJob) -> Result<Uploaded, Error> {
        let params = Params::parse(job.destination.as_deref());
        let hash = params.text("VIKINGFILE_HASH").to_owned();
        let user_folder = params.text("VIKINGFILE_FOLDER").to_owned();
        let secrets = [hash.as_str()];
        let Layout { single, folder, entries } = upload::layout(&job.files, &job.name);
        let total = upload::total(&job.files);
        let mut server = None;
        let link = |name: &str, url: String, size: Option<u64>| Uploaded {
            links: vec![Link { name: name.into(), url, kind: LinkKind::Cloud, size }],
            path: None,
        };

        if let Some(entry) = entries.first().filter(|_| single) {
            task::progress(0, Some(total));
            let url = upload_file(entry, &mut server, &hash, &user_folder, &secrets)?;
            task::progress(total, Some(total));
            return Ok(link(entry.name, url, Some(entry.file.size)));
        }

        let mut links: Vec<(String, String)> = Vec::new();
        let mut done = 0;
        task::progress(done, Some(total));
        for entry in &entries {
            upload::check_cancelled()?;
            let path = remote_path(&user_folder, &folder, &entry.dirs);
            let url = upload_file(entry, &mut server, &hash, &path, &secrets)?;
            done += entry.file.size;
            task::progress(done, Some(total));
            links.push((entry.name.to_owned(), url));
        }
        let url = match links.as_slice() {
            [] => return Err(upload::fail("Failed to upload folder to VikingFile", &secrets)),
            [(_, only)] => only.clone(),
            _ => upload::links_page(&job.name, &links)?,
        };
        Ok(link(&job.name, url, Some(total)))
    }
}

export_uploader!(VikingFile);

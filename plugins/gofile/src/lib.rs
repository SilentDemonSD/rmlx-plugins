//! Uploads a file or a public folder tree to Gofile. `upload`: picks or makes the folders, then sends each file;
//! `account`: checks the token and finds the root folder; `create_folder`, `set_public`: make a folder anyone can
//! open; `pick_server`: chooses an upload server; `upload_file`: sends one file, with retries; `resp_data`: an
//! answer's data, or its error.

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use plugin_kit::upload::{self, Entry, Layout, Params};
use rmlx_plugin_api::http::{Method, Request};
use rmlx_plugin_api::task;
use rmlx_plugin_api::types::{Error, Link, LinkKind, UploadJob, Uploaded};
use rmlx_plugin_api::uploader::{Guest, export_uploader};
use serde_json::{Value, json};

const API: &str = "https://api.gofile.io";

fn resp_data(answer: &Value, secrets: &[&str]) -> Result<Value, Error> {
    match answer.get("status").and_then(Value::as_str) {
        Some("ok") => Ok(answer.get("data").cloned().unwrap_or_default()),
        Some(status) if status.contains("error-") => {
            Err(upload::fail(status.split_once("error-").map_or(status, |(_, reason)| reason), secrets))
        }
        _ => Err(upload::fail("Response Status is not ok and Reason is Unknown", secrets)),
    }
}

fn account(token: &str) -> Result<Value, Error> {
    let secrets = [token];
    let request = Request::get(&format!("{API}/accounts/website")).header("Authorization", &format!("Bearer {token}"));
    upload::send(request, &secrets)
        .and_then(|response| {
            let answer: Value =
                serde_json::from_slice(&response.body).map_err(|_| upload::fail(response.text(), &secrets))?;
            resp_data(&answer, &secrets)
        })
        .map_err(|e| upload::fail(format!("GoFile Account Error: {}", e.detail), &secrets))
}

fn create_folder(parent: &str, name: &str, token: &str) -> Result<Value, Error> {
    let secrets = [token];
    let mut body = json!({"parentFolderId": parent});
    if !name.is_empty() {
        body["folderName"] = name.into();
    }
    let request = Request::post(&format!("{API}/contents/createfolder"))
        .header("Authorization", &format!("Bearer {token}"))
        .header("Content-Type", "application/json")
        .body(body.to_string());
    let response = upload::send(request, &secrets)?;
    let answer: Value = serde_json::from_slice(&response.body).map_err(|e| upload::fail(e, &secrets))?;
    resp_data(&answer, &secrets)
}

fn set_public(id: &str, token: &str) -> Result<(), Error> {
    let secrets = [token];
    let request = Request::new(Method::Put, &format!("{API}/contents/{id}/update"))
        .header("Authorization", &format!("Bearer {token}"))
        .header("Content-Type", "application/json")
        .body(json!({"attribute": "public", "attributeValue": "true"}).to_string());
    let response = upload::send(request, &secrets)?;
    let answer: Value = serde_json::from_slice(&response.body).map_err(|e| upload::fail(e, &secrets))?;
    resp_data(&answer, &secrets).map(|_| ())
}

fn folder_id_of(data: &Value, secrets: &[&str]) -> Result<String, Error> {
    data.get("id")
        .and_then(Value::as_str)
        .or_else(|| data.get("folderId").and_then(Value::as_str))
        .map(str::to_owned)
        .ok_or_else(|| upload::fail("GoFile did not return a folder id", secrets))
}

fn pick_server(token: &str) -> Result<String, Error> {
    let secrets = [token];
    let response = upload::send(Request::get(&format!("{API}/servers")), &secrets)?;
    let answer: Value = serde_json::from_slice(&response.body).map_err(|e| upload::fail(e, &secrets))?;
    let servers = resp_data(&answer, &secrets)?;
    let names: Vec<&str> = servers["servers"]
        .as_array()
        .map(|list| list.iter().filter_map(|s| s["name"].as_str()).collect())
        .unwrap_or_default();
    names.first().ok_or_else(|| upload::fail("No GoFile upload servers found", &secrets))?;
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let name = names[(nanos % names.len() as u128) as usize];
    if name.is_empty() || !name.chars().all(|c| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '-') {
        return Err(upload::fail("GoFile returned an invalid upload server name", &secrets));
    }
    Ok(name.to_owned())
}

fn upload_file(entry: &Entry, folder_id: &str, token: &str) -> Result<Value, Error> {
    let secrets = [token];
    let server = pick_server(token)?;
    let mut fields: Vec<(&str, &str)> = Vec::new();
    if !token.is_empty() {
        fields.push(("token", token));
    }
    if !folder_id.is_empty() {
        fields.push(("folderId", folder_id));
    }
    let answer = upload::retry(|| {
        let request =
            Request::post(&format!("https://{server}.gofile.io/uploadfile")).timeout(Duration::from_secs(300));
        let response = upload::post_form(request, &fields, "file", &upload::dotted(entry.name), entry.file, &secrets)?;
        if response.status != 200 {
            return Err(upload::http_error(&response, &secrets));
        }
        Ok(serde_json::from_slice::<Value>(&response.body)
            .unwrap_or(json!({"status": "ok", "data": {"downloadPage": "Uploaded"}})))
    })?;
    resp_data(&answer, &secrets)
}

struct GoFile;

impl Guest for GoFile {
    fn upload(job: UploadJob) -> Result<Uploaded, Error> {
        let params = Params::parse(job.destination.as_deref());
        let token = params.text("GOFILE_TOKEN").to_owned();
        let secrets = [token.as_str()];
        if token.is_empty() {
            return Err(upload::fail(
                "GoFile API token not configured! Please set your GoFile token in user settings or configure a global token.",
                &secrets,
            ));
        }
        let folder_param = params.text("GOFILE_FOLDER_ID").to_owned();
        let auto_create = params.flag("GOFILE_AUTO_CREATE_FOLDER");
        let Layout { single, folder, entries } = upload::layout(&job.files, &job.name);
        let total = upload::total(&job.files);
        let root = account(&token)?["rootFolder"].as_str().unwrap_or_default().to_owned();
        let link = |name: &str, url: String, size: Option<u64>| Uploaded {
            links: vec![Link { name: name.into(), url, kind: LinkKind::Cloud, size }],
            path: None,
        };

        if let Some(entry) = entries.first().filter(|_| single) {
            task::progress(0, Some(total));
            upload::check_cancelled()?;
            let mut folder_code = String::new();
            let mut folder_id = folder_param.clone();
            if folder_id.is_empty() && auto_create {
                let data = create_folder(&root, &job.name, &token)?;
                folder_id = folder_id_of(&data, &secrets)?;
                set_public(&folder_id, &token)?;
                folder_code = data.get("code").and_then(Value::as_str).unwrap_or_default().to_owned();
            } else if folder_id.is_empty() {
                folder_id = root.clone();
            }
            let result = upload_file(entry, &folder_id, &token)?;
            let page = result
                .get("downloadPage")
                .and_then(Value::as_str)
                .filter(|page| !page.is_empty())
                .ok_or_else(|| upload::fail("Failed to upload file to GoFile", &secrets))?;
            let url =
                if folder_code.is_empty() { page.to_owned() } else { format!("https://gofile.io/d/{folder_code}") };
            task::progress(total, Some(total));
            return Ok(link(entry.name, url, Some(entry.file.size)));
        }

        let (parent, main_code) = if folder_param.is_empty() {
            let data = create_folder(&root, &folder, &token)?;
            let id = folder_id_of(&data, &secrets)?;
            set_public(&id, &token)?;
            let code = data.get("code").and_then(Value::as_str).unwrap_or_default().to_owned();
            (id, code)
        } else {
            (folder_param.clone(), folder_param)
        };
        task::progress(0, Some(total));
        let mut done = 0;
        let mut created: Vec<(String, String)> = Vec::new();
        for entry in &entries {
            upload::check_cancelled()?;
            let mut current = parent.clone();
            let mut prefix = String::new();
            for dir in &entry.dirs {
                if !prefix.is_empty() {
                    prefix.push('/');
                }
                prefix.push_str(dir);
                match created.iter().find(|(key, _)| key == &prefix) {
                    Some((_, id)) => current = id.clone(),
                    None => {
                        let data = create_folder(&current, dir, &token)?;
                        let id = folder_id_of(&data, &secrets)?;
                        set_public(&id, &token)?;
                        created.push((prefix.clone(), id.clone()));
                        current = id;
                    }
                }
            }
            upload_file(entry, &current, &token)?;
            done += entry.file.size;
            task::progress(done, Some(total));
        }
        if main_code.is_empty() {
            return Err(upload::fail("Failed to upload folder to GoFile", &secrets));
        }
        Ok(link(&folder, format!("https://gofile.io/d/{main_code}"), None))
    }
}

export_uploader!(GoFile);

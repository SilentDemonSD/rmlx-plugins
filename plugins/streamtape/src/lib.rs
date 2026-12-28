//! Uploads videos to Streamtape. `upload`: sends each video into a new folder, then gives one link or a Telegraph page
//! of them; `Account`: the API login and key; `call`: one API request; `new_folder`: a folder with a free name;
//! `send_file`: posts a video; `new_id`: finds it in the folder, as the upload's own answer isn't documented.

use std::time::Duration;

use plugin_kit::form;
use plugin_kit::upload::{self, Entry, Layout, Params};
use rmlx_plugin_api::config::{self, Value as Setting};
use rmlx_plugin_api::http::Request;
use rmlx_plugin_api::log::{Level, log};
use rmlx_plugin_api::task;
use rmlx_plugin_api::types::{Error, Link, LinkKind, UploadJob, Uploaded};
use rmlx_plugin_api::uploader::{Guest, export_uploader};
use serde_json::Value;

const API: &str = "https://api.streamtape.com";
const VIDEOS: &[&str] = &[
    "avi", "mkv", "mpg", "mpeg", "vob", "wmv", "flv", "mp4", "mov", "m4v", "m2v", "divx", "3gp", "webm", "ogv", "ogg",
    "ts", "ogm",
];

struct Account {
    login: String,
    key: String,
}

impl Account {
    fn read(params: &Params) -> Result<Self, Error> {
        let setting = |name| match config::get(name) {
            Some(Setting::Text(text)) => text.trim().to_owned(),
            _ => String::new(),
        };
        let (login, key) = (params.text("STREAMTAPE_LOGIN").to_owned(), params.text("STREAMTAPE_KEY").to_owned());
        let (login, key) =
            if login.is_empty() && key.is_empty() { (setting("login"), setting("key")) } else { (login, key) };
        if login.is_empty() || key.is_empty() {
            return Err(upload::fail("Streamtape login and key not configured!", &[]));
        }
        Ok(Self { login, key })
    }

    fn secrets(&self) -> [&str; 2] {
        [&self.login, &self.key]
    }

    fn call(&self, path: &str, fields: &[(&str, &str)]) -> Result<Value, Error> {
        let mut query = vec![("login", self.login.as_str()), ("key", self.key.as_str())];
        query.extend_from_slice(fields);
        let request = Request::get(&format!("{API}/file/{path}?{}", form(&query))).timeout(Duration::from_secs(60));
        let response = upload::send(request, &self.secrets())?;
        let mut answer: Value = serde_json::from_slice(&response.body)
            .map_err(|_| upload::fail(format!("Streamtape: HTTP {}", response.status), &self.secrets()))?;
        if answer["status"].as_i64() == Some(200) {
            return Ok(answer["result"].take());
        }
        let message = answer["msg"].as_str().unwrap_or("unknown error");
        Err(upload::fail(format!("Streamtape: {message}"), &self.secrets()))
    }

    fn new_folder(&self, name: &str) -> Result<String, Error> {
        let root = self.call("listfolder", &[])?;
        let taken = |name: &str| root["folders"].as_array().into_iter().flatten().any(|folder| folder["name"] == name);
        let mut free = name.to_owned();
        let mut n = 1;
        while taken(&free) {
            free = format!("{n} {name}");
            n += 1;
        }
        let made = self.call("createfolder", &[("name", &free)])?;
        let id = made["folderid"].as_str().map(str::to_owned);
        id.ok_or_else(|| upload::fail("Streamtape did not create the folder", &self.secrets()))
    }

    fn send_file(&self, entry: &Entry, folder: &str) -> Result<(), Error> {
        upload::retry(|| {
            let server = self.call("ul", &[("folder", folder)])?;
            let server = server["url"].as_str().filter(|url| url.starts_with("https://"));
            let server = server.ok_or_else(|| upload::fail("Streamtape gave no upload address", &self.secrets()))?;
            let request = Request::post(server).timeout(Duration::from_secs(3600));
            let response = upload::post_form(request, &[], "file1", entry.name, entry.file, &self.secrets())?;
            if response.status >= 400 {
                return Err(upload::http_error(&response, &self.secrets()));
            }
            Ok(())
        })
    }

    fn new_id(&self, folder: &str, name: &str, seen: &[String]) -> Result<String, Error> {
        upload::retry(|| {
            let listed = self.call("listfolder", &[("folder", folder)])?;
            let files = listed["files"].as_array().into_iter().flatten();
            let new: Vec<(&str, bool)> = files
                .filter_map(|file| Some((file["linkid"].as_str()?, file["name"] == name)))
                .filter(|(id, _)| !seen.iter().any(|s| s == id))
                .collect();
            let found = new.iter().find(|(_, same)| *same).or_else(|| new.first());
            found.map(|(id, _)| (*id).to_owned()).ok_or_else(|| {
                upload::fail(format!("Streamtape did not list {name} after the upload"), &self.secrets())
            })
        })
    }
}

fn is_video(name: &str) -> bool {
    name.rsplit_once('.').is_some_and(|(_, ext)| VIDEOS.iter().any(|video| ext.eq_ignore_ascii_case(video)))
}

struct Streamtape;

impl Guest for Streamtape {
    fn upload(job: UploadJob) -> Result<Uploaded, Error> {
        let account = Account::read(&Params::parse(job.destination.as_deref()))?;
        let Layout { single, folder, entries } = upload::layout(&job.files, &job.name);
        let (videos, others): (Vec<_>, Vec<_>) = entries.iter().partition(|entry| is_video(entry.name));
        let Some(first) = videos.first() else {
            return Err(upload::fail("Streamtape takes only video files", &[]));
        };
        for entry in others {
            log(Level::Warn, &format!("Streamtape takes only video files, skipped {}", entry.name));
        }
        let name = if single { first.name.rsplit_once('.').map_or(first.name, |(stem, _)| stem) } else { &folder };
        let total = videos.iter().map(|entry| entry.file.size).sum();
        task::progress(0, Some(total));
        let folder = account.new_folder(name)?;
        let (mut links, mut seen, mut done) = (Vec::new(), Vec::new(), 0);
        for entry in &videos {
            upload::check_cancelled()?;
            account.send_file(entry, &folder)?;
            let id = account.new_id(&folder, entry.name, &seen)?;
            links.push((entry.name.to_owned(), format!("https://streamtape.com/v/{id}")));
            seen.push(id);
            done += entry.file.size;
            task::progress(done, Some(total));
        }
        let url = match links.as_slice() {
            [(_, only)] => only.clone(),
            _ => upload::links_page(&job.name, &links)?,
        };
        let name = if single { first.name.to_owned() } else { job.name };
        Ok(Uploaded { links: vec![Link { name, url, kind: LinkKind::Cloud, size: Some(total) }], path: None })
    }
}

export_uploader!(Streamtape);

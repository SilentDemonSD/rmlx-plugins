//! MediaFire files and folders. `mediafire`: picks file or folder; `file`: reads a page's link, with its password;
//! `repair`: follows a retry page; `folder`, `Walk`: list a folder through the API, every chunk, subfolders first and
//! each only once; `scrape`: a listed file's link, or nothing to skip it. Redirects and folder depth are limited.

use std::collections::HashSet;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use serde_json::Value;

use super::{PASSWORD, capture};
use crate::html;
use crate::out::{Files, Folder, link};
use crate::web::{self, Out, Session, form_request, json, size_of, str_of};

const DOWNLOAD: &str = r"https?://download\d+\.mediafire\.com/\S+/\S+/\S+";
const API: &str = "https://www.mediafire.com/api/1.5/folder";
const HOPS: u8 = 5;
const DEPTH: u8 = 20;
const CHUNKS: u32 = 1000;
const NO_LINKS: &str = "ERROR: No links found in this page Try Again";

pub fn mediafire(link: &str) -> Out<Files> {
    follow(link, HOPS)
}

fn follow(link: &str, hops: u8) -> Out<Files> {
    if link.contains("/folder/") {
        return folder(link);
    }
    let (url, password) = web::password(link);
    file(&mut Session::default(), &without_query(url), password.unwrap_or(""), hops)
}

fn file(session: &mut Session, url: &str, password: &str, hops: u8) -> Out<Files> {
    if let Some(direct) = capture(DOWNLOAD, url, 0) {
        return Ok(link(direct));
    }
    let mut page = session.get(url)?.text();
    if let Some(error) = html::find(&page, "p", "class", "notranslate") {
        return Err(format!("ERROR: {}", error.text()));
    }
    if html::find(&page, "div", "class", "passwordPrompt").is_some() {
        if password.is_empty() {
            return Err(format!("ERROR: {PASSWORD}"));
        }
        page = session.send(form_request(url, &[("downloadp", password)]))?.text();
        if html::find(&page, "div", "class", "passwordPrompt").is_some() {
            return Err("ERROR: Wrong password.".into());
        }
    }
    let Some(found) = html::attr_of(&page, "a", "aria-label", "Download file", "href") else {
        if let Some(retry) = html::attr_of(&page, "a", "class", "retry", "href")
            && hops > 0
        {
            return repair(session, &retry, hops - 1);
        }
        return Err(NO_LINKS.into());
    };
    match found.strip_prefix("//") {
        Some(rest) if hops > 0 => file(session, &format!("https://{rest}"), password, hops - 1),
        Some(_) => Err(NO_LINKS.into()),
        None => Ok(link(found)),
    }
}

fn repair(session: &mut Session, url: &str, hops: u8) -> Out<Files> {
    let page = session.get(url)?.text();
    match html::attr_of(&page, "a", "id", "continue-btn", "href") {
        Some(next) => follow(&format!("https://mediafire.com/{next}"), hops),
        None => Err(NO_LINKS.into()),
    }
}

fn without_query(url: &str) -> String {
    url.split(['?', '#']).next().unwrap_or(url).to_owned()
}

fn folder(link: &str) -> Out<Files> {
    let (url, password) = web::password(link);
    let password = password.unwrap_or("");
    let raw = url.splitn(5, '/').last().unwrap_or("");
    let keys = raw.split('/').next().unwrap_or("");
    let mut session = Session::default();
    let info = json(&session.post_form(
        &format!("{API}/get_info.php"),
        &[("recursive", "yes"), ("folder_key", keys), ("response_format", "json")],
    )?)?;
    let response = &info["response"];
    let infos = match (&response["folder_infos"], &response["folder_info"]) {
        (Value::Array(infos), _) => infos.clone(),
        (_, info @ Value::Object(_)) => vec![info.clone()],
        _ => return Err(message(response).unwrap_or_else(|| "ERROR: something went wrong!".into())),
    };
    let title = infos.first().and_then(|i| str_of(i, "name")).unwrap_or("").to_owned();
    let mut walk = Walk { session, password, title, folder: Folder::default(), seen: HashSet::new() };
    for info in &infos {
        let (key, name) = (str_of(info, "folderkey").unwrap_or(""), str_of(info, "name").unwrap_or(""));
        walk.folders(key, name, DEPTH)?;
    }
    Ok(walk.folder.finish())
}

fn message(response: &Value) -> Option<String> {
    str_of(response, "message").map(|m| format!("ERROR: {m}"))
}

struct Walk<'a> {
    session: Session,
    password: &'a str,
    title: String,
    folder: Folder,
    seen: HashSet<String>,
}

impl Walk<'_> {
    fn content(&mut self, key: &str, kind: &str) -> Out<Vec<Value>> {
        let mut items = Vec::new();
        for chunk in 1..=CHUNKS {
            let query = web::query(&[
                ("content_type", kind),
                ("folder_key", key),
                ("response_format", "json"),
                ("chunk", &chunk.to_string()),
                ("chunk_size", "1000"),
            ]);
            let mut answer = json(&self.session.get(&format!("{API}/get_content.php?{query}"))?)?;
            let response = answer["response"].take();
            if let Some(error) = message(&response) {
                return Err(error);
            }
            let content = &response["folder_content"];
            items.extend(content[kind].as_array().into_iter().flatten().cloned());
            if str_of(content, "more_chunks") != Some("yes") {
                break;
            }
        }
        Ok(items)
    }

    fn folders(&mut self, key: &str, path: &str, depth: u8) -> Out<()> {
        if !self.seen.insert(key.to_owned()) {
            return Ok(());
        }
        for sub in self.content(key, "folders")? {
            let depth = depth.checked_sub(1).ok_or("ERROR: Folder is nested too deeply")?;
            let sub_path = web::join(path, str_of(&sub, "name").unwrap_or(""));
            self.folders(str_of(&sub, "folderkey").unwrap_or(""), &sub_path, depth)?;
        }
        let files = self.content(key, "files")?;
        let path = if path.is_empty() { self.title.clone() } else { path.to_owned() };
        for file in files {
            let page = file["links"]["normal_download"].as_str().unwrap_or("");
            let Some(url) = self.scrape(page, HOPS)? else { continue };
            self.folder.add(&path, str_of(&file, "filename").unwrap_or(""), &url, size_of(&file["size"]));
        }
        Ok(())
    }

    fn scrape(&self, url: &str, hops: u8) -> Out<Option<String>> {
        let url = without_query(url);
        let mut session = Session::default();
        let Ok(mut page) = session.get(&url).map(|r| r.text()) else { return Ok(None) };
        if html::find(&page, "div", "class", "passwordPrompt").is_some() {
            if self.password.is_empty() {
                return Err(format!("ERROR: {PASSWORD}"));
            }
            let Ok(again) = session.send(form_request(&url, &[("downloadp", self.password)])) else { return Ok(None) };
            page = again.text();
            if html::find(&page, "div", "class", "passwordPrompt").is_some() {
                return Ok(None);
            }
        }
        let Some(button) = html::find(&page, "a", "id", "downloadButton") else { return Ok(None) };
        let href = button.attr("href").unwrap_or_default();
        Ok(match button.attr("data-scrambled-url") {
            Some(scrambled) if !href.is_empty() && !scrambled.is_empty() => {
                STANDARD.decode(scrambled).ok().and_then(|bytes| String::from_utf8(bytes).ok())
            }
            _ if href.starts_with("http") => Some(href),
            _ => match href.strip_prefix("//") {
                Some(rest) if hops > 0 => self.scrape(&format!("https://{rest}"), hops - 1)?,
                _ => None,
            },
        })
    }
}

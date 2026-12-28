//! Gofile files and folders through its API. `gofile`: opens a guest account and walks the link; `salt`: the token
//! salt from the site's script, or a fallback; `Walk`: lists a folder and its subfolders, adding each file with its
//! path; `hex`: bytes as text.

use std::time::{SystemTime, UNIX_EPOCH};

use regex_lite::Regex;
use rmlx_plugin_api::http::Request;
use serde_json::Value;
use sha2::{Digest, Sha256};

use super::{PASSWORD, capture};
use crate::out::{Files, Folder};
use crate::web::{self, Out, Session, USER_AGENT, json, last_segment, size_of, str_of};

const SALT: &str = "12af056dacea0b";

pub fn gofile(link: &str) -> Out<Files> {
    let (url, password) = web::password(link);
    let password = password.map(|p| hex(&Sha256::digest(p.as_bytes()))).unwrap_or_default();
    let id = last_segment(url);
    let mut session = Session::default();
    let accounts = session.send(Request::post("https://api.gofile.io/accounts").header("Accept", "*/*"))?;
    let accounts = json(&accounts)?;
    let token = match str_of(&accounts, "status") {
        Some("ok") => accounts["data"]["token"].as_str().unwrap_or_default().to_owned(),
        _ => return Err("ERROR: Failed to get token.".into()),
    };
    let cookie = format!("accountToken={token}");
    let slot = SystemTime::now().duration_since(UNIX_EPOCH).map_or(0, |d| d.as_secs()) / 14400;
    let raw = format!("{USER_AGENT}::en-US::{token}::{slot}::{}", salt(&mut session));
    let mut walk = Walk {
        session,
        id,
        password,
        token,
        website_token: hex(&Sha256::digest(raw.as_bytes())),
        title: String::new(),
        folder: Folder::new(&[("Cookie", &cookie)]),
    };
    walk.contents(id, "")?;
    Ok(walk.folder.finish())
}

fn salt(session: &mut Session) -> String {
    let Ok(script) = session.get("https://gofile.io/js/wt.obf.js").map(|r| r.text()) else { return SALT.into() };
    let Ok(escape) = Regex::new(r"\\x([0-9a-f]{2})") else { return SALT.into() };
    let script = escape.replace_all(&script, |c: &regex_lite::Captures<'_>| {
        u8::from_str_radix(&c[1], 16).map_or_else(|_| c[0].to_owned(), |b| char::from(b).to_string())
    });
    let tail = script.find("generateWT").map_or("", |at| &script[at..]);
    capture(r"'([0-9a-f]{14})'", tail, 1).unwrap_or_else(|| SALT.into())
}

fn hex(bytes: &[u8]) -> String {
    bytes.iter().map(|b| format!("{b:02x}")).collect()
}

struct Walk<'a> {
    session: Session,
    id: &'a str,
    password: String,
    token: String,
    website_token: String,
    title: String,
    folder: Folder,
}

impl Walk<'_> {
    fn contents(&mut self, id: &str, path: &str) -> Out<()> {
        let mut url = format!("https://api.gofile.io/contents/{id}?cache=true");
        if !self.password.is_empty() {
            url.push_str(&format!("&password={}", self.password));
        }
        let request = Request::get(&url)
            .header("Accept", "*/*")
            .header("Authorization", &format!("Bearer {}", self.token))
            .header("X-Website-Token", &self.website_token)
            .header("X-BL", "en-US");
        let answer = json(&self.session.send(request)?)?;
        match str_of(&answer, "status") {
            Some("error-passwordRequired") => return Err(format!("ERROR:\n{PASSWORD}")),
            Some("error-passwordWrong") => return Err("ERROR: This password is wrong !".into()),
            Some("error-notFound") => return Err("ERROR: File not found on gofile's server".into()),
            Some("error-notPublic") => return Err("ERROR: This folder is not public".into()),
            Some("ok") => {}
            other => return Err(format!("ERROR: Gofile: {}", other.unwrap_or("no status"))),
        }
        let data = &answer["data"];
        if self.title.is_empty() {
            let folder = str_of(data, "type") == Some("folder");
            self.title = if folder { str_of(data, "name").unwrap_or_default() } else { self.id }.to_owned();
        }
        let Some(children) = data["children"].as_object() else {
            return self.add(data, path);
        };
        for child in children.values() {
            if str_of(child, "type") == Some("folder") {
                if child["public"] != Value::Bool(true) {
                    continue;
                }
                let base = if path.is_empty() { self.title.as_str() } else { path };
                let sub = web::join(base, str_of(child, "name").unwrap_or_default());
                self.contents(str_of(child, "id").unwrap_or_default(), &sub)?;
            } else {
                self.add(child, path)?;
            }
        }
        Ok(())
    }

    fn add(&mut self, node: &Value, path: &str) -> Out<()> {
        let path = if path.is_empty() { self.title.as_str() } else { path };
        let (name, link) = (str_of(node, "name").unwrap_or_default(), str_of(node, "link").unwrap_or_default());
        if link.is_empty() {
            return Err("ERROR: Gofile gave no download link".into());
        }
        self.folder.add(path, name, link, size_of(&node["size"]));
        Ok(())
    }
}

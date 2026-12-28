//! Folders on Bhadoo's Google Drive Index. `is_folder`: an address such as `/0:/Movies/`; `folder`: lists the folder
//! and its subfolders with the page's own JSON request; `Walk::list`: one folder, page by page; `full`: a file's link
//! made absolute.

use plugin_kit::py;
use rmlx_plugin_api::http::Request;
use rmlx_plugin_api::task;
use serde_json::{Value, json};

use crate::out::{Files, Folder};
use crate::web::{self, Out, Session, size_of, str_of};

const FOLDER: &str = "application/vnd.google-apps.folder";

pub fn is_folder(link: &str) -> bool {
    let path = web::path(web::password(link).0);
    let drive = path.trim_start_matches('/').split_once(":/").map_or("", |(drive, _)| drive);
    path.ends_with('/') && !drive.is_empty() && drive.bytes().all(|b| b.is_ascii_digit())
}

pub fn folder(link: &str) -> Out<Files> {
    let (url, password) = web::password(link);
    let url = url.split(['?', '#']).next().unwrap_or(url);
    let last = web::last_segment(url.trim_end_matches('/'));
    let title = if last.ends_with(':') { web::host(url).unwrap_or_default() } else { web::decode(last) };
    let mut walk =
        Walk { session: Session::default(), password: password.unwrap_or_default(), folder: Folder::default() };
    walk.list(url, &title)?;
    let files = walk.folder.finish();
    if files.is_empty() { Err("ERROR: No files found".into()) } else { Ok(files) }
}

fn full(folder: &str, link: &str) -> String {
    if link.contains("://") {
        return link.into();
    }
    match link.strip_prefix('/') {
        Some(rest) => format!("{}/{rest}", folder.strip_suffix(web::path(folder)).unwrap_or(folder)),
        None => format!("{folder}{link}"),
    }
}

struct Walk<'a> {
    session: Session,
    password: &'a str,
    folder: Folder,
}

impl Walk<'_> {
    fn list(&mut self, url: &str, path: &str) -> Out<()> {
        let (mut token, mut page) = (String::new(), 0);
        loop {
            if task::cancelled() {
                return Err("ERROR: Cancelled".into());
            }
            let ask =
                json!({"id": "", "type": "folder", "password": self.password, "page_token": token, "page_index": page});
            let request = Request::post(url).header("Content-Type", "application/json").body(ask.to_string());
            let response = self.session.send(request)?;
            let answer: Value =
                serde_json::from_slice(&response.body).map_err(|_| "ERROR: the index did not list the folder")?;
            if let Some(error) = answer.get("error") {
                return Err(format!("ERROR: {}", str_of(error, "message").map_or_else(|| py(error), Into::into)));
            }
            for file in answer["data"]["files"].as_array().into_iter().flatten() {
                let name = str_of(file, "name").unwrap_or_default();
                if str_of(file, "mimeType") == Some(FOLDER) {
                    self.list(&format!("{url}{}/", web::encode(name)), &web::join(path, name))?;
                } else {
                    let link = str_of(file, "link").filter(|link| !link.is_empty());
                    let link = link.ok_or_else(|| format!("ERROR: the index gives no link for {name}"))?;
                    self.folder.add(path, name, &full(url, link), size_of(&file["size"]));
                }
            }
            match str_of(&answer, "nextPageToken").filter(|next| !next.is_empty()) {
                Some(next) => token = next.into(),
                None => return Ok(()),
            }
            page += 1;
        }
    }
}

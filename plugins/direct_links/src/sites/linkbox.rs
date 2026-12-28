//! LinkBox shares through its API. `linkbox`: tells a single file from a folder; `single`: one shared file; `list`: a
//! folder and its subfolders; `data`: the answer, or the API's message; `name`: a file's name with its extension added
//! when missing.

use serde_json::Value;

use crate::out::{Files, Folder};
use crate::web::{self, Out, Session, json, last_segment, size_of, str_of};
use plugin_kit::{py, truthy};

const API: &str = "https://www.linkbox.to/api/file";

pub fn linkbox(url: &str) -> Out<Files> {
    let mut walk = Walk {
        session: Session::default(),
        token: last_segment(web::path(url)),
        title: String::new(),
        folder: Folder::default(),
    };
    walk.list(0, "")?;
    Ok(walk.folder.finish())
}

struct Walk<'a> {
    session: Session,
    token: &'a str,
    title: String,
    folder: Folder,
}

fn data(answer: &mut Value) -> Out<Value> {
    let data = answer["data"].take();
    if truthy(&data) {
        return Ok(data);
    }
    Err(match answer.get("msg") {
        Some(msg) => format!("ERROR: {}", py(msg)),
        None => "ERROR: data not found".into(),
    })
}

fn name(item: &Value) -> String {
    let mut name = str_of(item, "name").unwrap_or_default().to_owned();
    if let Some(ext) = str_of(item, "sub_type").filter(|e| !e.is_empty() && !name.trim().ends_with(e)) {
        name = format!("{name}.{ext}");
    }
    name
}

impl Walk<'_> {
    fn list(&mut self, id: u64, path: &str) -> Out<()> {
        let query = web::query(&[("shareToken", self.token), ("pageSize", "1000"), ("pid", &id.to_string())]);
        let data = data(&mut json(&self.session.get(&format!("{API}/share_out_list?{query}"))?)?)?;
        if str_of(&data, "shareType") == Some("singleItem") {
            return self.single(&data["itemId"]);
        }
        if self.title.is_empty() {
            self.title = str_of(&data, "dirName").unwrap_or_default().to_owned();
        }
        let mut path = path.to_owned();
        for item in data["list"].as_array().into_iter().flatten() {
            let has_url = item.get("url").is_some();
            if str_of(item, "type") == Some("dir") && !has_url {
                let base = if path.is_empty() { &self.title } else { &path };
                let sub = web::join(base, str_of(item, "name").unwrap_or_default());
                if self.title.is_empty() {
                    self.title = str_of(item, "name").unwrap_or_default().to_owned();
                }
                let id = size_of(&item["id"]).ok_or("ERROR: Folder id not found")?;
                self.list(id, &sub)?;
            } else if has_url {
                if path.is_empty() {
                    path.clone_from(&self.title);
                }
                let url = str_of(item, "url").unwrap_or_default();
                self.folder.add(&path, &name(item), url, size_of(&item["size"]));
            }
        }
        Ok(())
    }

    fn single(&mut self, id: &Value) -> Out<()> {
        let id = py(id);
        let data = data(&mut json(&self.session.get(&format!("{API}/detail?{}", web::query(&[("itemId", &id)])))?)?)?;
        let info = &data["itemInfo"];
        if !truthy(info) {
            return Err("ERROR: itemInfo not found".into());
        }
        let url = str_of(info, "url").unwrap_or_default();
        self.folder.add("", &name(info), url, size_of(&info["size"]));
        Ok(())
    }
}

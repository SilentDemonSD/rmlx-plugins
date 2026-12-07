//! TeraBox shares with the owner's login cookies (`direct_link_generator.py:1094-1401`), read from `terabox.txt` or
//! `cookies.txt` in the plugin's data folder.

use std::time::Duration;

use serde_json::Value;

use plugin_kit::py;

use super::capture;
use crate::cookies;
use crate::out::{Files, Folder, link};
use crate::web::{self, Out, Session, USER_AGENT, form_request, json, query_param, str_of};

const COOKIE_DOMAINS: &[&str] = &[
    "terabox",
    "1024tera",
    "freeterabox",
    "nephobox",
    "4funbox",
    "mirrobox",
    "momerybox",
    "gibibox",
    "goaibox",
    "teraboxapp",
    "terasharelink",
    "teraboxlink",
    "teraboxshare",
    "terafileshare",
];
const API: [(&str, &str); 4] = [("app_id", "250528"), ("web", "1"), ("channel", "dubox"), ("clienttype", "0")];
const PAGE: usize = 200;
const PAUSE: Duration = Duration::from_millis(300);

pub fn terabox(url: &str) -> Out<Files> {
    if url.contains("/file/") {
        return Ok(link(url));
    }
    let cookies = load_cookies().ok_or(
        "ERROR: Terabox needs login cookies. Export your terabox.com cookies (netscape format, must contain ndus) \
         into terabox.txt",
    )?;
    let (surl, password) = parse_share(url)?;
    let mut session = Session::default();
    for (name, value) in &cookies {
        session.cookie(name, value);
    }
    session.header("Accept", "application/json, text/plain, */*");
    session.header("Accept-Language", "en-US,en;q=0.9");
    session.header("Referer", &format!("https://www.terabox.com/sharing/link?surl={surl}"));
    let mut share = Share { session, surl, js_token: String::new(), pcftoken: String::new(), base: String::new() };
    share.bootstrap(&password)?;
    share.crawl(&cookies)
}

fn load_cookies() -> Option<Vec<(String, String)>> {
    let text = cookies::file("terabox.txt").or_else(|| cookies::file("cookies.txt"))?;
    let mut found: Vec<(String, String)> = Vec::new();
    for (domain, name, value) in cookies::netscape(&text) {
        if COOKIE_DOMAINS.iter().any(|d| domain.to_lowercase().contains(d)) {
            found.retain(|(n, _)| n != name);
            found.push((name.into(), value.into()));
        }
    }
    found.iter().any(|(n, v)| (n == "BDUSS" || n == "ndus") && !v.is_empty()).then_some(found)
}

fn parse_share(url: &str) -> Out<(String, String)> {
    let password = query_param(url, "pwd").unwrap_or_default();
    let path = web::path(url);
    let surl = match query_param(url, "surl") {
        Some(surl) => surl,
        None => {
            path.split_once("/s/").map(|(_, s)| s.split('/').next().unwrap_or_default().to_owned()).unwrap_or_default()
        }
    };
    let surl = surl.strip_prefix('1').map(str::to_owned).unwrap_or(surl);
    if surl.is_empty() {
        return Err("ERROR: Could not parse Terabox share URL".into());
    }
    Ok((surl, password))
}

/// `errno` other than 0 or none fails with `what`.
fn check(data: &Value, what: &str) -> Out<()> {
    match &data["errno"] {
        Value::Null => Ok(()),
        Value::Number(n) if n.as_i64() == Some(0) => Ok(()),
        errno => Err(format!("ERROR: {what} errno={}", py(errno))),
    }
}

struct Share {
    session: Session,
    surl: String,
    js_token: String,
    pcftoken: String,
    /// The share's own folder, cut from each file's path.
    base: String,
}

impl Share {
    fn api(&self, more: &[(&str, &str)]) -> String {
        let mut params = API.to_vec();
        params.extend_from_slice(more);
        web::query(&params)
    }

    fn bootstrap(&mut self, password: &str) -> Out<()> {
        let page = self.session.get(&format!("https://www.terabox.com/sharing/link?surl={}", self.surl))?;
        let text = page.text();
        self.js_token = capture(r"fn%28%22([0-9A-F]+)%22%29", &text, 1)
            .or_else(|| capture(r#"fn\("([0-9A-F]+)"\)"#, &text, 1))
            .ok_or("ERROR: jsToken not found (login expired?)")?;
        self.pcftoken = capture(r#"pcftoken["']?\s*[:=]\s*["']([0-9a-f]+)"#, &text, 1).unwrap_or_else(|| "0".into());
        if !password.is_empty() {
            let host = web::host(&page.url).unwrap_or_default();
            let verify = format!("https://{host}/share/verify?{}", self.api(&[("surl", &self.surl)]));
            let answer = json(&self.session.send(form_request(&verify, &[("pwd", password)]))?)?;
            if answer["errno"].as_i64() != Some(0) {
                let errno = py(&answer["errno"]);
                return Err(format!("ERROR: Share password verification failed (errno={errno})"));
            }
        }
        Ok(())
    }

    fn get(&mut self, url: &str, what: &str) -> Out<Value> {
        let data = json(&self.session.get(url)?)?;
        check(&data, what)?;
        Ok(data)
    }

    fn crawl(mut self, cookies: &[(String, String)]) -> Out<Files> {
        let shorturl = format!("1{}", self.surl);
        let info_query = self.api(&[
            ("jsToken", &self.js_token),
            ("shorturl", &shorturl),
            ("root", "1"),
            ("page", "1"),
            ("num", "20"),
        ]);
        let info = self.get(&format!("https://www.terabox.com/api/shorturlinfo?{info_query}"), "shorturlinfo")?;
        let mut files: Vec<(String, String, String, u64)> = Vec::new();
        self.walk(None, &mut files)?;
        let missing: Vec<usize> = (0..files.len()).filter(|&i| files[i].2.is_empty()).collect();
        if !missing.is_empty() {
            let mut unresolved = Vec::new();
            for &i in &missing {
                match self.dlink(&info, &files[i].3.to_string())? {
                    Some(dlink) => files[i].2 = dlink,
                    None => unresolved.push(files[i].1.clone()),
                }
                std::thread::sleep(PAUSE);
            }
            if let Some(first) = unresolved.first() {
                let count = unresolved.len();
                return Err(format!("ERROR: failed to resolve dlink for {count} file(s); first: {first}"));
            }
        }
        if files.is_empty() {
            return Err("ERROR: Empty share or invalid cookies".into());
        }
        let cookie = cookies.iter().map(|(n, v)| format!("{n}={v}")).collect::<Vec<_>>().join("; ");
        let headers =
            [("Cookie", cookie.as_str()), ("User-Agent", USER_AGENT), ("Referer", "https://www.terabox.com/")];
        let mut folder = Folder::new(&headers);
        for (path, name, url, _) in &files {
            folder.add(path, name, url, None);
        }
        Ok(folder.finish())
    }

    /// Every file under `dir` (the share's root when `None`), as `(path, name, dlink, fs_id)`.
    fn walk(&mut self, dir: Option<&str>, files: &mut Vec<(String, String, String, u64)>) -> Out<()> {
        for page in 1.. {
            let page_number = page.to_string();
            let num = PAGE.to_string();
            let mut params = vec![
                ("jsToken", self.js_token.as_str()),
                ("pcftoken", self.pcftoken.as_str()),
                ("shorturl", self.surl.as_str()),
                ("page", page_number.as_str()),
                ("num", num.as_str()),
                ("by", "name"),
                ("order", "asc"),
                ("scene", ""),
            ];
            match dir {
                Some(dir) => params.push(("dir", dir)),
                None => params.push(("root", "1")),
            }
            let query = self.api(&params);
            let data = self.get(&format!("https://dm.terabox.com/share/list?{query}"), "share/list")?;
            if dir.is_none() && page == 1 {
                self.base = str_of(&data, "title").unwrap_or_default().trim_end_matches('/').to_owned();
            }
            let items = data["list"].as_array().cloned().unwrap_or_default();
            if items.is_empty() {
                break;
            }
            for item in &items {
                let is_dir = item["isdir"].as_u64().or_else(|| item["isdir"].as_str()?.parse().ok()).unwrap_or(0);
                let path = str_of(item, "path").unwrap_or_default();
                if is_dir != 0 {
                    self.walk(Some(path), files)?;
                    continue;
                }
                let parent = path.rsplit_once('/').map_or("", |(parent, _)| parent);
                let parent = match parent.strip_prefix(self.base.as_str()) {
                    Some(rest) if !self.base.is_empty() => rest,
                    _ => parent,
                };
                files.push((
                    parent.trim_matches('/').to_owned(),
                    str_of(item, "server_filename").unwrap_or_default().to_owned(),
                    str_of(item, "dlink").unwrap_or_default().to_owned(),
                    item["fs_id"].as_u64().unwrap_or_default(),
                ));
            }
            if items.len() < PAGE {
                break;
            }
            std::thread::sleep(PAUSE);
        }
        Ok(())
    }

    /// `__resolve_dlinks` for one file.
    fn dlink(&mut self, info: &Value, fs_id: &str) -> Out<Option<String>> {
        let field = |key: &str| py(&info[key]);
        let shareid = if info["shareid"].is_null() { field("share_id") } else { field("shareid") };
        let (sign, timestamp) = (field("sign"), field("timestamp"));
        let query = self.api(&[("jsToken", &self.js_token), ("sign", &sign), ("timestamp", &timestamp)]);
        let (fid_list, uk) = (format!("[{fs_id}]"), field("uk"));
        let form = [
            ("shareid", shareid.as_str()),
            ("uk", &uk),
            ("product", "share"),
            ("fid_list", &fid_list),
            ("primaryid", &shareid),
            ("type", "nolimit"),
        ];
        let request = form_request(&format!("https://www.terabox.com/share/download?{query}"), &form);
        let data = json(&self.session.send(request)?)?;
        check(&data, "share/download")?;
        Ok(str_of(&data, "dlink").filter(|d| !d.is_empty()).map(str::to_owned))
    }
}

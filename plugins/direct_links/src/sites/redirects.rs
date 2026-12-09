//! Hosts whose link is a redirect's `Location`, read without following it (WZML-X's `allow_redirects=False`).

use base64::Engine;
use base64::engine::general_purpose::URL_SAFE_NO_PAD;
use rmlx_plugin_api::http::Request;
use serde_json::{Value, json as object};

use super::forms::Fields;
use super::{PASSWORD, capture};
use crate::html;
use crate::out::{Files, Folder, link, with_headers};
use crate::web::{self, Out, Session, form_request, json, last_segment, location};

/// `direct_link_generator.py:1532-1551`.
pub fn shrdsk(url: &str) -> Out<Files> {
    let mut session = Session::default();
    let api = format!("https://us-central1-affiliate2apk.cloudfunctions.net/get_data?shortid={}", last_segment(url));
    let answer = json(&session.get(&api)?)?;
    let data = answer.get("download_data").ok_or("ERROR: Download data not found")?;
    let data = data.as_str().map_or_else(|| data.to_string(), str::to_owned);
    let response = session.send(Request::get(&format!("https://shrdsk.me/download/{data}")).no_follow())?;
    location(&response).map(link).ok_or_else(|| "ERROR: cannot find direct link in headers".into())
}

/// `637-647`.
pub fn lulacloud(url: &str) -> Out<Files> {
    let response = Session::default().send(Request::post(url).header("Referer", url).no_follow())?;
    location(&response).map(link).ok_or_else(|| "ERROR: 'location'".into())
}

/// `2004-2100`. A folder needs `cf_bypass` (`1953-1966`), whose service no longer resolves, so it fails with
/// `cf_bypass`'s message as WZML-X's does now.
pub fn send_cm(url: &str) -> Out<Files> {
    if url.contains("/d/") {
        send_cm_file(url, None)
    } else if !url.contains("/s/") {
        send_cm_file(url, Some(last_segment(url).to_owned()))
    } else {
        Err("ERROR: Con't bypass cloudflare".into())
    }
}

/// `1969-2001`.
fn send_cm_file(link: &str, id: Option<String>) -> Out<Files> {
    let (url, password) = web::password(link);
    let mut session = Session::default();
    let mut locked = false;
    let id = match id {
        Some(id) => id,
        None => {
            let page = session.get(url)?.text();
            locked = html::find(&page, "input", "name", "password").is_some();
            html::attr_of(&page, "input", "name", "id", "value").ok_or("ERROR: file_id not found")?
        }
    };
    let mut fields = vec![("op", "download2"), ("id", id.as_str())];
    if let Some(password) = password.filter(|p| locked && !p.is_empty()) {
        fields.push(("password", password));
    }
    let response = session.send(form_request("https://send.cm/", &fields).no_follow())?;
    if let Some(found) = location(&response) {
        return Ok(with_headers(found, &[("Referer", "https://send.cm/")]));
    }
    Err(if locked { format!("ERROR:\n{PASSWORD}") } else { "ERROR: Direct link not found".into() })
}

/// `556-611`, without Chrome's TLS fingerprint (H5): it fails where the site wants it. A file page with no redirect
/// fails, where WZML-X hands back `None` as the link.
pub fn buzzheavier(url: &str) -> Out<Files> {
    if capture(r"^https?://(?:buzzheavier\.com|bzzhr\.(?:co|to))/[a-zA-Z0-9]+$", url, 0).is_none() {
        return Ok(link(url));
    }
    let host =
        format!("https://{}", url.split_once("://").map_or("", |(_, rest)| rest.split('/').next().unwrap_or("")));
    let mut session = Session::default();
    let page = session.get(url)?.text();
    let hx = html::tags(&page, "a").find_map(|a| a.attr("hx-get").filter(|get| get.contains("download")));
    if let Some(hx) = hx {
        let mut target = format!("{host}{}", hx.trim());
        if !target.contains("/download") {
            target.push_str("/download");
        }
        let response = session.send(Request::get(target.trim()).no_follow())?;
        return location(&response).map(link).ok_or_else(|| "ERROR: No download link found".into());
    }
    let body = html::find(&page, "tbody", "id", "tbody").ok_or("ERROR: No download link found")?.inner("tbody");
    let mut folder = Folder::new(&[]);
    for row in body.split("<tr").skip(1) {
        let Some(a) = html::tags(row, "a").next() else { continue };
        let href = a.attr("href").unwrap_or_default();
        let files = buzzheavier(&format!("{host}{}", href.trim())).ok();
        let Some([file]) = files.and_then(|files| <[_; 1]>::try_from(files).ok()) else { continue };
        let size = html::find(row, "td", "class", "text-center").and_then(|td| bytes(td.text().trim()));
        folder.add("", a.text().trim(), &file.url, size);
    }
    Ok(folder.finish())
}

/// `status_utils.py:184-197`.
fn bytes(text: &str) -> Option<u64> {
    let text = text.to_ascii_lowercase();
    let (unit, scale) = [("k", 1u64 << 10), ("m", 1 << 20), ("g", 1 << 30), ("t", 1 << 40), ("b", 1)]
        .into_iter()
        .find(|(unit, _)| text.contains(unit))?;
    let number: f64 = text.split(unit).next()?.trim().parse().ok()?;
    Some((number * scale as f64) as u64)
}

/// `2386-2417`. The link is the last form's redirect, where WZML-X takes where the redirects end.
pub fn mp4upload(url: &str) -> Out<Files> {
    const REFERER: &str = "https://www.mp4upload.com/";
    let found = || -> Out<String> {
        let url = url.replace("embed-", "");
        let mut session = Session::default();
        let page = session.get(&url)?.text();
        let fields = Fields::of(html::tags(&page, "input"));
        if fields.pairs().is_empty() {
            return Err(String::new());
        }
        let page = session.send(form_request(&url, &fields.pairs()).header("Referer", REFERER))?.text();
        let form = html::find(&page, "form", "name", "F1").ok_or_else(String::new)?;
        let mut fields = Fields::of(html::tags(form.inner("form"), "input"));
        if fields.pairs().is_empty() {
            return Err(String::new());
        }
        let stripped: Vec<_> = fields.pairs().iter().map(|(n, v)| (n.to_string(), v.replace(' ', ""))).collect();
        stripped.iter().for_each(|(name, value)| fields.set(name, value));
        fields.set("referer", &url);
        let response = session.send(form_request(&url, &fields.pairs()).no_follow())?;
        Ok(location(&response).unwrap_or(response.url))
    };
    let found = found().map_err(|_| "ERROR: File Not Found!")?;
    Ok(with_headers(found, &[("Referer", REFERER)]))
}

/// `397-424`, without Chrome's TLS fingerprint (H5).
pub fn transfer_it(url: &str) -> Out<Files> {
    const API: &str = "https://g.api.mega.co.nz/cs";
    const GONE: &str = "ERROR: File Expired or File Not Found";
    let xh = last_segment(web::path(url).trim_end_matches('/')).to_owned();
    let mut session = Session::default();
    let mut call = |body: Value| -> Option<Value> {
        let request = Request::post(&format!("{API}?x={xh}")).header("Content-Type", "application/json");
        json(&session.send(request.body(body.to_string())).ok()?).ok()?.get(0).cloned()
    };
    let mut found = || -> Option<(String, String)> {
        let info = call(object!([{"a": "xi", "xh": xh}]))?;
        let title = info.get("t")?.as_str()?.trim_end_matches('=');
        let name = String::from_utf8(URL_SAFE_NO_PAD.decode(title).ok()?).ok()?;
        if info.get("size")?.get(1)?.as_i64()? == 1 {
            let nodes = call(object!([{"a": "f", "c": 1, "r": 1}]))?;
            let file = nodes.get("f")?.as_array()?.iter().find(|n| !n.get("t").is_some_and(plugin_kit::truthy))?;
            Some((file.get("h")?.as_str()?.to_owned(), name))
        } else {
            let handle = info.get("z")?.as_str()?.to_owned();
            let name = format!("{xh}{handle}.zip");
            Some((handle, name))
        }
    };
    let (handle, name) = found().ok_or(GONE)?;
    let api = format!("https://bt7.api.mega.co.nz/cs/g?x={xh}&n={handle}&fn={}", web::encode(&name));
    let response = session.send(Request::get(&api).header("Referer", "https://transfer.it/").no_follow())?;
    location(&response).filter(|found| found.contains("userstorage")).map(link).ok_or_else(|| GONE.into())
}

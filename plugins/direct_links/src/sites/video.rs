//! Video hosts. `doods`, `streamtape`, `streamvid`, `streamhub`: read the link from the player page;
//! `filelions_and_streamwish`: ask their API with the owner's key and offer the qualities; `origin`: a link's scheme
//! and host.

use std::time::Duration;

use plugin_kit::py;
use rmlx_plugin_api::config::{self, Value as Setting};

use super::capture;
use super::forms::Fields;
use crate::html;
use crate::out::{Files, link, with_headers};
use crate::web::{self, Out, Session, form_request, json, last_segment, str_of};

fn origin(url: &str) -> String {
    let scheme = url.split_once("://").map_or("https", |(scheme, _)| scheme);
    format!("{scheme}://{}", web::host(url).unwrap_or_default())
}

pub fn doods(url: &str) -> Out<Files> {
    let url = url.replace("/e/", "/d/");
    let origin = origin(&url);
    let mut session = Session::default();
    let page = session.get(&url).map_err(|e| format!("{e} While fetching token link"))?.text();
    let token = html::find(&page, "div", "class", "download-content")
        .and_then(|div| html::tags(div.rest(), "a").next())
        .and_then(|a| a.attr("href"))
        .ok_or("ERROR: Token Link not found or maybe not allow to download! open in browser.")?;
    std::thread::sleep(Duration::from_secs(2));
    let page = session.get(&format!("{origin}{token}")).map_err(|e| format!("{e} While fetching download link"))?;
    let found = capture(r"window\.open\('(\S+)'", &page.text(), 1).ok_or("ERROR: Download link not found try again")?;
    Ok(with_headers(found, &[("Referer", &format!("{origin}/"))]))
}

pub fn streamtape(url: &str) -> Out<Files> {
    let parts: Vec<&str> = url.split('/').collect();
    let id = if parts.len() >= 6 { parts[4] } else { last_segment(url) };
    let page = Session::default().get(url)?.text();
    let scripts = || html::tags(&page, "script").map(|s| s.inner("script"));
    let script = scripts()
        .find(|s| s.contains("ideoooolink"))
        .or_else(|| scripts().find(|s| s.contains("ideoolink")))
        .ok_or("ERROR: requeries script not found")?;
    let expires = regex_lite::Regex::new(r"(&expires\S+)'").map_err(|e| format!("ERROR: {e}"))?;
    let last = expires.captures_iter(script).last().ok_or("ERROR: Download link not found")?;
    Ok(link(format!("https://streamtape.com/get_video?id={id}{}", &last[1])))
}

const FILELIONS: &[&str] = &[
    "filelions.co",
    "filelions.live",
    "filelions.to",
    "filelions.site",
    "cabecabean.lol",
    "filelions.online",
    "mycloudz.cc",
];

pub fn filelions_and_streamwish(url: &str) -> Out<Files> {
    let host = web::host(url).unwrap_or_default();
    let origin = origin(url);
    let (setting, api) = if FILELIONS.iter().any(|x| host.contains(x)) {
        ("filelion_api", "https://vidhideapi.com")
    } else {
        ("streamwish_api", "https://api.streamwish.com")
    };
    let key = match config::get(setting) {
        Some(Setting::Text(key)) if !key.is_empty() => key,
        _ => return Err(format!("ERROR: API is not provided get it from {origin}")),
    };
    let mut code = last_segment(url);
    let mut quality = "";
    if ["_o", "_h", "_n", "_l"].iter().any(|q| code.trim().ends_with(q))
        && let Some((file, q)) = code.rsplit_once('_')
    {
        (code, quality) = (file, q);
    }
    let query = web::query(&[("key", &key), ("file_code", code), ("hls", "1")]);
    let answer = json(&Session::default().get(&format!("{api}/api/file/direct_link?{query}"))?)?;
    if answer["status"].as_i64() != Some(200) {
        return Err(format!("ERROR: {}", py(&answer["msg"])));
    }
    let versions = answer["result"]["versions"].as_array().cloned().unwrap_or_default();
    if versions.is_empty() {
        return Err("ERROR: File Not Found".into());
    }
    let mut error = String::from("\nProvide a quality to download the video\nAvailable Quality:");
    for version in &versions {
        let name = str_of(version, "name").unwrap_or_default();
        if name == quality {
            return Ok(link(str_of(version, "url").unwrap_or_default()));
        }
        error.push_str(match name {
            "l" => "\nLow",
            "n" => "\nNormal",
            "o" => "\nOriginal",
            "h" => "\nHD",
            _ => "",
        });
        error.push_str(&format!(" <code>{origin}/{code}_{name}</code>"));
    }
    Err(format!("ERROR: {error}"))
}

pub fn streamvid(url: &str) -> Out<Files> {
    let url = format!("{}/d/{}", origin(url), last_segment(url));
    let mut session = Session::default();
    let page = session.get(&url)?.text();
    if ["_o", "_h", "_n", "_l"].iter().any(|q| url.trim().ends_with(q)) {
        let form = html::find(&page, "form", "id", "F1").ok_or("ERROR: No inputs found")?;
        if html::tags(form.inner("form"), "input").next().is_none() {
            return Err("ERROR: No inputs found".into());
        }
        let fields = Fields::of(html::tags(form.inner("form"), "input"));
        let page = session.post_form(&url, &fields.pairs())?.text();
        let script =
            html::tags(&page, "script").map(|s| s.inner("script")).find(|s| s.contains("document.location.href"));
        let Some(script) = script else {
            let alert = html::find(&page, "div", "class", "alert alert-danger").and_then(|d| d.text_node("div", 2));
            return Err(alert.map_or_else(|| "ERROR: direct link script not found!".into(), |e| format!("ERROR: {e}")));
        };
        let found = capture(r#"document\.location\.href="(.*)""#, script, 1);
        return found.map(link).ok_or_else(|| "ERROR: direct link not found! in the script".into());
    }
    if let Some(versions) = html::find(&page, "div", "id", "dl_versions") {
        let links: Vec<_> = html::tags(versions.inner("div"), "a")
            .filter_map(|a| Some((a.attr("href")?, a.text_node("a", 2)?)))
            .collect();
        if !links.is_empty() {
            let mut error = String::from("\nProvide a quality to download the video\nAvailable Quality:");
            for (href, quality) in links {
                error.push_str(&format!("\n{} <code>{href}</code>", quality.trim()));
            }
            return Err(format!("ERROR: {error}"));
        }
    }
    match html::find(&page, "div", "class", "not-found-text") {
        Some(div) => Err(format!("ERROR: {}", div.text())),
        None => Err("ERROR: Something went wrong".into()),
    }
}

pub fn streamhub(url: &str) -> Out<Files> {
    let url = format!("{}/d/{}", origin(url), last_segment(url));
    let mut session = Session::default();
    let page = session.get(&url)?.text();
    let form = html::find(&page, "form", "name", "F1").ok_or("ERROR: No inputs found")?;
    if html::tags(form.inner("form"), "input").next().is_none() {
        return Err("ERROR: No inputs found".into());
    }
    let fields = Fields::of(html::tags(form.inner("form"), "input"));
    session.header("Referer", &url);
    std::thread::sleep(Duration::from_secs(1));
    let page = session.send(form_request(&url, &fields.pairs()))?.text();
    if let Some(found) = html::attr_of(&page, "a", "class", "btn btn-primary btn-go downloadbtn", "href") {
        return Ok(link(found));
    }
    match html::find(&page, "div", "class", "alert alert-danger").and_then(|d| d.text_node("div", 2)) {
        Some(error) => Err(format!("ERROR: {error}")),
        None => Err("ERROR: direct link not found!".into()),
    }
}

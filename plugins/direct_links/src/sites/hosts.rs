//! File hosts whose page, or one form post, gives the link.

use std::time::Duration;

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use rmlx_plugin_api::http::{Method, Request};

use super::capture;
use crate::out::{Files, link, with_headers};
use crate::web::{self, Out, Session, json, last_segment, query_param, str_of};
use crate::{cookies, html};

/// `direct_link_generator.py:724-752`.
pub fn mediafile(url: &str) -> Out<Files> {
    let mut session = Session::default();
    let page = session.get(url)?.text();
    let Some(download) = capture(r"href='([^']+)'", &page, 1) else {
        return Err("ERROR: Unable to find link data".into());
    };
    std::thread::sleep(Duration::from_secs(60));
    let page = session.send(Request::get(&download).header("Referer", url))?.text();
    let Some(post) = capture(r"showFileInformation(.*);", &page, 1) else {
        return Err("ERROR: Unable to find post value".into());
    };
    let post = post.replace(['(', ')'], "");
    let details = web::form_request("https://mediafile.cc/account/ajax/file_details", &[("u", &post), ("p", "true")]);
    let answer = json(&Session::default().send(details.header("X-Requested-With", "XMLHttpRequest"))?)?;
    let html = str_of(&answer, "html").ok_or("ERROR: 'html'")?;
    let links = regex_lite::Regex::new(r#"https://[^\s"']+"#).map_err(|e| format!("ERROR: {e}"))?;
    let token = links.find_iter(html).map(|m| m.as_str()).filter(|l| l.contains("download_token")).nth(1);
    token.map(link).ok_or_else(|| "ERROR: list index out of range".into())
}

/// `817-825`. WZML-X calls `html.xapth`, a typo that fails every osdn link; this looks the link up as meant.
pub fn osdn(url: &str) -> Out<Files> {
    let page = Session::default().get(url)?.text();
    let found = html::attr_of(&page, "a", "class", "mirror_link", "href").ok_or("ERROR: Direct link not found")?;
    Ok(link(format!("https://osdn.net{found}")))
}

/// `844-854`. The host follows the redirect itself, so a `HEAD` gives where it ends.
pub fn github(url: &str) -> Out<Files> {
    if capture(r"\bhttps?://.*github\.com.*releases\S+", url, 0).is_none() {
        return Err("No GitHub Releases links found".into());
    }
    let response = Session::default().send(Request::new(Method::Head, url))?;
    if response.url == url {
        return Err("ERROR: Can't extract the link".into());
    }
    Ok(link(response.url))
}

/// `857-882`, with `hxfile.txt` in the plugin's data folder.
pub fn hxfile(url: &str) -> Out<Files> {
    let jar = cookies::file("hxfile.txt").ok_or("ERROR: hxfile.txt (cookies) Not Found!")?;
    let mut session = Session::default();
    for (_, name, value) in cookies::netscape(&jar) {
        session.cookie(name, value);
    }
    let url = url.trim();
    let url = url.strip_suffix(".html").unwrap_or(url);
    let page = session.post_form(url, &[("op", "download2"), ("id", last_segment(url))])?.text();
    match html::attr_of(&page, "a", "class", "btn btn-dow", "href") {
        Some(found) => Ok(with_headers(found, &[("Referer", url)])),
        None => Err("ERROR: Direct download link not found".into()),
    }
}

/// `921-928`.
pub fn pixeldrain(url: &str) -> Out<Files> {
    let code = last_segment(url.trim_end_matches('/')).split('?').next().unwrap_or("");
    let cdn = Session::default().get("https://cdn.pixeldrain.eu.cc/").map_err(|_| "ERROR: Direct link not found")?;
    Ok(link(format!("{}{code}", cdn.url)))
}

/// `948-959`.
pub fn racaty(url: &str) -> Out<Files> {
    let mut session = Session::default();
    let url = session.get(url)?.url;
    let page = session.post_form(&url, &[("op", "download2"), ("id", last_segment(&url))])?.text();
    let found = html::attr_of(&page, "a", "id", "uniqueExpirylink", "href").ok_or("ERROR: Direct link not found")?;
    Ok(link(found))
}

/// `1036-1051`, with the errors Python names.
pub fn solidfiles(url: &str) -> Out<Files> {
    const AGENT: &str = "Mozilla/5.0 (Macintosh; Intel Mac OS X 10_9_4) AppleWebKit/537.36 (KHTML, like Gecko) \
                         Chrome/36.0.1985.125 Safari/537.36";
    let page = Session::default().send(Request::get(url).header("User-Agent", AGENT))?.text();
    let options = capture(r"viewerOptions', (.*?)\);", &page, 1).ok_or("ERROR: AttributeError")?;
    let options: serde_json::Value = serde_json::from_str(&options).map_err(|_| "ERROR: JSONDecodeError")?;
    str_of(&options, "downloadUrl").map(link).ok_or_else(|| "ERROR: KeyError".into())
}

/// `1054-1079`.
pub fn krakenfiles(url: &str) -> Out<Files> {
    let mut session = Session::default();
    let page = session.get(url)?.text();
    let action = html::attr_of(&page, "form", "id", "dl-form", "action").ok_or("ERROR: Unable to find post link.")?;
    let token = html::attr_of(&page, "input", "id", "dl-token", "value");
    let token = token.ok_or("ERROR: Unable to find token for post.")?;
    let answer = session
        .post_form(&format!("https://krakenfiles.com{action}"), &[("token", &token)])
        .and_then(|response| json(&response))
        .map_err(|e| format!("{e} While send post request"))?;
    if str_of(&answer, "status") != Some("ok") {
        return Err("ERROR: Unable to find download after post request".into());
    }
    str_of(&answer, "url").map(link).ok_or_else(|| "ERROR: KeyError".into())
}

/// `1082-1091`.
pub fn uploadee(url: &str) -> Out<Files> {
    let page = Session::default().get(url)?.text();
    let found = html::attr_of(&page, "a", "id", "d_l", "href").ok_or("ERROR: Direct Link not found")?;
    Ok(link(found))
}

/// `1515-1529`.
pub fn akmfiles(url: &str) -> Out<Files> {
    let page = Session::default().post_form(url, &[("op", "download2"), ("id", last_segment(url))])?.text();
    let found = html::tags(&page, "a").find(|a| a.attr("class").is_some_and(|c| c.contains("btn btn-dow")));
    found.and_then(|a| a.attr("href")).map(link).ok_or_else(|| "ERROR: Direct link not found".into())
}

/// `2356-2367`: no request, the download link and its referer.
pub fn tmpsend(url: &str) -> Out<Files> {
    let path = web::path(url);
    let id = if path.contains("thank-you") || path.contains("download") {
        query_param(url, "d").unwrap_or_else(|| "None".into())
    } else {
        match path.trim_matches('/') {
            "" => return Err("ERROR: Invalid URL format".into()),
            id => id.to_owned(),
        }
    };
    let referer = format!("https://tmpsend.com/thank-you?d={id}");
    Ok(with_headers(format!("https://tmpsend.com/download?d={id}"), &[("Referer", &referer)]))
}

/// `2370-2383`.
pub fn qiwi(url: &str) -> Out<Files> {
    let page = Session::default().get(url)?.text();
    let name = html::find(&page, "h1", "class", "page_TextHeading__VsM7r").ok_or("ERROR: File not found")?.text();
    let ext = name.rsplit('.').next().unwrap_or("");
    Ok(link(format!("https://spyderrock.com/{}.{ext}", last_segment(url))))
}

/// `2420-2431`: the first script holds the link in base64.
pub fn berkasdrive(url: &str) -> Out<Files> {
    let page = Session::default().get(url)?.text();
    let script = html::tags(&page, "script").next().map(|s| s.inner("script")).unwrap_or("");
    let encoded = script.split('"').nth(1).filter(|s| !s.is_empty()).ok_or("ERROR: File Not Found!")?;
    let decoded = STANDARD.decode(encoded).map_err(|_| "ERROR: binascii.Error")?;
    Ok(link(String::from_utf8_lossy(&decoded).into_owned()))
}

//! Cloud drives and transfer services.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use plugin_kit::py;
use rmlx_plugin_api::config::{self, Value as Setting};
use rmlx_plugin_api::http::{Method, Request};
use serde_json::{Value, json as object};

use super::capture;
use crate::html;
use crate::out::{Files, Folder, link, with_headers};
use crate::web::{self, Out, Session, json, query_param, str_of};

fn json_request(url: &str, body: &Value) -> Request {
    Request::post(url).header("Content-Type", "application/json").body(body.to_string())
}

/// `direct_link_generator.py:828-841`. WZML-X hands back "No Yandex.Disk links found" as the link itself; here it
/// keeps the link.
pub fn yandex_disk(url: &str) -> Out<Files> {
    let found =
        capture(r"\b(https?://(yadi\.sk|disk\.yandex\.(com|ru))\S+)", url, 1).ok_or("No Yandex.Disk links found")?;
    let api =
        format!("https://cloud-api.yandex.net/v1/disk/public/resources/download?public_key={}", web::encode(&found));
    let answer = json(&Session::default().get(&api)?)?;
    str_of(&answer, "href").map(link).ok_or_else(|| "ERROR: File not found/Download limit reached".into())
}

/// `885-918`.
pub fn onedrive(url: &str) -> Out<Files> {
    const BOUNDARY: &str = "6b1b1a3c-0f4e-4d6f-9a51-2f0f1c3a9d7e";
    let mut session = Session::default();
    let url = session.get(url)?.url;
    if !url.contains('?') {
        return Err("ERROR: Unable to find link_data".into());
    }
    let id = query_param(&url, "resid").ok_or("ERROR: folder id not found")?;
    let key = query_param(&url, "authkey").ok_or("ERROR: authkey not found")?;
    let drive = id.split('!').next().unwrap_or_default();
    let api = format!(
        "https://api.onedrive.com/v1.0/drives/{drive}/items/{id}?$select=id,@content.downloadUrl&ump=1&authKey={key}"
    );
    let body = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data;name=data\r\nPrefer: Migration=EnableRedirect;\
         FailOnMigratedFiles\r\nX-HTTP-Method-Override: GET\r\nContent-Type: application/json\r\n\r\n--{BOUNDARY}--"
    );
    let request = Request::get(&api).header("Content-Type", &format!("multipart/form-data;boundary={BOUNDARY}"));
    let answer = json(&session.send(request.body(body))?)?;
    str_of(&answer, "@content.downloadUrl").map(link).ok_or_else(|| "ERROR: Direct link not found".into())
}

/// `2345-2353`.
pub fn pcloud(url: &str) -> Out<Files> {
    let page = Session::default().get(url)?.text();
    let found = capture(r".downloadlink.:..(https:.*)..", &page, 1).ok_or("ERROR: Direct link not found")?;
    Ok(link(found.replace(r"\/", "/")))
}

/// `375-394`, without Chrome's TLS fingerprint (H5). The mirror is where a `HEAD` on the refresh link ends, as the
/// host follows redirects itself.
pub fn sourceforge(url: &str) -> Out<Files> {
    let url = match url.trim_end_matches('/') {
        trimmed if trimmed.ends_with("/download") => url.to_owned(),
        trimmed => format!("{trimmed}/download"),
    };
    let referer = format!("{}/", url.rsplitn(3, '/').last().unwrap_or_default());
    let mut session = Session::default();
    let page = session.send(Request::get(&url).header("Referer", &referer))?.text();
    let refresh = html::tags(&page, "meta")
        .filter(|m| m.attr("http-equiv").is_some())
        .filter_map(|m| m.attr("content"))
        .find(|c| c.contains("url=http"))
        .ok_or("ERROR: File Not Found")?;
    let target = refresh.split_once("url=").map_or("", |(_, t)| t);
    let mirror = session.send(Request::new(Method::Head, target).header("Referer", &url))?.url;
    if mirror == target {
        return Err("ERROR: File Not Found".into());
    }
    Ok(link(mirror))
}

/// `1493-1512`.
pub fn wetransfer(url: &str) -> Out<Files> {
    let mut session = Session::default();
    let url = session.get(url)?.url;
    let mut parts = url.rsplit('/');
    let (hash, id) = (parts.next().unwrap_or_default(), parts.next().unwrap_or_default());
    let body = object!({"security_hash": hash, "intent": "entire_transfer"});
    let request = json_request(&format!("https://wetransfer.com/api/v4/transfers/{id}/download"), &body);
    let answer = json(&session.send(request)?)?;
    if let Some(found) = str_of(&answer, "direct_link") {
        return Ok(link(found));
    }
    match (answer.get("message"), answer.get("error")) {
        (Some(message), _) => Err(format!("ERROR: {}", py(message))),
        (_, Some(error)) => Err(format!("ERROR: {}", py(error))),
        _ => Err("ERROR: cannot find direct link".into()),
    }
}

/// `2434-2528`.
pub fn swisstransfer(link_: &str) -> Out<Files> {
    const AGENT: &str = "Mozilla/5.0";
    let re = regex_lite::Regex::new(r"^https://www\.swisstransfer\.com/d/([\w-]+)(?:::(\w+))?").ok();
    let Some(found) = re.as_ref().and_then(|re| re.captures(link_)) else {
        return Err(format!("ERROR: Invalid SwissTransfer link format {link_}"));
    };
    let id = found[1].to_owned();
    let password = found.get(2).map_or("", |m| m.as_str()).to_owned();
    let mut details =
        Request::get(&format!("https://www.swisstransfer.com/api/links/{id}")).header("User-Agent", AGENT);
    details = if password.is_empty() {
        details.header("Content-Type", "application/json")
    } else {
        details.header("Authorization", &STANDARD.encode(&password))
    };
    let response = details.send().map_err(web::net)?;
    if response.status != 200 {
        return Err(format!("ERROR: Error fetching file details {}, {}", response.status, response.text()));
    }
    let answer: Value = serde_json::from_slice(&response.body)
        .map_err(|_| format!("ERROR: Error parsing JSON response {}", response.text()))?;
    let data = &answer["data"];
    let (container, host) = (str_of(data, "containerUUID"), str_of(data, "downloadHost"));
    let (Some(container), Some(host), Some(files)) = (container, host, data["container"]["files"].as_array()) else {
        return Err("ERROR: Error parsing file details".into());
    };
    let token = |file: &str| -> Out<String> {
        let body = object!({"password": password, "containerUUID": container, "fileUUID": file});
        let request = json_request("https://www.swisstransfer.com/api/generateDownloadToken", &body);
        let response = request.header("User-Agent", AGENT).send().map_err(web::net)?;
        if response.status != 200 {
            return Err(format!("ERROR: Error generating download token {}, {}", response.status, response.text()));
        }
        Ok(response.text().trim().replace('"', ""))
    };
    let headers = [("User-Agent", AGENT)];
    if let [file] = files.as_slice() {
        let file = str_of(file, "UUID").unwrap_or_default();
        let url = format!("https://{host}/api/download/{id}/{file}?token={}", token(file)?);
        return Ok(with_headers(url, &headers));
    }
    let mut folder = Folder::new(&headers);
    for file in files {
        let uuid = str_of(file, "UUID").unwrap_or_default();
        let token = token(uuid)?;
        if token.is_empty() {
            continue;
        }
        let url = format!("https://{host}/api/download/{id}/{uuid}?token={token}");
        folder.add("", str_of(file, "fileName").unwrap_or_default(), &url, file["fileSizeInBytes"].as_u64());
    }
    Ok(folder.finish())
}

/// `2531-2562`, through the plugin's setting `instadl_api`; a host other than the default must be in `net:`.
pub fn instagram(url: &str) -> Out<Files> {
    let api = match config::get("instadl_api") {
        Some(Setting::Text(api)) if !api.is_empty() => api,
        _ => "https://instagramcdn.vercel.app".into(),
    };
    let api = format!("{}/api/video?postUrl={}", api.trim_end_matches('/'), web::encode(url));
    let response = Session::default().get(&api)?;
    if response.status >= 400 {
        return Err(format!("ERROR: {} Error for url: {api}", response.status));
    }
    let answer = json(&response)?;
    let video = (str_of(&answer, "status") == Some("success")).then(|| str_of(&answer["data"], "videoUrl")).flatten();
    video.map(link).ok_or_else(|| "ERROR: Failed to retrieve video URL.".into())
}

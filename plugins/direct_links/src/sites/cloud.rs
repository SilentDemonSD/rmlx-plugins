//! Cloud drives and transfer services. `yandex_disk`, `onedrive`, `pcloud`, `sourceforge`: one file each;
//! `wetransfer`: a whole transfer; `swisstransfer`: each file, with a password when it has one; `transfer`: a
//! SwissTransfer link's ID and password; `answered`: a site's answer, cut for an error; `instagram`: a video through
//! the API in `instadl_api`; `json_request`: a POST with a JSON body.

use base64::Engine;
use base64::engine::general_purpose::STANDARD;
use plugin_kit::{clip, py};
use rmlx_plugin_api::config::{self, Value as Setting};
use rmlx_plugin_api::http::{Request, Response};
use serde_json::{Value, json as object};

use super::capture;
use crate::html;
use crate::out::{Files, Folder, link, with_headers};
use crate::web::{self, Out, Session, json, query_param, str_of};

fn answered(response: &Response) -> String {
    clip(&response.text(), 200, "...")
}

fn transfer(link: &str) -> Option<(String, String)> {
    let re = regex_lite::Regex::new(r"^https://www\.swisstransfer\.com/d/([\w-]+)(?:::(.+))?").ok()?;
    let found = re.captures(link)?;
    Some((found[1].to_owned(), found.get(2).map_or("", |m| m.as_str()).to_owned()))
}

fn json_request(url: &str, body: &Value) -> Request {
    Request::post(url).header("Content-Type", "application/json").body(body.to_string())
}

pub fn yandex_disk(url: &str) -> Out<Files> {
    let found =
        capture(r"\b(https?://(yadi\.sk|disk\.yandex\.(com|ru))\S+)", url, 1).ok_or("No Yandex.Disk links found")?;
    let api =
        format!("https://cloud-api.yandex.net/v1/disk/public/resources/download?public_key={}", web::encode(&found));
    let answer = json(&Session::default().get(&api)?)?;
    str_of(&answer, "href").map(link).ok_or_else(|| "ERROR: File not found/Download limit reached".into())
}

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

pub fn pcloud(url: &str) -> Out<Files> {
    let page = Session::default().get(url)?.text();
    let found = capture(r".downloadlink.:..(https:.*)..", &page, 1).ok_or("ERROR: Direct link not found")?;
    Ok(link(found.replace(r"\/", "/")))
}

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
    let response = session.send(Request::get(target).header("Referer", &url).no_follow())?;
    web::location(&response).map(link).ok_or_else(|| "ERROR: File Not Found".into())
}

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

pub fn swisstransfer(link_: &str) -> Out<Files> {
    const AGENT: &str = "Mozilla/5.0";
    let Some((id, password)) = transfer(link_) else {
        return Err(format!("ERROR: Invalid SwissTransfer link format {link_}"));
    };
    let mut details =
        Request::get(&format!("https://www.swisstransfer.com/api/links/{id}")).header("User-Agent", AGENT);
    details = if password.is_empty() {
        details.header("Content-Type", "application/json")
    } else {
        details.header("Authorization", &STANDARD.encode(&password))
    };
    let response = details.send().map_err(web::net)?;
    if response.status != 200 {
        return Err(format!("ERROR: Error fetching file details {}, {}", response.status, answered(&response)));
    }
    let answer: Value = serde_json::from_slice(&response.body)
        .map_err(|_| format!("ERROR: Error parsing JSON response {}", answered(&response)))?;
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
            let (status, text) = (response.status, answered(&response));
            return Err(format!("ERROR: Error generating download token {status}, {text}"));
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

#[cfg(test)]
mod tests {
    use super::transfer;

    #[test]
    fn a_password_keeps_its_symbols() {
        let found = transfer("https://www.swisstransfer.com/d/ab-1::p@ss w:rd!");
        assert_eq!(found, Some(("ab-1".into(), "p@ss w:rd!".into())));
    }
}

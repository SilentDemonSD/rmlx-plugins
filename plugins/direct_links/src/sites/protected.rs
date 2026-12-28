//! Hosts that take a password as `link::password`. `fichier`: 1fichier links, with its wait and password messages;
//! `easyupload`: EasyUpload links, with a captcha token; `captcha_token`: trades the captcha's anchor token for a
//! response token.

use rmlx_plugin_api::http::Request;

use super::{PASSWORD, capture};
use crate::html;
use crate::out::{Files, link};
use crate::web::{self, Out, Session, json, last_segment, str_of};

pub fn fichier(link_: &str) -> Out<Files> {
    if capture(r"^.*1fichier\.com/\?.+", link_, 0).is_none() {
        return Err("ERROR: The link you entered is wrong!".into());
    }
    let (url, password) = web::password(link_);
    let mut session = Session::default();
    let response = match password {
        Some(password) => session.post_form(url, &[("pass", password)])?,
        None => session.send(Request::post(url))?,
    };
    if response.status == 404 {
        return Err("ERROR: File not found/The link you entered is wrong!".into());
    }
    let page = response.text();
    if let Some(found) = html::attr_of(&page, "a", "class", "ok btn-general btn-orange", "href") {
        return Ok(link(found));
    }
    let warnings: Vec<String> =
        html::tags(&page, "div").filter(|d| d.is("class", "ct_warn")).map(|d| d.text()).collect();
    let wait = |text: &str| {
        let minutes = text.split_whitespace().find(|w| !w.is_empty() && w.bytes().all(|b| b.is_ascii_digit()));
        match minutes {
            Some(n) => format!("ERROR: 1fichier is on a limit. Please wait {n} minute."),
            None => "ERROR: 1fichier is on a limit. Please wait a few minutes/hour.".into(),
        }
    };
    match warnings.as_slice() {
        [] => Err("ERROR: Error trying to generate Direct Link from 1fichier!".into()),
        [_, _, last] => {
            let last = last.to_lowercase();
            Err(if last.contains("you must wait") {
                wait(&last)
            } else if last.contains("protect access") {
                format!("ERROR:\n{PASSWORD}")
            } else {
                "ERROR: Failed to generate Direct Link from 1fichier!".into()
            })
        }
        [_, _, second, last] => Err(if second.to_lowercase().contains("you must wait") {
            wait(second)
        } else if last.to_lowercase().contains("bad password") {
            "ERROR: The password you entered is wrong!".into()
        } else {
            "ERROR: Error trying to generate Direct Link from 1fichier!".into()
        }),
        _ => Err("ERROR: Error trying to generate Direct Link from 1fichier!".into()),
    }
}

const RECAPTCHA: &[(&str, &str)] = &[
    ("k", "6LfWajMdAAAAAGLXz_nxz2tHnuqa-abQqC97DIZ3"),
    ("ar", "1"),
    ("co", "aHR0cHM6Ly9lYXN5dXBsb2FkLmlvOjQ0Mw.."),
    ("hl", "en"),
    ("v", "0hCdE87LyjzAkFO5Ff-v7Hj1"),
    ("size", "invisible"),
    ("cb", "c3o1vbaxbmwe"),
];

pub fn easyupload(link_: &str) -> Out<Files> {
    let (url, password) = web::password(link_);
    let password = password.unwrap_or("");
    let mut session = Session::default();
    let page = session.get(url)?.text();
    let locked = html::tags(&page, "h6").any(|h| h.text().contains("Password Protected"));
    if locked && password.is_empty() {
        return Err(format!("ERROR:\n{PASSWORD}"));
    }
    let action = capture(r"https://eu(?:[1-9][0-9]?|100)\.easyupload\.io/action\.php", &page, 0)
        .ok_or("ERROR: Failed to get server for EasyUpload Link")?;
    session.header("Referer", "https://easyupload.io/");
    let captcha = captcha_token(&mut session)?.ok_or("ERROR: Captcha token not found")?;
    let form = [
        ("type", "download-token"),
        ("url", last_segment(url)),
        ("value", password),
        ("captchatoken", &captcha),
        ("method", "regular"),
    ];
    let answer = json(&session.post_form(&action, &form)?)?;
    if let Some(found) = str_of(&answer, "download_link") {
        return Ok(link(found));
    }
    match answer.get("data") {
        Some(data) => Err(format!("ERROR: Failed to generate direct link due to {}", plugin_kit::py(data))),
        None => Err("ERROR: Failed to generate direct link from EasyUpload.".into()),
    }
}

fn captcha_token(session: &mut Session) -> Out<Option<String>> {
    const API: &str = "https://www.google.com/recaptcha/api2";
    let anchor = session.get(&format!("{API}/anchor?{}", web::query(RECAPTCHA)))?.text();
    let Some(token) = html::attr_of(&anchor, "input", "id", "recaptcha-token", "value") else { return Ok(None) };
    let mut params = RECAPTCHA.to_vec();
    params.extend([("c", token.as_str()), ("reason", "q")]);
    let reload = session.send(Request::post(&format!("{API}/reload?{}", web::query(&params))))?.text();
    Ok(capture(r#""rresp","(.*?)""#, &reload, 1))
}

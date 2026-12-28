//! What the uploaders share. `Params`: the host's settings for this upload; `scrub`, `fail`, `send`: keep secrets out
//! of errors; `layout`: sorts a task's files into folders; `put_file`, `post_form`: send a file as a body or a
//! multipart form; `retry`: three tries with growing waits; `check_cancelled`: stops a cancelled task; `links_page`: a
//! Telegraph page of links; `total`: the job's size in bytes.

use std::fmt::Display;
use std::time::{Duration, SystemTime, UNIX_EPOCH};

use rmlx_plugin_api::fs::{self, Folder, Mode};
use rmlx_plugin_api::http::{Request, Response};
use rmlx_plugin_api::task;
use rmlx_plugin_api::types::{Error, ErrorKind, TaskFile};
use serde_json::{Value, json};

const PART: &str = "rmlx-upload.part";

pub struct Params(serde_json::Map<String, Value>);

impl Params {
    #[must_use]
    pub fn parse(destination: Option<&str>) -> Self {
        Self(destination.and_then(|d| serde_json::from_str(d).ok()).unwrap_or_default())
    }

    #[must_use]
    pub fn text(&self, key: &str) -> &str {
        self.0.get(key).and_then(Value::as_str).unwrap_or("")
    }

    #[must_use]
    pub fn flag(&self, key: &str) -> bool {
        match self.0.get(key) {
            Some(Value::Bool(b)) => *b,
            Some(Value::String(text)) => matches!(text.as_str(), "true" | "True" | "1"),
            _ => false,
        }
    }
}

#[must_use]
pub fn scrub(text: &str, secrets: &[&str]) -> String {
    let mut out = text.to_owned();
    for secret in secrets.iter().filter(|s| !s.is_empty()) {
        out = out.replace(secret, "…");
    }
    out.chars().take(300).collect::<String>().replace(['<', '>'], "")
}

pub fn fail(detail: impl Display, secrets: &[&str]) -> Error {
    Error::failed("plugin_failed", scrub(&detail.to_string(), secrets))
}

fn scrub_error(mut error: Error, secrets: &[&str]) -> Error {
    error.detail = scrub(&error.detail, secrets);
    error.args = error.args.into_iter().map(|(k, v)| (k, scrub(&v, secrets))).collect();
    error
}

pub fn send(request: Request, secrets: &[&str]) -> Result<Response, Error> {
    request.send().map_err(|e| scrub_error(e, secrets))
}

pub fn http_error(response: &Response, secrets: &[&str]) -> Error {
    fail(format!("HTTP {}: {}", response.status, response.text()), secrets)
}

pub struct Layout<'a> {
    pub single: bool,
    pub folder: String,
    pub entries: Vec<Entry<'a>>,
}

pub struct Entry<'a> {
    pub file: &'a TaskFile,
    pub name: &'a str,
    pub dirs: Vec<&'a str>,
}

#[must_use]
pub fn layout<'a>(files: &'a [TaskFile], name: &str) -> Layout<'a> {
    let mut paths: Vec<(&TaskFile, Vec<&str>)> = files.iter().map(|f| (f, f.path.split('/').collect())).collect();
    paths.sort_by(|a, b| a.0.path.cmp(&b.0.path));
    let single = match paths.as_slice() {
        [only] => only.1.len() == 1,
        _ => false,
    };
    let firsts: Vec<&str> = paths.iter().filter_map(|(_, parts)| parts.first().copied()).collect();
    let top = firsts.first().copied().filter(|_| {
        !single
            && paths.iter().all(|(_, parts)| parts.len() >= 2)
            && firsts.iter().all(|f| Some(*f) == firsts.first().copied())
    });
    let entries = paths
        .into_iter()
        .map(|(file, parts)| {
            let (name, rest) = parts.split_last().map_or(("", &[][..]), |(n, d)| (*n, d));
            let dirs =
                if top.is_some() { rest.get(1..).map(<[&str]>::to_vec).unwrap_or_default() } else { rest.to_vec() };
            Entry { file, name, dirs }
        })
        .collect();
    Layout { single, folder: top.map(str::to_owned).unwrap_or_else(|| name.into()), entries }
}

#[must_use]
pub fn dotted(name: &str) -> String {
    name.replace(' ', ".")
}

pub fn put_file(request: Request, file: &TaskFile, secrets: &[&str]) -> Result<Response, Error> {
    let handle = fs::open(Folder::Task, &file.path, Mode::Read)?;
    let out = send(request.file(handle), secrets);
    fs::close(handle);
    out
}

pub fn post_form(
    request: Request,
    fields: &[(&str, &str)],
    file_field: &str,
    file_name: &str,
    file: &TaskFile,
    secrets: &[&str],
) -> Result<Response, Error> {
    let (content_type, head, tail) = multipart_head(fields, file_field, file_name);
    let out = fs::open(Folder::Task, PART, Mode::Write).and_then(|part| {
        let built = write_part(part, &head, &tail, file);
        fs::close(part);
        built?;
        let handle = fs::open(Folder::Task, PART, Mode::Read)?;
        let sent = send(request.header("Content-Type", &content_type).file(handle), secrets);
        fs::close(handle);
        sent
    });
    let _ = fs::remove(Folder::Task, PART);
    out
}

fn write_part(part: fs::FileHandle, head: &[u8], tail: &[u8], file: &TaskFile) -> Result<(), Error> {
    fs::write(part, head)?;
    let handle = fs::open(Folder::Task, &file.path, Mode::Read)?;
    let copied = loop {
        let chunk = match fs::read(handle, 1 << 20) {
            Ok(chunk) => chunk,
            Err(e) => break Err(e),
        };
        if chunk.is_empty() {
            break Ok(());
        }
        if let Err(e) = fs::write(part, &chunk) {
            break Err(e);
        }
    };
    fs::close(handle);
    copied?;
    fs::write(part, tail)
}

#[must_use]
pub fn multipart_head(fields: &[(&str, &str)], file_field: &str, file_name: &str) -> (String, Vec<u8>, Vec<u8>) {
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let boundary = format!("rmlx-{:024x}", nanos & 0xffff_ffff_ffff_ffff_ffff_ffff);
    let escape = |text: &str| text.replace('"', "%22").replace('\r', "%0D").replace('\n', "%0A");
    let mut head = Vec::new();
    for (key, value) in fields {
        head.extend_from_slice(
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"\r\n\r\n{}\r\n",
                escape(key),
                escape(value)
            )
            .as_bytes(),
        );
    }
    head.extend_from_slice(
        format!(
            "--{boundary}\r\nContent-Disposition: form-data; name=\"{}\"; filename=\"{}\"\r\nContent-Type: application/octet-stream\r\n\r\n",
            escape(file_field),
            escape(file_name)
        )
        .as_bytes(),
    );
    let tail = format!("\r\n--{boundary}--\r\n").into_bytes();
    (format!("multipart/form-data; boundary={boundary}"), head, tail)
}

fn cancelled() -> Error {
    Error {
        kind: ErrorKind::Cancelled,
        key: "plugin_failed".into(),
        args: Vec::new(),
        detail: "the task was cancelled".into(),
    }
}

pub fn retry<T>(mut attempt: impl FnMut() -> Result<T, Error>) -> Result<T, Error> {
    for wait in [Duration::from_secs(4), Duration::from_secs(8)] {
        if task::cancelled() {
            return Err(cancelled());
        }
        if let Ok(value) = attempt() {
            return Ok(value);
        }
        std::thread::sleep(wait);
    }
    if task::cancelled() {
        return Err(cancelled());
    }
    attempt()
}

pub fn check_cancelled() -> Result<(), Error> {
    if task::cancelled() { Err(cancelled()) } else { Ok(()) }
}

pub fn links_page(title: &str, links: &[(String, String)]) -> Result<String, Error> {
    let nodes = links
        .iter()
        .enumerate()
        .map(|(i, (name, url))| {
            json!({"tag": "p", "children": [format!("{}. ", i + 1), {"tag": "a", "attrs": {"href": url}, "children": [name]}]})
        })
        .collect::<Vec<_>>();
    let path = crate::telegraph::create_page(title, &nodes)?;
    Ok(format!("https://telegra.ph/{path}"))
}

#[must_use]
pub fn total(files: &[TaskFile]) -> u64 {
    files.iter().map(|f| f.size).sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn scrub_hides_secrets_and_html_and_cuts() {
        assert_eq!(scrub("k=TOPSECRET&x=1", &["TOPSECRET", ""]), "k=…&x=1");
        assert_eq!(scrub("<b>HTTP 500</b>", &["500"]), "bHTTP …/b");
        assert_eq!(scrub(&"x".repeat(400), &["x"]), "…".repeat(300));
    }

    #[test]
    fn multipart_head_builds_preamble_and_trailer() {
        let (kind, head, tail) = multipart_head(&[("path", "a/b"), ("name", "q")], "file", "a b.bin");
        let boundary = kind.strip_prefix("multipart/form-data; boundary=").unwrap().to_owned();
        assert!(boundary.starts_with("rmlx-") && boundary.len() == 29);
        let head = String::from_utf8(head).unwrap();
        assert_eq!(
            head,
            format!(
                "--{boundary}\r\nContent-Disposition: form-data; name=\"path\"\r\n\r\na/b\r\n\
                 --{boundary}\r\nContent-Disposition: form-data; name=\"name\"\r\n\r\nq\r\n\
                 --{boundary}\r\nContent-Disposition: form-data; name=\"file\"; filename=\"a b.bin\"\r\n\
                 Content-Type: application/octet-stream\r\n\r\n"
            )
        );
        assert_eq!(tail, format!("\r\n--{boundary}--\r\n").into_bytes().as_slice());
    }
}

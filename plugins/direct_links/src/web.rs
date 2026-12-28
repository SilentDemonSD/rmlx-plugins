//! Requests and URLs for the sites. `Session`: carries headers and cookies from answer to request; `form_request`,
//! `query`, `encode`: build forms and queries; `net`: a request error as text; `location`: a redirect's full target;
//! `json`, `str_of`, `size_of`: read answers; `password`: splits `link::password`; `host`, `path`, `last_segment`,
//! `query_param`, `decode`, `join`: take links and paths apart.

use rmlx_plugin_api::http::{Request, Response};
use rmlx_plugin_api::log::{Level, log};
use rmlx_plugin_api::types::{Error, ErrorKind};
use serde_json::Value;

pub type Out<T> = Result<T, String>;

pub const USER_AGENT: &str = "Mozilla/5.0 (Windows NT 10.0; Win64; x64; rv:122.0) Gecko/20100101 Firefox/122.0";

#[derive(Debug)]
pub struct Session {
    headers: Vec<(String, String)>,
    cookies: Vec<(String, String)>,
}

impl Default for Session {
    fn default() -> Self {
        Self { headers: vec![("User-Agent".into(), USER_AGENT.into())], cookies: Vec::new() }
    }
}

impl Session {
    pub fn header(&mut self, name: &str, value: &str) {
        self.headers.retain(|(n, _)| !n.eq_ignore_ascii_case(name));
        self.headers.push((name.into(), value.into()));
    }

    pub fn cookie(&mut self, name: &str, value: &str) {
        self.cookies.retain(|(n, _)| n != name);
        self.cookies.push((name.into(), value.into()));
    }

    pub fn get(&mut self, url: &str) -> Out<Response> {
        self.send(Request::get(url))
    }

    pub fn post_form(&mut self, url: &str, fields: &[(&str, &str)]) -> Out<Response> {
        self.send(form_request(url, fields))
    }

    pub fn send(&mut self, mut request: Request) -> Out<Response> {
        for (name, value) in &self.headers {
            if !request.headers.iter().any(|(n, _)| n.eq_ignore_ascii_case(name)) {
                request.headers.push((name.clone(), value.clone()));
            }
        }
        if !self.cookies.is_empty() {
            request.headers.push(("Cookie".into(), cookie_header(&self.cookies)));
        }
        let response = request.send().map_err(net)?;
        for (name, value) in &response.headers {
            if name.eq_ignore_ascii_case("set-cookie")
                && let Some((name, value)) = value.split(';').next().and_then(|pair| pair.split_once('='))
            {
                self.cookie(name.trim(), value.trim());
            }
        }
        Ok(response)
    }
}

fn cookie_header(cookies: &[(String, String)]) -> String {
    cookies.iter().map(|(n, v)| format!("{n}={v}")).collect::<Vec<_>>().join("; ")
}

pub fn form_request(url: &str, fields: &[(&str, &str)]) -> Request {
    Request::post(url).header("Content-Type", "application/x-www-form-urlencoded").body(query(fields))
}

pub fn query(fields: &[(&str, &str)]) -> String {
    fields.iter().map(|(k, v)| format!("{}={}", encode(k), encode(v))).collect::<Vec<_>>().join("&")
}

pub fn encode(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    for byte in text.bytes() {
        match byte {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(byte as char),
            _ => out.push_str(&format!("%{byte:02X}")),
        }
    }
    out
}

pub fn net(error: Error) -> String {
    log(Level::Warn, &error.detail);
    let name = match error.kind {
        ErrorKind::Timeout => "ReadTimeout",
        ErrorKind::Refused => "Refused",
        ErrorKind::TooLarge => "TooLarge",
        ErrorKind::Cancelled => "Cancelled",
        ErrorKind::NotFound | ErrorKind::Failed => "ConnectionError",
    };
    format!("ERROR: {name}")
}

pub fn location(response: &Response) -> Option<String> {
    let (_, to) = response.headers.iter().find(|(name, _)| name.eq_ignore_ascii_case("location"))?;
    let to = to.trim();
    if to.is_empty() || to.contains("://") {
        return (!to.is_empty()).then(|| to.into());
    }
    let (scheme, rest) = response.url.split_once("://")?;
    let authority = rest.split(['/', '?', '#']).next()?;
    Some(match to.strip_prefix("//") {
        Some(target) => format!("{scheme}://{target}"),
        None if to.starts_with('/') => format!("{scheme}://{authority}{to}"),
        None => {
            format!("{scheme}://{authority}{}/{to}", path(&response.url).rsplit_once('/').map_or("", |(dir, _)| dir))
        }
    })
}

pub fn json(response: &Response) -> Out<Value> {
    serde_json::from_slice(&response.body).map_err(|_| "ERROR: JSONDecodeError".into())
}

pub fn str_of<'a>(value: &'a Value, key: &str) -> Option<&'a str> {
    value.get(key).and_then(Value::as_str)
}

pub fn size_of(value: &Value) -> Option<u64> {
    value.as_u64().or_else(|| value.as_f64().map(|f| f as u64)).or_else(|| value.as_str()?.parse().ok())
}

pub fn password(link: &str) -> (&str, Option<&str>) {
    let mut parts = link.rsplit("::");
    match (parts.next(), parts.next()) {
        (Some(password), Some(url)) => (url, Some(password)),
        _ => (link, None),
    }
}

pub fn last_segment(url: &str) -> &str {
    url.rsplit('/').next().unwrap_or(url)
}

pub fn host(url: &str) -> Option<String> {
    let rest = url.split_once("://")?.1;
    let authority = rest.split(['/', '?', '#']).next()?;
    let host = authority.rsplit('@').next()?;
    let host = if host.starts_with('[') { host.split(']').next()?.trim_start_matches('[') } else { host };
    let host = host.split(':').next()?;
    (!host.is_empty()).then(|| host.to_ascii_lowercase())
}

pub fn join(base: &str, name: &str) -> String {
    if base.is_empty() { name.into() } else { format!("{base}/{name}") }
}

pub fn path(url: &str) -> &str {
    let rest = url.split_once("://").map_or(url, |(_, rest)| rest);
    let rest = rest.split(['?', '#']).next().unwrap_or("");
    rest.find('/').map_or("", |at| &rest[at..])
}

pub fn query_param(url: &str, name: &str) -> Option<String> {
    let query = url.split_once('?')?.1.split('#').next()?;
    query.split('&').filter_map(|pair| pair.split_once('=')).find(|(k, _)| *k == name).map(|(_, v)| decode_query(v))
}

pub fn decode(segment: &str) -> String {
    decode_query(&segment.replace('+', "%2B"))
}

fn decode_query(value: &str) -> String {
    let bytes = value.as_bytes();
    let mut out = Vec::with_capacity(bytes.len());
    let mut i = 0;
    while i < bytes.len() {
        let hex = bytes.get(i + 1..i + 3).and_then(|h| u8::from_str_radix(std::str::from_utf8(h).ok()?, 16).ok());
        match (bytes[i], hex) {
            (b'+', _) => out.push(b' '),
            (b'%', Some(byte)) => {
                out.push(byte);
                i += 2;
            }
            (byte, _) => out.push(byte),
        }
        i += 1;
    }
    String::from_utf8_lossy(&out).into_owned()
}

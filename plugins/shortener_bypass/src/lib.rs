//! ouo.io and ouo.press short links (`url_shortener_bypass.py`). The target goes back as a folder of one link, so the
//! other resolvers take it next and it stays the link when none does (`direct_link_generator.py:151-158`).

use std::time::Duration;

use plugin_kit::form;
use rmlx_plugin_api::http::{Request, Response};
use rmlx_plugin_api::resolver::{Guest, export_resolver};
use rmlx_plugin_api::types::{Error, ErrorKind, Resolution, Resolved, Source};

const OUO: [&str; 2] = ["ouo.io", "ouo.press"];
const USER_AGENT: &str =
    "Mozilla/5.0 (Windows NT 10.0; Win64; x64) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/136.0.0.0 Safari/537.36";

struct ShortenerBypass;

/// The engine fails the task with a detail starting `ERROR:`, as WZML-X's `DirectDownloadLinkException`.
fn fail(message: impl Into<String>) -> Error {
    Error::failed("plugin_failed", message.into())
}

fn host(url: &str) -> Option<String> {
    let authority = url.split_once("://")?.1.split(['/', '?', '#']).next()?;
    let host = authority.rsplit_once('@').map_or(authority, |(_, host)| host);
    Some(host.split(':').next()?.to_ascii_lowercase())
}

/// The value of the first `<input>` named `_token` (`url_shortener_bypass.py:10-29`).
fn csrf(html: &str) -> String {
    let attr = |tag: &str, name: &str| -> Option<String> {
        let mut rest = tag;
        while let Some(at) = rest.find(&format!("{name}=\"")) {
            let bounded = rest[..at].chars().next_back().is_none_or(|c| !c.is_alphanumeric() && c != '_');
            rest = &rest[at + name.len() + 2..];
            if bounded {
                return rest.split('"').next().map(str::to_owned);
            }
        }
        None
    };
    html.split("<input")
        .skip(1)
        .filter_map(|tag| tag.split('>').next())
        .find(|tag| attr(tag, "name").as_deref() == Some("_token"))
        .and_then(|tag| attr(tag, "value"))
        .unwrap_or_default()
}

/// One session's cookies, carried by hand as `curl_cffi`'s session does.
#[derive(Default)]
struct Session(Vec<(String, String)>);

impl Session {
    fn send(&mut self, request: Request) -> Result<Response, Error> {
        let cookie = self.0.iter().map(|(k, v)| format!("{k}={v}")).collect::<Vec<_>>().join("; ");
        let mut request = request.header("User-Agent", USER_AGENT).timeout(Duration::from_secs(30));
        if !cookie.is_empty() {
            request = request.header("Cookie", &cookie);
        }
        let response = request.send().map_err(|e| match e.kind {
            ErrorKind::Cancelled => e,
            _ => fail(format!("ERROR: ouo bypass failed: {}", e.detail)),
        })?;
        for (_, value) in response.headers.iter().filter(|(k, _)| k.eq_ignore_ascii_case("set-cookie")) {
            let Some((name, value)) = value.split(';').next().and_then(|pair| pair.split_once('=')) else { continue };
            self.0.retain(|(k, _)| k != name.trim());
            self.0.push((name.trim().into(), value.trim().into()));
        }
        Ok(response)
    }
}

fn post(url: &str, referer: &str, fields: &[(&str, &str)]) -> Request {
    Request::post(url)
        .header("Content-Type", "application/x-www-form-urlencoded")
        .header("Origin", "https://ouo.io")
        .header("Referer", referer)
        .body(form(fields))
}

/// GET the landing page, POST `/go/<id>`, POST `/xreallcygo/<id>`, whose redirect is the target
/// (`url_shortener_bypass.py:32-98`).
fn ouo(link: &str) -> Result<String, Error> {
    let normalized = link.replace("ouo.press", "ouo.io");
    let (scheme, rest) = normalized.split_once("://").ok_or_else(|| fail("ERROR: Invalid URL"))?;
    let (netloc, path) = rest.split_once('/').unwrap_or((rest, ""));
    let short_id = path.split(['?', '#']).next().unwrap_or_default().rsplit('/').next().unwrap_or_default();
    if short_id.is_empty() {
        return Err(fail("ERROR: ouo: empty id segment"));
    }
    let base = format!("{scheme}://{netloc}");
    let (go_url, final_url) = (format!("{base}/go/{short_id}"), format!("{base}/xreallcygo/{short_id}"));
    let blocked = || fail("ERROR: ouo.io blocked the request (403)");
    let mut session = Session::default();

    let first = session.send(Request::get(&normalized))?;
    if first.status == 403 {
        return Err(blocked());
    }
    let token = csrf(&first.text());
    if token.is_empty() {
        return Err(fail(format!("ERROR: ouo: _token not found on initial page (status={})", first.status)));
    }
    let go = session.send(post(&go_url, &normalized, &[("_token", &token), ("x-token", ""), ("v-token", "vm")]))?;
    match go.status {
        403 => return Err(blocked()),
        200 => {}
        status => return Err(fail(format!("ERROR: ouo: /go/ status {status}"))),
    }
    let token = csrf(&go.text());
    if token.is_empty() {
        return Err(fail("ERROR: ouo: _token not found on /go/ page"));
    }
    let last = session.send(post(&final_url, &go_url, &[("_token", &token), ("x-token", "")]).no_follow())?;
    let location = last.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case("location")).map_or("", |(_, v)| v);
    if last.status != 302 || location.is_empty() {
        return Err(fail(format!("ERROR: ouo: /xreallcygo/ status {} (location='{location}')", last.status)));
    }
    Ok(location.to_owned())
}

impl Guest for ShortenerBypass {
    fn accepts(source: Source) -> Option<u8> {
        let Source::Url(url) = source else { return None };
        // First, as WZML-X tries a shortener before every other generator.
        host(&url).filter(|host| OUO.iter().any(|d| host.contains(d))).map(|_| u8::MAX)
    }

    fn resolve(source: Source) -> Result<Resolution, Error> {
        let Source::Url(url) = source else { return Err(fail("ERROR: Invalid URL")) };
        Ok(Resolution { resolved: Resolved::Folder(vec![ouo(&url)?]), release: None })
    }

    fn release(_: String) {}
}

export_resolver!(ShortenerBypass);

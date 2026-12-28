//! The `/mediainfo` command, which reads files itself with revelo. `mediainfo`: takes a replied file or a link;
//! `file_name`: a link's last part without its query; `fetch`: a link's first 10 MB; `read_all`: the replied file, or
//! its start when it's large; `report`: the media report as text; `sections`: splits it under headings; `page`: puts it
//! on a Telegraph page.

use std::time::Duration;

use plugin_kit::telegraph::{self, Node, br, tag, text};
use rmlx_plugin_api::command::{Guest, export_command};
use rmlx_plugin_api::fs;
use rmlx_plugin_api::http::Request;
use rmlx_plugin_api::types::{Attachment, ButtonPress, Error, FileHandle, Invocation, Reply, Response};

const HELP: &str = "<b>By replying to media:</b>\n<code>/mediainfo or /mi [media]</code>\n\n<b>By reply/sending download link:</b>\n<code>/mediainfo or /mi [link]</code>";
const USER_AGENT: &str = "Mozilla/5.0 (Linux; Android 12; 2201116PI) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/107.0.0.0 Mobile Safari/537.36";
const LINK_HEAD: u64 = 10_000_000;
const SECTIONS: [(&str, &str); 5] = [("General", "🗒"), ("Video", "🎞"), ("Audio", "🔊"), ("Text", "🔠"), ("Menu", "🗃")];

struct MediaInfo;

fn file_name(link: &str) -> Option<&str> {
    let bare = link.split(['?', '#']).next()?;
    bare.rsplit_once('/').map(|(_, name)| name).filter(|name| !name.is_empty())
}

fn fetch(link: &str) -> Result<(Vec<u8>, String, u64), Error> {
    let name =
        file_name(link).ok_or_else(|| Error::failed("plugin_failed", "'NoneType' object has no attribute 'group'"))?;
    let response = Request::get(link)
        .header("user-agent", USER_AGENT)
        .header("Range", &format!("bytes=0-{}", LINK_HEAD - 1))
        .timeout(Duration::from_secs(60))
        .send()?;
    if response.status >= 400 {
        return Err(Error::failed("plugin_failed", format!("the link answered HTTP {}", response.status)));
    }
    let header = |name: &str| response.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v);
    let total = header("content-range").and_then(|range| range.rsplit_once('/')?.1.parse().ok());
    let size = total.or_else(|| header("content-length")?.parse().ok()).unwrap_or(0);
    let mut body = response.body;
    body.truncate(LINK_HEAD as usize);
    Ok((body, name.into(), size))
}

fn read_all(file: FileHandle, size: u64) -> Result<Vec<u8>, Error> {
    let limit = if size <= 50_000_000 { usize::MAX } else { 5 << 20 };
    let mut bytes = Vec::with_capacity(size.min(LINK_HEAD) as usize);
    while bytes.len() < limit {
        let chunk = fs::read(file, 1 << 20)?;
        if chunk.is_empty() {
            break;
        }
        bytes.extend_from_slice(&chunk);
    }
    bytes.truncate(limit);
    Ok(bytes)
}

fn report(bytes: &[u8], name: &str) -> String {
    let path = format!("mediainfo/{name}");
    match revelo::Metadata::from_bytes(bytes) {
        Some(meta) => revelo_export::to_text(meta.streams(), &path),
        None => format!("General\n{:<41}: {path}\nFile size\n", "Complete name"),
    }
}

fn sections(out: &str, size: u64, nodes: &mut Vec<Node>) {
    let size_line = format!("File size                                 : {:.2} MiB", size as f64 / (1024.0 * 1024.0));
    let mut pre: Option<String> = None;
    for line in out.split('\n').map(|l| l.trim_end_matches('\r')) {
        if let Some((_, emoji)) = SECTIONS.iter().find(|(section, _)| line.starts_with(section)) {
            if let Some(body) = pre.take() {
                nodes.extend([tag("pre", vec![text(body)]), br()]);
            }
            nodes.extend([tag("h4", vec![text(format!("{emoji} {}", line.replace("Text", "Subtitle")))]), br()]);
            pre = Some(String::new());
            continue;
        }
        let line = if line.starts_with("File size") { size_line.clone() } else { line.to_owned() };
        match &mut pre {
            Some(body) => {
                body.push_str(&line);
                body.push('\n');
            }
            None => nodes.push(text(line + "\n")),
        }
    }
    nodes.extend([tag("pre", pre.map(text).into_iter().collect()), br()]);
}

fn page(bytes: &[u8], name: &str, size: u64) -> Result<String, Error> {
    let mut nodes = vec![tag("h4", vec![text(format!("📌 {name}"))]), br(), br()];
    sections(&report(bytes, name), size, &mut nodes);
    telegraph::create_page("MediaInfo X", &nodes)
}

fn mediainfo(link: Option<&str>, attachment: Option<Attachment>) -> Result<String, Error> {
    let (bytes, name, size) = match (link, attachment) {
        (Some(link), _) => fetch(link)?,
        (None, Some(Attachment { file, name, size })) => (read_all(file, size)?, name, size),
        (None, None) => return Err(Error::failed("plugin_failed", "no media")),
    };
    page(&bytes, &name, size)
}

fn reply(text: impl Into<String>) -> Reply {
    plugin_kit::reply(text, Vec::new(), None)
}

impl Guest for MediaInfo {
    fn invoke(invocation: Invocation) -> Result<Reply, Error> {
        let link = invocation.args.split_whitespace().next();
        if link.is_none() && invocation.attachment.is_none() {
            return Ok(reply(HELP));
        }
        Ok(match mediainfo(link, invocation.attachment) {
            Ok(path) => reply(format!("<b>MediaInfo:</b>\n\n➲ <b>Link :</b> https://graph.org/{path}")),
            Err(error) => {
                reply(format!("MediaInfo Stopped due to {}", rmlx_plugin_api::markup::Text::plain(&error.detail)))
            }
        })
    }

    fn press(_: ButtonPress) -> Result<Response, Error> {
        Ok(Response { toast: None, alert: false, actions: Vec::new() })
    }
}

export_command!(MediaInfo);

#[cfg(test)]
mod tests {
    use super::{file_name, report, sections};

    #[test]
    fn a_links_query_and_fragment_are_not_part_of_its_name() {
        assert_eq!(file_name("https://files.test/v/Dune.mkv?token=a/b#t"), Some("Dune.mkv"));
        assert_eq!(file_name("https://files.test/v/?id=1"), None);
    }

    #[test]
    fn a_real_mkv_reads_as_the_mediainfo_cli_does() {
        let out = report(include_bytes!("../tests/sample.mkv"), "sample.mkv");
        let mut nodes = Vec::new();
        sections(&out, 3 << 20, &mut nodes);
        let page = serde_json::Value::from(nodes).to_string();
        for line in [
            "Complete name                            : mediainfo/sample.mkv\\nFormat                                   : Matroska",
            "File size                                 : 3.00 MiB",
            "🎞 Video",
            "Format                                   : AVC",
            "🔊 Audio",
            "Format                                   : AAC",
            "🔠 Subtitle",
            "CodecID                                  : S_TEXT/UTF8",
        ] {
            assert!(page.contains(line), "{line} not in {page}");
        }
    }
}

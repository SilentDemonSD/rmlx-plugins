//! `/mediainfo` (`/mi`): runs `mediainfo` on a replied file or the first 10 MB of a link, and puts its sections on a
//! Telegraph page (`plugins/mediainfo/mediainfo.py`).

use std::time::{Duration, SystemTime, UNIX_EPOCH};

use plugin_kit::telegraph::{self, Node, br, tag, text};
use rmlx_plugin_api::command::{Guest, export_command};
use rmlx_plugin_api::fs::{self, Folder, Mode};
use rmlx_plugin_api::http::Request;
use rmlx_plugin_api::run::{self, Arg};
use rmlx_plugin_api::types::{Attachment, ButtonPress, Error, FileHandle, Invocation, ProgressSpec, Reply, Response};

const HELP: &str = "<b>By replying to media:</b>\n<code>/mediainfo or /mi [media]</code>\n\n<b>By reply/sending download link:</b>\n<code>/mediainfo or /mi [link]</code>";
const USER_AGENT: &str = "Mozilla/5.0 (Linux; Android 12; 2201116PI) AppleWebKit/537.36 (KHTML, like Gecko) Chrome/107.0.0.0 Mobile Safari/537.36";
/// The first chunk WZML-X reads of a link (`mediainfo.py:36`).
const LINK_HEAD: u64 = 10_000_000;
const SECTIONS: [(&str, &str); 5] = [("General", "🗒"), ("Video", "🎞"), ("Audio", "🔊"), ("Text", "🔠"), ("Menu", "🗃")];

struct MediaInfo;

/// A link's first [`LINK_HEAD`] bytes in the plugin's data folder: the file, its name, the size the server gave and
/// the data file's own name.
fn fetch(link: &str) -> Result<(FileHandle, String, u64, String), Error> {
    let name = link.rsplit_once('/').map(|(_, name)| name).filter(|name| !name.is_empty());
    let name = name.ok_or_else(|| Error::failed("plugin_failed", "'NoneType' object has no attribute 'group'"))?;
    // ponytail: a server that ignores Range answers whole, and more than the host's 16 MiB response limit fails.
    let response = Request::get(link)
        .header("user-agent", USER_AGENT)
        .header("Range", &format!("bytes=0-{}", LINK_HEAD - 1))
        .timeout(Duration::from_secs(60))
        .send()?;
    let header = |name: &str| response.headers.iter().find(|(k, _)| k.eq_ignore_ascii_case(name)).map(|(_, v)| v);
    let total = header("content-range").and_then(|range| range.rsplit_once('/')?.1.parse().ok());
    let size = total.or_else(|| header("content-length")?.parse().ok()).unwrap_or(0);
    let nanos = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default().as_nanos();
    let local = format!("link-{nanos}");
    let file = fs::open(Folder::PluginData, &local, Mode::Write)?;
    let body = &response.body[..response.body.len().min(LINK_HEAD as usize)];
    fs::write(file, body)?;
    fs::close(file);
    Ok((fs::open(Folder::PluginData, &local, Mode::Read)?, name.into(), size, local))
}

/// WZML-X's `parseinfo` (`mediainfo.py:69-91`) as nodes: a heading per section, its lines in a `pre`. The file's
/// path shows as `mediainfo/<name>`, as WZML-X's relative path did, never the bot's own folders.
fn sections(out: &str, size: u64, name: &str, nodes: &mut Vec<Node>) {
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
        let line = if line.starts_with("File size") {
            size_line.clone()
        } else if let Some((label, _)) = line.split_once(':').filter(|_| line.starts_with("Complete name")) {
            format!("{label}: mediainfo/{name}")
        } else {
            line.to_owned()
        };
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

fn page(file: FileHandle, name: &str, size: u64) -> Result<String, Error> {
    let out = run::spawn("mediainfo", &[Arg::File(file)], &ProgressSpec::None, Some(60_000))?;
    let out = String::from_utf8_lossy(&out.stdout);
    let mut nodes = vec![tag("h4", vec![text(format!("📌 {name}"))]), br(), br()];
    if !out.is_empty() {
        sections(&out, size, name, &mut nodes);
    }
    telegraph::create_page("MediaInfo X", &nodes)
}

fn mediainfo(link: Option<&str>, attachment: Option<Attachment>) -> Result<String, Error> {
    let Some(link) = link else {
        let Attachment { file, name, size } = attachment.ok_or_else(|| Error::failed("plugin_failed", "no media"))?;
        return page(file, &name, size);
    };
    let (file, name, size, local) = fetch(link)?;
    let path = page(file, &name, size);
    fs::close(file);
    let _ = fs::remove(Folder::PluginData, &local);
    path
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
    use super::sections;

    #[test]
    fn sections_hide_the_bots_path_and_name_subtitles() {
        let out = "General\nComplete name  : /srv/bot/data/tmp/a.mkv\nFile size  : 1 KiB\n\nText #1\nFormat : UTF-8\n";
        let mut nodes = Vec::new();
        sections(out, 3 << 20, "a.mkv", &mut nodes);
        let page = serde_json::Value::from(nodes).to_string();
        let general = "Complete name  : mediainfo/a.mkv\\nFile size                                 : 3.00 MiB";
        assert!(page.contains(general), "{page}");
        assert!(page.contains("🔠 Subtitle #1") && !page.contains("/srv/bot"), "{page}");
    }
}

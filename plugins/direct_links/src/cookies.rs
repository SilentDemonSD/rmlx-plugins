//! Cookie files the owner puts in the plugin's data folder (`data/plugins/direct_links/`), as WZML-X reads
//! `hxfile.txt` and `terabox.txt` from the bot's folder.

use rmlx_plugin_api::fs::{self, Folder, Mode};

/// The file's text, or `None` when it isn't there.
pub fn file(name: &str) -> Option<String> {
    let handle = fs::open(Folder::PluginData, name, Mode::Read).ok()?;
    let mut bytes = Vec::new();
    while let Ok(chunk) = fs::read(handle, 64 * 1024) {
        if chunk.is_empty() {
            break;
        }
        bytes.extend(chunk);
    }
    fs::close(handle);
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

/// A Netscape `cookies.txt` as `(domain, name, value)`; `#HttpOnly_` lines count, other `#` lines don't.
pub fn netscape(text: &str) -> Vec<(&str, &str, &str)> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim_end_matches('\r');
            let line = line.strip_prefix("#HttpOnly_").unwrap_or(line);
            if line.is_empty() || line.starts_with('#') {
                return None;
            }
            let mut fields = Vec::with_capacity(7);
            let mut rest = line.trim_start();
            while fields.len() < 6 {
                let end = rest.find(char::is_whitespace)?;
                fields.push(&rest[..end]);
                rest = rest[end..].trim_start();
            }
            Some((fields[0], fields[5], rest))
        })
        .collect()
}

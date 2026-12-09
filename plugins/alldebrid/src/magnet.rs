//! Magnets and `.torrent` files (`alldebrid_resolver.py:170-504`): uploaded, polled until AllDebrid has them, then
//! each file unlocked. A failure deletes the magnet; after a success the handle goes back through `release`.

use std::time::{Duration, Instant};

use plugin_kit::quote;
use rmlx_plugin_api::config::{self, Value as Setting};
use rmlx_plugin_api::log::{Level, log};
use rmlx_plugin_api::task;
use rmlx_plugin_api::types::{DirectFile, Error};
use serde_json::Value;

use super::{API, api_error, call, fail, number, post, text};

const API_41: &str = "https://api.alldebrid.com/v4.1";
const POLL: Duration = Duration::from_secs(5);
const MAX_DURATION: Duration = Duration::from_secs(7200);
const READY: u64 = 4;

/// `27-43`: the failed states and their labels.
fn failed(code: u64) -> Option<&'static str> {
    Some(match code {
        5 => "Upload failed",
        6 | 9 => "Internal error",
        7 => "Not downloaded (timeout)",
        8 => "File too big",
        10 => "Download timeout (72h)",
        11 => "Deleted by hoster",
        12 | 13 => "Processing failed",
        14 => "Tracker error - no peers/seeders",
        15 => "No peers - torrent is dead",
        _ => return None,
    })
}

type Done = (Vec<DirectFile>, Option<String>);

/// `470-485`, `218-255`: the magnet as given, then canonical, then its bare infohash, while AllDebrid calls it
/// invalid.
pub fn magnet(magnet: &str) -> Result<Done, Error> {
    super::key()?;
    if magnet.is_empty() {
        return Err(fail("ERROR: empty magnet URI"));
    }
    let mut candidates: Vec<String> = Vec::new();
    for candidate in [magnet.trim().to_owned(), canonical(magnet), infohash(magnet).unwrap_or_default()] {
        if !candidate.is_empty() && !candidates.contains(&candidate) {
            candidates.push(candidate);
        }
    }
    let mut entry = Err(fail("ERROR: AllDebrid magnet upload failed for unknown reason"));
    for (i, candidate) in candidates.iter().enumerate() {
        entry =
            post(&format!("{API}/magnet/upload"), &[("magnets[]", candidate)]).and_then(|data| first(&data, "magnets"));
        let retry = entry.as_ref().is_err_and(|e| e.detail.contains("MAGNET_INVALID_"));
        if !retry || i + 1 == candidates.len() {
            break;
        }
        log(Level::Warn, "AllDebrid magnet upload failed, retrying with normalized magnet");
    }
    let entry = entry?;
    wait(&entry, text(entry.get("name")).unwrap_or("torrent"))
}

/// `488-504`, `258-277`. The bot hands over the bytes without their file name.
pub fn torrent(bytes: Vec<u8>) -> Result<Done, Error> {
    const BOUNDARY: &str = "rmlx-alldebrid-7f3c9a1e";
    let mut body = format!(
        "--{BOUNDARY}\r\nContent-Disposition: form-data; name=\"files[]\"; filename=\"file.torrent\"\r\n\
         Content-Type: application/x-bittorrent\r\n\r\n"
    )
    .into_bytes();
    body.extend_from_slice(&bytes);
    body.extend_from_slice(format!("\r\n--{BOUNDARY}--\r\n").as_bytes());
    let kind = format!("multipart/form-data; boundary={BOUNDARY}");
    let entry = call(&format!("{API}/magnet/upload/file"), &[], Some((&kind, body)), "")
        .and_then(|data| first(&data, "files"))?;
    wait(&entry, text(entry.get("name")).unwrap_or("torrent"))
}

/// `data[key][0]`, failing on its `error`.
fn first(data: &Value, key: &str) -> Result<Value, Error> {
    let entry = data.get(key).and_then(|list| list.get(0)).cloned();
    let entry = entry.ok_or_else(|| fail(format!("ERROR: AllDebrid returned no {} data", noun(key))))?;
    match entry.get("error") {
        Some(error) => Err(fail(format!("ERROR: {}", api_error(error, "")))),
        None => Ok(entry),
    }
}

fn noun(key: &str) -> &str {
    if key == "files" { "torrent" } else { "magnet" }
}

/// `289-298`: best effort.
pub fn delete(id: &str) {
    match post(&format!("{API}/magnet/delete"), &[("ids[]", id)]) {
        Ok(_) => log(Level::Info, &format!("Deleted AllDebrid magnet {id}")),
        Err(e) => log(Level::Warn, &format!("Failed to delete AllDebrid magnet {id}: {}", e.detail)),
    }
}

/// `359-468` from an uploaded entry: the magnet is deleted when anything fails.
fn wait(entry: &Value, name: &str) -> Result<Done, Error> {
    let id = number(entry.get("id"));
    if id == 0 {
        return Err(fail("ERROR: AllDebrid did not return a magnet id"));
    }
    let id = id.to_string();
    match ready_files(&id, name) {
        Ok(files) => Ok((files, Some(id))),
        Err(error) => {
            delete(&id);
            Err(error)
        }
    }
}

fn ready_files(id: &str, name: &str) -> Result<Vec<DirectFile>, Error> {
    let no_seed = match config::get("no_seed_timeout") {
        Some(Setting::Integer(seconds)) => Duration::from_secs(seconds.max(0).unsigned_abs()),
        _ => Duration::from_secs(180),
    };
    let start = Instant::now();
    let (mut stalled, mut last) = (None, 0);
    loop {
        if task::cancelled() {
            return Err(fail("ERROR: AllDebrid magnet cancelled by user"));
        }
        let status = post(&format!("{API_41}/magnet/status"), &[("id", id)])?;
        let status = match status.get("magnets") {
            Some(list @ Value::Array(_)) => list.get(0).cloned(),
            Some(one @ Value::Object(_)) => Some(one.clone()),
            _ => None,
        };
        let status = status.ok_or_else(|| fail(format!("ERROR: AllDebrid returned no status for magnet {id}")))?;
        let (code, seeders) = (number(status.get("statusCode")), number(status.get("seeders")));
        let (downloaded, size) = (number(status.get("downloaded")), number(status.get("size")));
        task::progress(downloaded, (size > 0).then_some(size));
        if code == READY {
            break;
        }
        if let Some(label) = failed(code) {
            return Err(fail(format!("ERROR: AllDebrid - {label} (code {code})")));
        }
        let now = Instant::now();
        if !no_seed.is_zero() && code == 1 && seeders == 0 && downloaded <= last {
            match stalled {
                None => stalled = Some(now),
                Some(since) if now - since >= no_seed => {
                    return Err(fail(format!("ERROR: AllDebrid no-seed timeout after {}s", no_seed.as_secs())));
                }
                Some(_) => {}
            }
        } else {
            stalled = None;
        }
        last = downloaded;
        if now - start >= MAX_DURATION {
            return Err(fail(format!("ERROR: AllDebrid magnet exceeded {}s", MAX_DURATION.as_secs())));
        }
        std::thread::sleep(POLL);
    }
    let data = post(&format!("{API}/magnet/files"), &[("id[]", id)])?;
    let entry = first(&data, "magnets")?;
    let mut raw = Vec::new();
    flatten(entry.get("files").and_then(Value::as_array).map(Vec::as_slice).unwrap_or_default(), "", &mut raw);
    if raw.is_empty() {
        return Err(fail("ERROR: AllDebrid returned no files for the magnet"));
    }
    let files: Vec<_> = raw.iter().filter_map(|file| unlocked(file, name)).collect();
    if files.is_empty() {
        return Err(fail("ERROR: AllDebrid could not unlock any of the magnet files"));
    }
    Ok(files)
}

/// A file of the magnet's tree: its folder, name, size and AllDebrid link.
struct Raw {
    folder: String,
    name: String,
    size: u64,
    link: String,
}

/// `195-215`.
fn flatten(nodes: &[Value], prefix: &str, out: &mut Vec<Raw>) {
    for node in nodes.iter().filter(|n| n.is_object()) {
        let name = text(node.get("n"));
        match node.get("e").and_then(Value::as_array) {
            Some(children) => {
                let prefix = name.map_or_else(|| prefix.to_owned(), |name| format!("{prefix}{name}/"));
                flatten(children, &prefix, out);
            }
            None => out.push(Raw {
                folder: prefix.trim_end_matches('/').to_owned(),
                name: name.unwrap_or("unknown").into(),
                size: number(node.get("s")),
                link: text(node.get("l")).unwrap_or_default().into(),
            }),
        }
    }
}

/// `310-344`, one at a time where WZML-X unlocks three at once. A file lands in `<magnet name>/<its folders>`, where
/// WZML-X makes its own name a folder too.
fn unlocked(file: &Raw, name: &str) -> Option<DirectFile> {
    if file.link.is_empty() {
        return None;
    }
    let data = post(&format!("{API}/link/unlock"), &[("link", &file.link)])
        .inspect_err(|e| log(Level::Warn, &format!("AllDebrid unlock failed for {}: {}", file.name, e.detail)))
        .ok()?;
    let url = text(data.get("link"))?;
    let size = number(data.get("filesize"));
    Some(DirectFile {
        url: url.into(),
        headers: Vec::new(),
        name: Some(text(data.get("filename")).unwrap_or(&file.name).into()),
        size: Some(if size > 0 { size } else { file.size }),
        path: Some(if file.folder.is_empty() { name.into() } else { format!("{name}/{}", file.folder) }),
    })
}

/// `170-178`: the lowercased hash of the first `xt=urn:btih:`.
fn infohash(magnet: &str) -> Option<String> {
    let query = magnet.split_once('?')?.1;
    query.split('&').filter_map(|pair| pair.split_once('=')).filter(|(k, _)| *k == "xt").find_map(|(_, xt)| {
        let xt = decode(xt);
        let hash = xt.get(..9).filter(|p| p.eq_ignore_ascii_case("urn:btih:")).map(|_| &xt[9..])?;
        let hash: String = hash.chars().take_while(char::is_ascii_alphanumeric).collect();
        (!hash.is_empty()).then(|| hash.to_ascii_lowercase())
    })
}

/// `181-192`.
fn canonical(magnet: &str) -> String {
    let Some(hash) = infohash(magnet) else { return magnet.into() };
    let query = magnet.split_once('?').map_or("", |(_, q)| q);
    let dn = query.split('&').filter_map(|pair| pair.split_once('=')).find(|(k, _)| *k == "dn").map(|(_, v)| decode(v));
    match dn.filter(|dn| !dn.is_empty()) {
        Some(dn) => format!("magnet:?xt=urn:btih:{hash}&dn={}", quote(&dn).replace('/', "%2F")),
        None => format!("magnet:?xt=urn:btih:{hash}"),
    }
}

/// `parse_qs`'s decoding: `+` is a space, `%XX` a byte.
fn decode(value: &str) -> String {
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

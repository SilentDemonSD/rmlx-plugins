//! Torrents Real-Debrid already has. `magnet`, `torrent`: add one, and hand it back unchanged when it isn't cached;
//! `cached`: selects every file and waits a few seconds for the torrent to be ready; `files`: a direct link for each
//! file, with its folder; `delete`: removes a torrent from the account.

use std::time::{Duration, Instant};

use plugin_kit::or;
use rmlx_plugin_api::http::Method;
use rmlx_plugin_api::log::{Level, log};
use rmlx_plugin_api::task;
use rmlx_plugin_api::types::{DirectFile, Error, Resolution, Resolved};
use serde_json::Value;

use crate::{call, fail, post, unrestrict};

const WAIT: Duration = Duration::from_secs(10);
const POLL: Duration = Duration::from_secs(1);
const PACE: Duration = Duration::from_millis(250);
const UNPACED: usize = 200;

pub fn magnet(magnet: String) -> Result<Resolution, Error> {
    let added = post("torrents/addMagnet", &[("magnet", &magnet)])?;
    finish(&added, Resolved::Magnet(magnet))
}

pub fn torrent(bytes: Vec<u8>) -> Result<Resolution, Error> {
    let added = call(Method::Put, "torrents/addTorrent", Some(("application/x-bittorrent", bytes.clone())))?;
    finish(&added, Resolved::Torrent(bytes))
}

pub fn delete(id: &str) {
    if let Err(e) = call(Method::Delete, &format!("torrents/delete/{id}"), None) {
        log(Level::Warn, &format!("failed to delete Real-Debrid torrent {id}: {}", e.detail));
    }
}

fn finish(added: &Value, original: Resolved) -> Result<Resolution, Error> {
    let id = added["id"].as_str().ok_or_else(|| fail("ERROR: Real-Debrid did not return a torrent id"))?;
    match cached(id) {
        Ok(Some(files)) => Ok(Resolution { resolved: Resolved::Direct(files), release: Some(id.into()) }),
        Ok(None) => {
            delete(id);
            log(Level::Info, "the torrent is not cached on Real-Debrid");
            Ok(Resolution { resolved: original, release: None })
        }
        Err(error) => {
            delete(id);
            Err(error)
        }
    }
}

fn cached(id: &str) -> Result<Option<Vec<DirectFile>>, Error> {
    let start = Instant::now();
    let mut selected = false;
    while start.elapsed() < WAIT {
        if task::cancelled() {
            return Err(fail("ERROR: cancelled"));
        }
        let info = call(Method::Get, &format!("torrents/info/{id}"), None)?;
        match info["status"].as_str().unwrap_or_default() {
            "downloaded" => return files(&info).map(Some),
            "waiting_files_selection" if !selected => {
                post(&format!("torrents/selectFiles/{id}"), &[("files", "all")])?;
                selected = true;
            }
            status @ ("magnet_error" | "error" | "virus" | "dead") => {
                return Err(fail(format!("ERROR: Real-Debrid torrent status: {}", status.replace('_', " "))));
            }
            _ => std::thread::sleep(POLL),
        }
    }
    Ok(None)
}

fn files(info: &Value) -> Result<Vec<DirectFile>, Error> {
    let title = or(&info["original_filename"], "torrent");
    let links: Vec<&str> = info["links"].as_array().into_iter().flatten().filter_map(Value::as_str).collect();
    let chosen = info["files"].as_array().into_iter().flatten().filter(|file| file["selected"].as_u64() == Some(1));
    let paths: Vec<&str> = chosen.filter_map(|file| file["path"].as_str()).collect();
    if let [link] = links[..] {
        return Ok(vec![unrestrict(link, None)?]);
    }
    if links.is_empty() {
        return Err(fail("ERROR: Real-Debrid returned no files for the torrent"));
    }
    let matched = paths.len() == links.len();
    let mut files = Vec::with_capacity(links.len());
    for (i, link) in links.iter().enumerate() {
        if task::cancelled() {
            return Err(fail("ERROR: cancelled"));
        }
        if links.len() > UNPACED {
            std::thread::sleep(PACE);
        }
        let folder = paths.get(i).filter(|_| matched).and_then(|path| path.trim_matches('/').rsplit_once('/'));
        let path = folder.map_or_else(|| title.clone(), |(folder, _)| format!("{title}/{folder}"));
        files.push(unrestrict(link, Some(path))?);
    }
    Ok(files)
}

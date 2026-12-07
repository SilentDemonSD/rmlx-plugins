//! speedtest.net's configuration and server list, as `speedtest-cli` 2.1.3 reads them (`get_config`,
//! `get_servers`, `get_closest_servers`).

use roxmltree::{Document, Node};

/// What the test needs from `speedtest-config.php`.
pub struct Config {
    pub lat: f64,
    pub lon: f64,
    ignore: Vec<u32>,
    /// `?threads=` of the server list.
    pub threads: u32,
    pub download_count: u32,
    pub download_length: f64,
    pub upload_sizes: Vec<u64>,
    pub upload_length: f64,
}

/// A server's attributes, as the card shows them.
#[derive(Debug, Clone, Default)]
pub struct Server {
    pub id: String,
    pub url: String,
    pub name: String,
    pub country: String,
    pub cc: String,
    pub sponsor: String,
    pub lat: String,
    pub lon: String,
    pub d: f64,
}

const UP_SIZES: [u64; 7] = [32768, 65536, 131072, 262144, 524288, 1_048_576, 7_340_032];

fn attr<T: std::str::FromStr>(node: Option<Node>, name: &str) -> Result<T, String> {
    let node = node.ok_or_else(|| format!("Malformed speedtest.net configuration: no {name}"))?;
    let value = node.attribute(name).unwrap_or_default();
    value.trim().parse().map_err(|_| format!("Malformed speedtest.net configuration: {name}={value:?}"))
}

pub fn config(xml: &str) -> Result<Config, String> {
    let doc = Document::parse(xml).map_err(|e| format!("Malformed speedtest.net configuration: {e}"))?;
    let find = |name| doc.descendants().find(|n| n.has_tag_name(name));
    let (server, download, upload, client) = (find("server-config"), find("download"), find("upload"), find("client"));
    let ratio: usize = attr(upload, "ratio")?;
    let max: u64 = attr(upload, "maxchunkcount")?;
    let sizes = UP_SIZES.get(ratio.saturating_sub(1)..).unwrap_or_default();
    let count = max.div_ceil(sizes.len().max(1) as u64);
    let ignore = server.and_then(|n| n.attribute("ignoreids")).unwrap_or_default();
    Ok(Config {
        lat: attr(client, "lat")?,
        lon: attr(client, "lon")?,
        ignore: ignore.split(',').filter_map(|id| id.trim().parse().ok()).collect(),
        threads: attr::<u32>(server, "threadcount")? * 2,
        download_count: attr(download, "threadsperurl")?,
        download_length: attr(download, "testlength")?,
        upload_sizes: sizes.iter().flat_map(|&size| std::iter::repeat_n(size, count as usize)).collect(),
        upload_length: attr(upload, "testlength")?,
    })
}

/// The great-circle distance in km (`speedtest.py:647-663`).
fn distance((lat1, lon1): (f64, f64), (lat2, lon2): (f64, f64)) -> f64 {
    let (dlat, dlon) = ((lat2 - lat1).to_radians(), (lon2 - lon1).to_radians());
    let a = (dlat / 2.0).sin().powi(2) + lat1.to_radians().cos() * lat2.to_radians().cos() * (dlon / 2.0).sin().powi(2);
    6371.0 * 2.0 * a.sqrt().atan2((1.0 - a).sqrt())
}

/// The five closest servers of a list, nearest first; `None` when the list doesn't parse.
pub fn closest(xml: &str, config: &Config) -> Option<Vec<Server>> {
    let doc = Document::parse(xml).ok()?;
    let mut servers: Vec<Server> = doc
        .descendants()
        .filter(|n| n.has_tag_name("server"))
        .filter(|n| n.attribute("id").and_then(|id| id.parse().ok()).is_none_or(|id: u32| !config.ignore.contains(&id)))
        .filter_map(|n| {
            let get = |name| n.attribute(name).unwrap_or_default().to_owned();
            let at = (get("lat").parse().ok()?, get("lon").parse().ok()?);
            Some(Server {
                d: distance((config.lat, config.lon), at),
                id: get("id"),
                url: get("url"),
                name: get("name"),
                country: get("country"),
                cc: get("cc"),
                sponsor: get("sponsor"),
                lat: get("lat"),
                lon: get("lon"),
            })
        })
        .collect();
    servers.sort_by(|a, b| a.d.total_cmp(&b.d));
    servers.truncate(5);
    Some(servers)
}

//! The `/speedtest` command, against speedtest.net. `test`: runs the whole test; `fetch_config`, `servers`: get the
//! settings and nearest servers; `best`: the server with the lowest latency; `measure`: sends requests until time runs
//! out and gives the speed up to the last one that finished; `counted`: sends one and gives its bytes; `share`: the
//! result image's address.

mod config;
mod render;

use std::time::{Duration, Instant};

use plugin_kit::reply;
use rmlx_plugin_api::command::{Guest, export_command};
use rmlx_plugin_api::http::Request;
use rmlx_plugin_api::log::{self, Level};
use rmlx_plugin_api::markup::Text;
use rmlx_plugin_api::types::{ButtonPress, Error, Invocation, Reply, Response};

use crate::config::{Config, Server, closest, config};
use crate::render::{Results, card, timestamp};

const CONFIG: &str = "https://www.speedtest.net/speedtest-config.php";
const LISTS: [&str; 4] = [
    "https://www.speedtest.net/speedtest-servers-static.php",
    "http://c.speedtest.net/speedtest-servers-static.php",
    "https://www.speedtest.net/speedtest-servers.php",
    "http://c.speedtest.net/speedtest-servers.php",
];
const SHARE: &str = "https://www.speedtest.net/api/api.php";
const DOWNLOAD_SIZES: [u32; 10] = [350, 500, 750, 1000, 1500, 2000, 2500, 3000, 3500, 4000];
const TIMEOUT: Duration = Duration::from_secs(10);
const NO_ANSWER: f64 = 3600.0;

struct Speedtest;

enum Fail {
    Config,
    Other(String),
}

const PING_TIMEOUT: Duration = Duration::from_secs(3);

fn get(url: &str) -> Request {
    Request::get(url).header("Cache-Control", "no-cache").timeout(TIMEOUT)
}

fn fetch_config() -> Result<Config, Fail> {
    let response = get(CONFIG).send().map_err(|_| Fail::Config)?;
    if response.status != 200 {
        return Err(Fail::Other(format!("speedtest.net configuration: HTTP {}", response.status)));
    }
    config(&response.text()).map_err(Fail::Other)
}

fn servers(config: &Config) -> Vec<Server> {
    LISTS
        .iter()
        .find_map(|list| {
            let response = get(&format!("{list}?threads={}", config.threads)).send().ok()?;
            (response.status == 200).then(|| closest(&response.text(), config)).flatten()
        })
        .unwrap_or_default()
}

fn dirname(url: &str) -> &str {
    url.rsplit_once('/').map_or(url, |(dir, _)| dir)
}

fn best(servers: Vec<Server>) -> Result<(Server, f64), Fail> {
    let mut best: Option<(Server, f64)> = None;
    for server in servers {
        let url = format!("{}/latency.txt", dirname(&server.url));
        let total: f64 = (0..3)
            .map(|_| match get(&url).timeout(PING_TIMEOUT).send() {
                Ok(r) if r.status == 200 && r.body.starts_with(b"test=test") => r.elapsed_ms as f64 / 1000.0,
                _ => NO_ANSWER,
            })
            .sum();
        let latency = (total / 6.0 * 1000.0 * 1000.0).round() / 1000.0;
        if best.as_ref().is_none_or(|(_, fastest)| latency <= *fastest) {
            best = Some((server, latency));
        }
    }
    best.ok_or_else(|| Fail::Other("Unable to connect to servers to test latency.".into()))
}

fn measure<T>(
    requests: impl Iterator<Item = T>,
    length: f64,
    mut send: impl FnMut(T, Duration) -> Option<u64>,
) -> (u64, f64) {
    let start = Instant::now();
    let (mut bytes, mut last) = (0, 0.0_f64);
    for request in requests {
        let left = length - start.elapsed().as_secs_f64();
        if left <= 0.0 {
            break;
        }
        if let Some(count) = send(request, Duration::from_secs_f64(left)) {
            bytes += count;
            last = start.elapsed().as_secs_f64();
        }
    }
    (bytes, bytes as f64 / last.max(1e-3) * 8.0)
}

fn counted((request, sent): (Request, u64), left: Duration) -> Option<u64> {
    let response = request.timeout(left).send().ok().filter(|response| response.status < 400)?;
    Some(if sent > 0 { sent } else { response.received })
}

fn share(r: &Results) -> Result<String, Error> {
    let (download, upload) = ((r.download / 1000.0).round() as u64, (r.upload / 1000.0).round() as u64);
    let ping = r.ping.round() as u64;
    let hash = md5::compute(format!("{ping}-{upload}-{download}-297aae72"));
    let id = &r.server.id;
    let body = format!(
        "recommendedserverid={id}&ping={ping}&screenresolution=&promo=&download={download}&screendpi=&upload={upload}\
         &testmethod=http&hash={hash:x}&touchscreen=none&startmode=pingselect&accuracy=1&bytesreceived={}\
         &bytessent={}&serverid={id}",
        r.bytes_received, r.bytes_sent
    );
    let response = Request::post(SHARE)
        .header("Referer", "http://c.speedtest.net/flash/speedtest.swf")
        .header("Content-Type", "application/x-www-form-urlencoded")
        .body(body)
        .timeout(TIMEOUT)
        .send()?;
    let text = response.text();
    let id = text.split('&').find_map(|pair| pair.strip_prefix("resultid=")).filter(|_| response.status == 200);
    let id = id.ok_or_else(|| Error::failed("plugin_failed", "Could not submit results to speedtest.net"))?;
    Ok(format!("http://www.speedtest.net/result/{id}.png"))
}

fn test() -> Result<Results, Fail> {
    let timestamp = timestamp();
    let config = fetch_config()?;
    let (server, ping) = best(servers(&config))?;
    let dir = dirname(&server.url).to_owned();
    let downloads = DOWNLOAD_SIZES.iter().flat_map(|size| {
        let url = format!("{dir}/random{size}x{size}.jpg");
        (0..config.download_count).map(move |_| (get(&url).discard(), 0))
    });
    let (bytes_received, download) = measure(downloads, config.download_length, counted);
    let uploads = config.upload_sizes.iter().map(|&size| (Request::post(&server.url).zeros(size), size));
    let (bytes_sent, upload) = measure(uploads, config.upload_length, counted);
    Ok(Results { download, upload, ping, server, timestamp, bytes_sent, bytes_received })
}

impl Guest for Speedtest {
    fn invoke(_: Invocation) -> Result<Reply, Error> {
        let results = match test() {
            Ok(results) => results,
            Err(Fail::Config) => {
                let text = "<b>ERROR:</b> <i>Can't connect to Server at the Moment, Try Again Later !</i>";
                return Ok(reply(text, Vec::new(), None));
            }
            Err(Fail::Other(error)) => {
                log::log(Level::Error, &format!("speedtest failed: {error}"));
                return Ok(reply(Text::default().raw("<b>ERROR:</b> ").italic(&error), Vec::new(), None));
            }
        };
        Ok(reply(card(&results), Vec::new(), share(&results).ok()))
    }

    fn press(_: ButtonPress) -> Result<Response, Error> {
        Ok(Response { toast: None, alert: false, actions: Vec::new() })
    }
}

export_command!(Speedtest);

#[cfg(test)]
mod tests {
    use std::time::Duration;

    use super::measure;

    #[test]
    fn a_request_cut_off_by_the_time_limit_does_not_lower_the_speed() {
        let waits = [(20, Some(1_000_000)), (400, None)];
        let (bytes, speed) = measure(waits.into_iter(), 1.0, |(wait, sent), _| {
            std::thread::sleep(Duration::from_millis(wait));
            sent
        });
        assert_eq!(bytes, 1_000_000);
        assert!(speed > 40_000_000.0, "{speed}");
    }
}

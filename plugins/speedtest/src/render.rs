//! The result card (`plugins/speedtest/render.py`) and the bits of Python formatting it shows.

use std::time::{SystemTime, UNIX_EPOCH};

use plugin_kit::readable_size;
use rmlx_plugin_api::markup::Text;

use crate::config::Server;

pub struct Results {
    /// Bits per second.
    pub download: f64,
    pub upload: f64,
    pub ping: f64,
    pub server: Server,
    pub timestamp: String,
    pub bytes_sent: u64,
    pub bytes_received: u64,
}

/// A float as Python's `str` shows it: `12.5`, `12.0`.
pub fn py_float(value: f64) -> String {
    if value.fract() == 0.0 && value.abs() < 1e16 { format!("{value:.1}") } else { value.to_string() }
}

/// `datetime.utcnow().isoformat() + "Z"`.
pub fn timestamp() -> String {
    let now = SystemTime::now().duration_since(UNIX_EPOCH).unwrap_or_default();
    let (days, secs) = ((now.as_secs() / 86_400) as i64, now.as_secs() % 86_400);
    // Howard Hinnant's civil_from_days.
    let z = days + 719_468;
    let era = z.div_euclid(146_097);
    let doe = z - era * 146_097;
    let yoe = (doe - doe / 1460 + doe / 36_524 - doe / 146_096) / 365;
    let doy = doe - (365 * yoe + yoe / 4 - yoe / 100);
    let mp = (5 * doy + 2) / 153;
    let day = doy - (153 * mp + 2) / 5 + 1;
    let month = if mp < 10 { mp + 3 } else { mp - 9 };
    let year = yoe + era * 400 + i64::from(month <= 2);
    let (h, m, s) = (secs / 3600, secs / 60 % 60, secs % 60);
    let micros = now.subsec_micros();
    let fraction = if micros == 0 { String::new() } else { format!(".{micros:06}") };
    format!("{year:04}-{month:02}-{day:02}T{h:02}:{m:02}:{s:02}{fraction}Z")
}

fn code(text: &str) -> String {
    Text::default().code(text).to_string()
}

pub fn card(r: &Results) -> String {
    let s = &r.server;
    format!(
        "➲ <b><i>SPEEDTEST INFO</i></b>
┠ <b>Upload:</b> {}
┠ <b>Download:</b>  {}
┠ <b>Ping:</b> {}
┠ <b>Time:</b> {}
┠ <b>Data Sent:</b> {}
┖ <b>Data Received:</b> {}

➲ <b><i>SPEEDTEST SERVER</i></b>
┠ <b>Name:</b> {}
┠ <b>Country:</b> {}
┠ <b>Sponsor:</b> {}
┠ <b>Latency:</b> {}
┠ <b>Latitude:</b> {}
┖ <b>Longitude:</b> {}",
        code(&format!("{}/s", readable_size(r.upload / 8.0))),
        code(&format!("{}/s", readable_size(r.download / 8.0))),
        code(&format!("{} ms", py_float(r.ping))),
        code(&r.timestamp),
        code(&readable_size(r.bytes_sent as f64)),
        code(&readable_size(r.bytes_received as f64)),
        code(&s.name),
        code(&format!("{}, {}", s.country, s.cc)),
        code(&s.sponsor),
        code(&py_float(r.ping)),
        code(&s.lat),
        code(&s.lon),
    )
}

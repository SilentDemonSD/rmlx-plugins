//! Runs the built plugin on a mock speed test server: the card shows the nearest server that answers.

use std::path::Path;

use rmlx_plugin_template::http::Method;
use rmlx_plugin_template::types::Invocation;
use rmlx_plugin_template::{Answer, Mock, build};

const CONFIG: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<settings>
<client ip="203.0.113.7" lat="52.52" lon="13.40" isp="Example ISP" country="DE"/>
<server-config threadcount="4" ignoreids="99" notonmap=""/>
<download testlength="10" initialtest="250K" mintestsize="250K" threadsperurl="4"/>
<upload testlength="10" ratio="5" initialtest="0" mintestsize="32K" threads="2" maxchunksize="512K" maxchunkcount="50" threadsperurl="4"/>
</settings>"#;

const SERVERS: &str = r#"<settings><servers>
<server url="http://far.test:8080/speedtest/upload.php" lat="40.71" lon="-74.00" name="New York" country="United States" cc="US" sponsor="Far" id="2"/>
<server url="http://near.test:8080/speedtest/upload.php" lat="52.50" lon="13.37" name="Berlin" country="Germany" cc="DE" sponsor="Near &amp; Co" id="1"/>
<server url="http://ignored.test/speedtest/upload.php" lat="52.52" lon="13.40" name="Ignored" country="Germany" cc="DE" sponsor="X" id="99"/>
</servers></settings>"#;

fn speedtest() -> Invocation {
    Invocation { command: "speedtest".into(), args: String::new(), user: 1, attachment: None }
}

#[tokio::test]
async fn the_card_shows_the_nearest_answering_server() {
    let dir = Path::new(env!("CARGO_MANIFEST_DIR"));
    let wasm = build(&dir.join("../../Cargo.toml"), "speedtest").unwrap();
    let mut mock = Mock::load(&wasm, &std::fs::read_to_string(dir.join("plugin.toml")).unwrap()).unwrap();

    let failed = mock.invoke(&speedtest(), None).await.unwrap().unwrap();
    assert_eq!(failed.text, "<b>ERROR:</b> <i>Can't connect to Server at the Moment, Try Again Later !</i>");

    mock.fakes.answer("https://www.speedtest.net/speedtest-config.php", CONFIG);
    mock.fakes.answer("https://www.speedtest.net/speedtest-servers-static.php?threads=8", SERVERS);
    mock.fakes.answer("http://near.test:8080/speedtest/latency.txt", "test=test\n");
    for size in [350, 500, 750, 1000, 1500, 2000, 2500, 3000, 3500, 4000] {
        mock.fakes.answer(&format!("http://near.test:8080/speedtest/random{size}x{size}.jpg"), vec![0; 1000]);
    }
    let post = |url: &str, body: &str| Answer {
        method: Method::Post,
        url: url.into(),
        status: 200,
        headers: Vec::new(),
        body: body.into(),
    };
    mock.fakes.answers.push(post("http://near.test:8080/speedtest/upload.php", "size=1"));
    mock.fakes.answers.push(post("https://www.speedtest.net/api/api.php", "resultid=123456&date=1"));

    let reply = mock.invoke(&speedtest(), None).await.unwrap().unwrap();
    assert_eq!(reply.photo.as_deref(), Some("http://www.speedtest.net/result/123456.png"));
    let lines: Vec<&str> = reply.text.lines().collect();
    assert_eq!(lines[0], "➲ <b><i>SPEEDTEST INFO</i></b>");
    assert_eq!(lines[3], "┠ <b>Ping:</b> <code>0.0 ms</code>");
    assert_eq!(lines[6], "┖ <b>Data Received:</b> <code>39.06KB</code>");
    assert_eq!(lines[9], "┠ <b>Name:</b> <code>Berlin</code>");
    assert_eq!(lines[10], "┠ <b>Country:</b> <code>Germany, DE</code>");
    assert_eq!(lines[11], "┠ <b>Sponsor:</b> <code>Near &amp; Co</code>");
    assert_eq!(lines[12], "┠ <b>Latency:</b> <code>0.0</code>");
    assert_eq!(lines[14], "┖ <b>Longitude:</b> <code>13.37</code>");
    assert!(!mock.fakes.requests.iter().any(|r| r.contains("ignored.test")));
}

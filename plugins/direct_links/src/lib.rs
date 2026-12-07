//! WZML-X's direct-link generator (`direct_link_generator.py`) as a resolver: a file host's page becomes the file's
//! link, or a folder's files with their paths. An error starting `ERROR:` is the task's message; any other keeps the
//! link, as in WZML-X.

mod cookies;
mod dispatch;
mod html;
mod out;
mod sites;
mod web;

use rmlx_plugin_api::resolver::{Guest, export_resolver};
use rmlx_plugin_api::task;
use rmlx_plugin_api::types::{Error, ErrorKind, Resolution, Resolved, Source};

/// Below Debrid-Link's, which takes its sites first when its key is set (`direct_link_generator.py:159-162`).
const PRIORITY: u8 = 10;

struct DirectLinks;

impl Guest for DirectLinks {
    fn accepts(source: Source) -> Option<u8> {
        matches!(source, Source::Url(_)).then_some(PRIORITY)
    }

    fn resolve(source: Source) -> Result<Resolution, Error> {
        let Source::Url(link) = source else { return Err(Error::failed("plugin_failed", "only links")) };
        let files = dispatch::resolve(&link).map_err(|message| {
            let mut error = Error::failed("plugin_failed", message);
            if task::cancelled() {
                error.kind = ErrorKind::Cancelled;
            }
            error
        })?;
        Ok(Resolution { resolved: Resolved::Direct(files), release: None })
    }

    fn release(_: String) {}
}

export_resolver!(DirectLinks);

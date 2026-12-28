//! Turns file-host pages into direct downloads. `accepts`: claims web links, below Debrid-Link; `resolve`: runs the
//! site's function and returns its files or its error. An error starting with `ERROR:` fails the task; any other keeps
//! the link as it is.

mod cookies;
mod dispatch;
mod html;
mod out;
mod sites;
mod web;

use rmlx_plugin_api::resolver::{Guest, export_resolver};
use rmlx_plugin_api::task;
use rmlx_plugin_api::types::{Error, ErrorKind, Resolution, Resolved, Source};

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

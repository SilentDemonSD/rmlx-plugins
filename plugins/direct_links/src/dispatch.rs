//! The domain dispatch of `direct_link_generator.py:146-359`, in its order. The shortener bypass (D13) and
//! Debrid-Link (D15) are their own plugins; a site not ported yet falls through to "No Direct link function found",
//! which keeps the link.

use crate::out::Files;
use crate::sites::{forms, gofile, hosts, linkbox, mediafire, protected, terabox};
use crate::web::{self, Out};

const TERABOX: &[&str] = &[
    "terabox.com",
    "nephobox.com",
    "4funbox.com",
    "mirrobox.com",
    "momerybox.com",
    "teraboxapp.com",
    "1024tera.com",
    "terabox.app",
    "gibibox.com",
    "goaibox.com",
    "terasharelink.com",
    "teraboxlink.com",
    "freeterabox.com",
    "1024terabox.com",
    "teraboxshare.com",
    "terafileshare.com",
    "terabox.club",
];

const LINKBOX: &[&str] = &["linkbox.to", "lbx.to", "teltobx.net", "telbx.net", "linkbox.cloud"];

const RIP: &[&str] = &[
    "anonfiles.com",
    "zippyshare.com",
    "letsupload.io",
    "hotfile.io",
    "bayfiles.com",
    "megaupload.nz",
    "letsupload.cc",
    "filechan.org",
    "myfile.is",
    "vshare.is",
    "rapidshare.nu",
    "lolabits.se",
    "openload.cc",
    "share-online.is",
    "upvid.cc",
    "uptobox.com",
    "uptobox.fr",
];

pub fn resolve(link: &str) -> Out<Files> {
    let Some(domain) = web::host(link) else { return Err("ERROR: Invalid URL".into()) };
    let has = |x: &str| domain.contains(x);
    let any = |xs: &[&str]| xs.iter().any(|x| domain.contains(x));
    if has("devuploads") {
        forms::devuploads(link)
    } else if has("uploadhaven") {
        forms::uploadhaven(link)
    } else if has("fuckingfast.co") {
        forms::fuckingfast(link)
    } else if has("mediafile.cc") {
        hosts::mediafile(link)
    } else if has("mediafire.com") {
        mediafire::mediafire(link)
    } else if has("osdn.net") {
        hosts::osdn(link)
    } else if has("github.com") {
        hosts::github(link)
    } else if has("hxfile.co") {
        hosts::hxfile(link)
    } else if any(&["pixeldrain.com", "pixeldra.in"]) {
        hosts::pixeldrain(link)
    } else if has("racaty") {
        hosts::racaty(link)
    } else if has("1fichier.com") {
        protected::fichier(link)
    } else if has("solidfiles.com") {
        hosts::solidfiles(link)
    } else if has("krakenfiles.com") {
        hosts::krakenfiles(link)
    } else if has("upload.ee") {
        hosts::uploadee(link)
    } else if has("gofile.io") {
        gofile::gofile(link)
    } else if has("tmpsend.com") {
        hosts::tmpsend(link)
    } else if has("easyupload.io") {
        protected::easyupload(link)
    } else if has("qiwi.gg") {
        hosts::qiwi(link)
    } else if has("berkasdrive.com") {
        hosts::berkasdrive(link)
    } else if any(&["akmfiles.com", "akmfls.xyz"]) {
        hosts::akmfiles(link)
    } else if any(TERABOX) {
        terabox::terabox(link)
    } else if any(LINKBOX) {
        linkbox::linkbox(link)
    } else if any(RIP) {
        Err(format!("ERROR: R.I.P {domain}"))
    } else {
        Err(format!("No Direct link function found for {link}"))
    }
}

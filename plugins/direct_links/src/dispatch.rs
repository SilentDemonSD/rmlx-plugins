//! Picks the function for a link's site. `resolve`: matches the link's host against each site's domains in order,
//! answers for sites that shut down, and refuses an unknown host so the link is kept as it is.

use crate::out::Files;
use crate::sites::{cloud, forms, gofile, hosts, index, linkbox, mediafire, protected, redirects, terabox, video};
use crate::web::{self, Out};

pub const TERABOX: &[&str] = &[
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

const DOODS: &[&str] = &[
    "dood.watch",
    "doodstream.com",
    "dood.to",
    "dood.so",
    "dood.cx",
    "dood.la",
    "dood.ws",
    "dood.sh",
    "doodstream.co",
    "dood.pm",
    "dood.wf",
    "dood.re",
    "dood.video",
    "dooood.com",
    "dood.yt",
    "doods.yt",
    "dood.stream",
    "doods.pro",
    "ds2play.com",
    "d0o0d.com",
    "ds2video.com",
    "do0od.com",
    "d000d.com",
];

const STREAMTAPE: &[&str] = &[
    "streamtape.com",
    "streamtape.co",
    "streamtape.cc",
    "streamtape.to",
    "streamtape.net",
    "streamta.pe",
    "streamtape.xyz",
];

const FILELIONS: &[&str] = &[
    "filelions.co",
    "filelions.site",
    "filelions.live",
    "filelions.to",
    "mycloudz.cc",
    "cabecabean.lol",
    "filelions.online",
    "embedwish.com",
    "kitabmarkaz.xyz",
    "wishfast.top",
    "streamwish.to",
    "kissmovies.net",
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
    "antfiles.com",
    "fembed.com",
    "sbembed.com",
    "sbplay.org",
    "streamsb.net",
    "watchsb.com",
];

pub fn resolve(link: &str) -> Out<Files> {
    let Some(domain) = web::host(link) else { return Err("ERROR: Invalid URL".into()) };
    let has = |x: &str| domain.contains(x);
    let any = |xs: &[&str]| xs.iter().any(|x| domain.contains(x));
    if link.contains("yadi.sk") || link.contains("disk.yandex.") {
        cloud::yandex_disk(link)
    } else if any(&["buzzheavier.com", "bzzhr.co", "bzzhr.to"]) {
        redirects::buzzheavier(link)
    } else if has("devuploads") {
        forms::devuploads(link)
    } else if has("lulacloud.com") {
        redirects::lulacloud(link)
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
    } else if has("sourceforge.net") {
        cloud::sourceforge(link)
    } else if has("github.com") {
        hosts::github(link)
    } else if has("transfer.it") {
        redirects::transfer_it(link)
    } else if has("hxfile.co") {
        hosts::hxfile(link)
    } else if has("1drv.ms") {
        cloud::onedrive(link)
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
    } else if has("send.cm") {
        redirects::send_cm(link)
    } else if has("tmpsend.com") {
        hosts::tmpsend(link)
    } else if has("easyupload.io") {
        protected::easyupload(link)
    } else if has("streamvid.net") {
        video::streamvid(link)
    } else if has("shrdsk.me") {
        redirects::shrdsk(link)
    } else if has("u.pcloud.link") {
        cloud::pcloud(link)
    } else if has("qiwi.gg") {
        hosts::qiwi(link)
    } else if has("mp4upload.com") {
        redirects::mp4upload(link)
    } else if has("berkasdrive.com") {
        hosts::berkasdrive(link)
    } else if has("swisstransfer.com") {
        cloud::swisstransfer(link)
    } else if has("instagram.com") {
        cloud::instagram(link)
    } else if any(&["akmfiles.com", "akmfls.xyz"]) {
        hosts::akmfiles(link)
    } else if any(DOODS) {
        video::doods(link)
    } else if any(STREAMTAPE) {
        video::streamtape(link)
    } else if any(&["wetransfer.com", "we.tl"]) {
        cloud::wetransfer(link)
    } else if any(TERABOX) {
        terabox::terabox(link)
    } else if any(FILELIONS) {
        video::filelions_and_streamwish(link)
    } else if any(&["streamhub.ink", "streamhub.to"]) {
        video::streamhub(link)
    } else if any(LINKBOX) {
        linkbox::linkbox(link)
    } else if domain.ends_with(".workers.dev") && index::is_folder(link) {
        index::folder(link)
    } else if any(RIP) {
        Err(format!("ERROR: R.I.P {domain}"))
    } else {
        Err(format!("No Direct link function found for {link}"))
    }
}

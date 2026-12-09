//! Hosts that hand out the link after a form or a token exchange.

use std::time::Duration;

use rmlx_plugin_api::http::Request;

use super::capture;
use crate::html::{self, Tag};
use crate::out::{Files, link};
use crate::web::{Out, Session, form_request};

/// A form's fields as Python's `{i.get("name"): i.get("value")}`: a later name replaces an earlier one's value, and
/// `requests` leaves out a field with no value.
#[derive(Debug, Default)]
pub(super) struct Fields(Vec<(String, String)>);

impl Fields {
    pub(super) fn of<'a>(inputs: impl Iterator<Item = Tag<'a>>) -> Self {
        let mut fields = Self::default();
        for input in inputs {
            if let (Some(name), Some(value)) = (input.attr("name"), input.attr("value")) {
                fields.set(&name, &value);
            }
        }
        fields
    }

    pub(super) fn set(&mut self, name: &str, value: &str) {
        match self.0.iter_mut().find(|(n, _)| n == name) {
            Some((_, v)) => *v = value.into(),
            None => self.0.push((name.into(), value.into())),
        }
    }

    fn get(&self, name: &str) -> Option<&str> {
        self.0.iter().find(|(n, _)| n == name).map(|(_, v)| v.as_str())
    }

    pub(super) fn pairs(&self) -> Vec<(&str, &str)> {
        self.0.iter().map(|(n, v)| (n.as_str(), v.as_str())).collect()
    }
}

fn named_inputs(page: &str) -> impl Iterator<Item = Tag<'_>> {
    html::tags(page, "input").filter(|i| i.attr("name").is_some())
}

/// `direct_link_generator.py:650-695`.
pub fn devuploads(url: &str) -> Out<Files> {
    const SITE: &str = "https://gujjukhabar.in/";
    let mut session = Session::default();
    let page = session.get(url)?.text();
    if named_inputs(&page).next().is_none() {
        return Err("ERROR: Unable to find link data".into());
    }
    let page = session.post_form(SITE, &Fields::of(named_inputs(&page)).pairs())?.text();
    if named_inputs(&page).next().is_none() {
        return Err("ERROR: Unable to find link data".into());
    }
    let mut fields = Fields::of(named_inputs(&page));
    let from_site = |request: Request| request.header("Origin", "https://gujjukhabar.in").header("Referer", SITE);
    let ipp = session.send(from_site(Request::get("https://du2.devuploads.com/dlhash.php")))?.text();
    if ipp.is_empty() {
        return Err("ERROR: Unable to find ipp value".into());
    }
    fields.set("ipp", ipp.trim());
    let rand = fields.get("rand").filter(|r| !r.is_empty()).ok_or("ERROR: Unable to find rand value")?.to_owned();
    let token = from_site(form_request("https://devuploads.com/token/token.php", &[("rand", &rand), ("msg", "")]));
    let xd = session.send(token)?;
    if xd.status >= 400 {
        return Err("ERROR: Unable to find xd value".into());
    }
    fields.set("xd", xd.text().trim());
    let page = session.post_form(url, &fields.pairs())?.text();
    let found = html::attr_of(&page, "input", "name", "orilink", "value").ok_or("ERROR: Unable to find Direct Link")?;
    Ok(link(found))
}

/// `698-721`: the form is posted back after 15 seconds.
pub fn uploadhaven(url: &str) -> Out<Files> {
    const NO_DATA: &str = "ERROR: Unable to find link data";
    let mut session = Session::default();
    let page = session.send(Request::get(url).header("Referer", "http://steamunlocked.net/"))?.text();
    let form = html::find(&page, "form", "method", "POST").ok_or(NO_DATA)?;
    let fields = Fields::of(html::tags(form.inner("form"), "input"));
    if html::tags(form.inner("form"), "input").next().is_none() {
        return Err(NO_DATA.into());
    }
    std::thread::sleep(Duration::from_secs(15));
    let page = session.send(form_request(url, &fields.pairs()).header("Referer", url))?.text();
    let alert = html::find(&page, "div", "class", "alert alert-success mb-0").ok_or(NO_DATA)?;
    let found = html::tags(alert.rest(), "a").next().and_then(|a| a.attr("href"));
    found.map(link).ok_or_else(|| NO_DATA.into())
}

/// `614-634`.
pub fn fuckingfast(url: &str) -> Out<Files> {
    const OPEN: &str =
        r#"window\.open\((?:"(https://fuckingfast\.co/dl/[^"']+)"|'(https://fuckingfast\.co/dl/[^"']+)')"#;
    let page = Session::default().get(url.trim())?.text();
    let found = capture(OPEN, &page, 1).or_else(|| capture(OPEN, &page, 2));
    found.map(link).ok_or_else(|| "ERROR: Could not find download link in page".into())
}

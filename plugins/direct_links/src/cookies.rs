//! Reads the cookie files the owner puts in the plugin's data folder. `file`: a file's text, or nothing when it's
//! missing; `netscape`: a Netscape `cookies.txt` as domain, name and value; `of`: the names and values that belong to
//! the given sites or their subdomains.

use rmlx_plugin_api::fs::{self, Folder, Mode};

pub fn file(name: &str) -> Option<String> {
    let handle = fs::open(Folder::PluginData, name, Mode::Read).ok()?;
    let mut bytes = Vec::new();
    while let Ok(chunk) = fs::read(handle, 64 * 1024) {
        if chunk.is_empty() {
            break;
        }
        bytes.extend(chunk);
    }
    fs::close(handle);
    Some(String::from_utf8_lossy(&bytes).into_owned())
}

pub fn netscape(text: &str) -> Vec<(&str, &str, &str)> {
    text.lines()
        .filter_map(|line| {
            let line = line.trim_end_matches('\r');
            let line = line.strip_prefix("#HttpOnly_").unwrap_or(line);
            if line.is_empty() || line.starts_with('#') {
                return None;
            }
            let mut fields = Vec::with_capacity(7);
            let mut rest = line.trim_start();
            while fields.len() < 6 {
                let end = rest.find(char::is_whitespace)?;
                fields.push(&rest[..end]);
                rest = rest[end..].trim_start();
            }
            Some((fields[0], fields[5], rest))
        })
        .collect()
}

pub fn of<'a>(text: &'a str, sites: &'a [&str]) -> impl Iterator<Item = (&'a str, &'a str)> {
    netscape(text).into_iter().filter_map(|(domain, name, value)| {
        let domain = domain.trim_start_matches('.').to_ascii_lowercase();
        let ours = sites.iter().any(|site| domain.strip_suffix(site).is_some_and(|s| s.is_empty() || s.ends_with('.')));
        ours.then_some((name, value))
    })
}

#[cfg(test)]
mod tests {
    use super::of;

    #[test]
    fn only_the_sites_own_cookies_are_taken() {
        let jar: String = [".hxfile.co", "s.HXfile.co", "hxfile.co", "evilhxfile.co", "hxfile.co.evil.test"]
            .iter()
            .map(|domain| format!("{domain}\tTRUE\t/\tTRUE\t0\t{domain}\tv\n"))
            .collect();
        let names: Vec<&str> = of(&jar, &["hxfile.co"]).map(|(name, _)| name).collect();
        assert_eq!(names, [".hxfile.co", "s.HXfile.co", "hxfile.co"]);
    }
}

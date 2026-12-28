//! One module per group of sites, by how a site hands out its link. `capture`: the group a pattern finds in a text.

pub mod cloud;
pub mod forms;
pub mod gofile;
pub mod hosts;
pub mod index;
pub mod linkbox;
pub mod mediafire;
pub mod protected;
pub mod redirects;
pub mod terabox;
pub mod video;

use regex_lite::Regex;

pub const PASSWORD: &str = "\nThis link requires a password!\n- Insert :: after the link and write the password after \
                            the sign.\n\nExample: link::my password\n";

pub fn capture(pattern: &str, text: &str, group: usize) -> Option<String> {
    Regex::new(pattern).ok()?.captures(text)?.get(group).map(|m| m.as_str().to_owned())
}

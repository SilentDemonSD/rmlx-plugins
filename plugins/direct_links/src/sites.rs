//! One function per site, grouped by how the site hands out its link.

pub mod cloud;
pub mod forms;
pub mod gofile;
pub mod hosts;
pub mod linkbox;
pub mod mediafire;
pub mod protected;
pub mod redirects;
pub mod terabox;
pub mod video;

use regex_lite::Regex;

/// `help_messages.py:462-467`.
pub const PASSWORD: &str = "\n<b>This link requires a password!</b>\n- Insert <b>::</b> after the link and write the \
                            password after the sign.\n\n<b>Example:</b> link::my password\n";

/// `re.search(pattern, text)[group]`.
pub fn capture(pattern: &str, text: &str, group: usize) -> Option<String> {
    Regex::new(pattern).ok()?.captures(text)?.get(group).map(|m| m.as_str().to_owned())
}

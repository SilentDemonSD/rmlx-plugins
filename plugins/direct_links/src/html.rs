//! Just enough HTML parsing to look up tags. `tags`: every tag of one name; `find`, `attr_of`: the first with a given
//! attribute, or a value from it; `Tag`: reads a tag's attributes, text and inside; `tag_end`: finds its closing
//! bracket past quoted values; `decode`: turns entities into characters.

#[derive(Debug, Clone, Copy)]
pub struct Tag<'a> {
    attrs: &'a str,
    rest: &'a str,
}

pub fn tags<'a>(html: &'a str, name: &'a str) -> impl Iterator<Item = Tag<'a>> + 'a {
    let mut at = 0;
    std::iter::from_fn(move || {
        while let Some(found) = html[at..].find('<') {
            let start = at + found + 1;
            at = start;
            let Some(after) = html.get(start..start + name.len()) else { continue };
            let next = html[start + name.len()..].chars().next();
            if !after.eq_ignore_ascii_case(name)
                || !next.is_some_and(|c| c.is_ascii_whitespace() || c == '>' || c == '/')
            {
                continue;
            }
            let body = &html[start + name.len()..];
            let end = tag_end(body)?;
            at = start + name.len() + end + 1;
            return Some(Tag { attrs: &body[..end], rest: &html[at..] });
        }
        None
    })
}

pub fn find<'a>(html: &'a str, name: &'a str, attr: &str, value: &str) -> Option<Tag<'a>> {
    tags(html, name).find(|tag| tag.is(attr, value))
}

pub fn attr_of(html: &str, name: &str, attr: &str, value: &str, want: &str) -> Option<String> {
    find(html, name, attr, value)?.attr(want)
}

fn tag_end(body: &str) -> Option<usize> {
    let mut quote = None;
    for (i, c) in body.char_indices() {
        match (quote, c) {
            (Some(q), c) if c == q => quote = None,
            (None, '"' | '\'') => quote = Some(c),
            (None, '>') => return Some(i),
            _ => {}
        }
    }
    None
}

impl<'a> Tag<'a> {
    pub fn attr(&self, want: &str) -> Option<String> {
        let mut s = self.attrs;
        loop {
            s = s.trim_start_matches(|c: char| c.is_ascii_whitespace() || c == '/');
            if s.is_empty() {
                return None;
            }
            let key_end = s.find(|c: char| c.is_ascii_whitespace() || c == '=' || c == '/').unwrap_or(s.len());
            let key = &s[..key_end];
            s = s[key_end..].trim_start();
            let value = if let Some(after) = s.strip_prefix('=') {
                let after = after.trim_start();
                let (value, left) = match after.chars().next() {
                    Some(q @ ('"' | '\'')) => {
                        let close = after[1..].find(q).map_or(after.len(), |i| i + 1);
                        (&after[1..close], after.get(close + 1..).unwrap_or(""))
                    }
                    _ => {
                        let end = after.find(|c: char| c.is_ascii_whitespace()).unwrap_or(after.len());
                        (&after[..end], &after[end..])
                    }
                };
                s = left;
                value
            } else {
                ""
            };
            if key.eq_ignore_ascii_case(want) {
                return Some(decode(value));
            }
        }
    }

    pub fn is(&self, attr: &str, value: &str) -> bool {
        self.attr(attr).is_some_and(|v| v == value)
    }

    pub fn text(&self) -> String {
        decode(&self.rest[..self.rest.find('<').unwrap_or(self.rest.len())])
    }

    pub fn rest(&self) -> &'a str {
        self.rest
    }

    pub fn inner(&self, name: &str) -> &'a str {
        let close = format!("</{name}");
        let lower = self.rest.to_ascii_lowercase();
        &self.rest[..lower.find(&close).unwrap_or(self.rest.len())]
    }

    pub fn text_node(&self, name: &str, n: usize) -> Option<String> {
        let nodes = self.inner(name).split('<').enumerate().filter_map(|(i, part)| {
            let text = if i == 0 { part } else { part.split_once('>')?.1 };
            (!text.is_empty()).then_some(text)
        });
        nodes.map(decode).nth(n.checked_sub(1)?)
    }
}

pub fn decode(text: &str) -> String {
    if !text.contains('&') {
        return text.into();
    }
    let mut out = String::with_capacity(text.len());
    let mut rest = text;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        rest = &rest[at..];
        let entity = rest.find(';').filter(|&end| end <= 10).map(|end| (&rest[1..end], end));
        let decoded = entity.and_then(|(name, end)| {
            let c = match name {
                "amp" => '&',
                "quot" => '"',
                "apos" => '\'',
                "lt" => '<',
                "gt" => '>',
                "nbsp" => '\u{a0}',
                _ => {
                    let code = name.strip_prefix('#')?;
                    let code = match code.strip_prefix(['x', 'X']) {
                        Some(hex) => u32::from_str_radix(hex, 16).ok()?,
                        None => code.parse().ok()?,
                    };
                    char::from_u32(code)?
                }
            };
            Some((c, end))
        });
        match decoded {
            Some((c, end)) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

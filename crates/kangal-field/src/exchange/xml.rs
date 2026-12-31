// SPDX-License-Identifier: AGPL-3.0-or-later
//! The small part of XML the grid files need: tags with attributes and plain
//! text, read in place. See docs/design/field-exchange.md.

use super::{malformed, unsupported, ExchangeError};

pub(super) struct Tag {
    pub name: String,
    attributes: Vec<(String, String)>,
    /// `<name/>`: no end tag follows.
    pub empty: bool,
}

impl Tag {
    pub fn get(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }

    pub fn need(&self, name: &str) -> Result<&str, ExchangeError> {
        self.get(name)
            .ok_or_else(|| malformed(format!("<{}> has no {name}", self.name)))
    }

    pub fn number<T: std::str::FromStr>(&self, name: &str) -> Result<T, ExchangeError> {
        self.need(name)?
            .trim()
            .parse()
            .map_err(|_| malformed(format!("{name} of <{}> is not a number", self.name)))
    }
}

pub(super) enum Event<'a> {
    Start(Tag),
    End(String),
    /// Text between tags, not decoded: only numbers are read from it.
    Text(&'a [u8]),
}

pub(super) struct Scanner<'a> {
    data: &'a [u8],
    at: usize,
}

impl<'a> Scanner<'a> {
    pub fn new(data: &'a [u8]) -> Scanner<'a> {
        let at = if data.starts_with(b"\xef\xbb\xbf") {
            3
        } else {
            0
        };
        Scanner { data, at }
    }

    /// Everything not read yet.
    pub fn rest(&self) -> &'a [u8] {
        &self.data[self.at..]
    }

    pub fn next(&mut self) -> Result<Option<Event<'a>>, ExchangeError> {
        loop {
            let rest = self.rest();
            if rest.is_empty() {
                return Ok(None);
            }
            if rest[0] != b'<' {
                let end = rest.iter().position(|&b| b == b'<').unwrap_or(rest.len());
                self.at += end;
                return Ok(Some(Event::Text(&rest[..end])));
            }
            if rest.starts_with(b"<?") {
                self.skip_past(b"?>")?;
            } else if rest.starts_with(b"<!--") {
                self.skip_past(b"-->")?;
            } else if rest.starts_with(b"<!") {
                return Err(unsupported("XML declarations inside the file"));
            } else if rest.starts_with(b"</") {
                let start = self.at + 2;
                self.skip_past(b">")?;
                let name = text(&self.data[start..self.at - 1])?.trim().to_string();
                return Ok(Some(Event::End(name)));
            } else {
                self.at += 1;
                return self.tag().map(|t| Some(Event::Start(t)));
            }
        }
    }

    fn skip_past(&mut self, mark: &[u8]) -> Result<(), ExchangeError> {
        let found = self
            .rest()
            .windows(mark.len())
            .position(|w| w == mark)
            .ok_or_else(|| malformed("it ends inside a tag"))?;
        self.at += found + mark.len();
        Ok(())
    }

    fn peek(&self) -> Result<u8, ExchangeError> {
        self.data
            .get(self.at)
            .copied()
            .ok_or_else(|| malformed("it ends inside a tag"))
    }

    fn skip_space(&mut self) {
        while self.data.get(self.at).is_some_and(u8::is_ascii_whitespace) {
            self.at += 1;
        }
    }

    fn name(&mut self) -> Result<String, ExchangeError> {
        let start = self.at;
        while !matches!(self.peek()?, b'=' | b'>' | b'/' | b'<' | b'"' | b'\'')
            && !self.peek()?.is_ascii_whitespace()
        {
            self.at += 1;
        }
        if self.at == start {
            return Err(malformed("a tag or attribute has no name"));
        }
        Ok(text(&self.data[start..self.at])?.to_string())
    }

    fn tag(&mut self) -> Result<Tag, ExchangeError> {
        let mut tag = Tag {
            name: self.name()?,
            attributes: Vec::new(),
            empty: false,
        };
        loop {
            self.skip_space();
            match self.peek()? {
                b'>' => {
                    self.at += 1;
                    return Ok(tag);
                }
                b'/' => {
                    self.at += 1;
                    if self.peek()? != b'>' {
                        return Err(malformed(format!("tag <{}> does not end", tag.name)));
                    }
                    self.at += 1;
                    tag.empty = true;
                    return Ok(tag);
                }
                _ => {
                    let name = self.name()?;
                    self.skip_space();
                    if self.peek()? != b'=' {
                        return Err(malformed(format!("attribute {name} has no value")));
                    }
                    self.at += 1;
                    self.skip_space();
                    let quote = self.peek()?;
                    if quote != b'"' && quote != b'\'' {
                        return Err(malformed(format!("attribute {name} is not quoted")));
                    }
                    self.at += 1;
                    let start = self.at;
                    self.skip_past(&[quote])?;
                    let value = unescape(text(&self.data[start..self.at - 1])?)?;
                    tag.attributes.push((name, value));
                }
            }
        }
    }
}

fn text(bytes: &[u8]) -> Result<&str, ExchangeError> {
    std::str::from_utf8(bytes).map_err(|_| malformed("a name is not UTF-8 text"))
}

/// Text made safe inside a quoted attribute.
pub(super) fn escape(s: &str) -> String {
    let mut out = String::with_capacity(s.len());
    for c in s.chars() {
        match c {
            '&' => out.push_str("&amp;"),
            '<' => out.push_str("&lt;"),
            '>' => out.push_str("&gt;"),
            '"' => out.push_str("&quot;"),
            '\'' => out.push_str("&apos;"),
            _ => out.push(c),
        }
    }
    out
}

fn unescape(s: &str) -> Result<String, ExchangeError> {
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(at) = rest.find('&') {
        out.push_str(&rest[..at]);
        let tail = &rest[at + 1..];
        let end = tail
            .find(';')
            .ok_or_else(|| malformed("an & in a name does not end with ;"))?;
        let code = &tail[..end];
        let number = code
            .strip_prefix("#x")
            .map(|h| u32::from_str_radix(h, 16).ok())
            .or_else(|| code.strip_prefix('#').map(|d| d.parse().ok()));
        let c = match (code, number) {
            ("amp", _) => Some('&'),
            ("lt", _) => Some('<'),
            ("gt", _) => Some('>'),
            ("quot", _) => Some('"'),
            ("apos", _) => Some('\''),
            (_, Some(Some(n))) => char::from_u32(n),
            _ => None,
        };
        out.push(c.ok_or_else(|| malformed(format!("&{code}; is not a character")))?);
        rest = &tail[end + 1..];
    }
    out.push_str(rest);
    Ok(out)
}

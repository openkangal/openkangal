// SPDX-License-Identifier: AGPL-3.0-or-later
//! The elements of an XML text with their attributes, enough for a drawing:
//! names without their prefix, no text, no entities beyond the five.

/// An element; `children` are places in the list [`read`] gives.
#[derive(Clone, Debug, Default)]
pub struct Node {
    pub name: String,
    pub attributes: Vec<(String, String)>,
    pub children: Vec<usize>,
}

impl Node {
    pub fn get(&self, name: &str) -> Option<&str> {
        self.attributes
            .iter()
            .find(|(n, _)| n == name)
            .map(|(_, v)| v.as_str())
    }
}

/// Elements in one another beyond this are not a drawing.
const DEEPEST: usize = 200;

fn local(name: &str) -> &str {
    name.rsplit_once(':').map_or(name, |(_, n)| n)
}

fn plain(text: &str) -> String {
    if !text.contains('&') {
        return text.to_owned();
    }
    text.replace("&lt;", "<")
        .replace("&gt;", ">")
        .replace("&quot;", "\"")
        .replace("&apos;", "'")
        .replace("&amp;", "&")
}

/// The end of the tag that starts `rest`, past quoted values.
fn tag_end(rest: &str) -> Option<usize> {
    let mut quote = None;
    for (i, b) in rest.bytes().enumerate() {
        match (quote, b) {
            (Some(q), b) if b == q => quote = None,
            (None, b'"' | b'\'') => quote = Some(b),
            (None, b'>') => return Some(i),
            _ => {}
        }
    }
    None
}

fn attributes(mut rest: &str) -> Vec<(String, String)> {
    let mut out = Vec::new();
    while let Some(eq) = rest.find('=') {
        let name = local(rest[..eq].trim()).to_owned();
        let value = rest[eq + 1..].trim_start();
        let Some(quote) = value.chars().next().filter(|c| matches!(c, '"' | '\'')) else {
            break;
        };
        let Some(end) = value[1..].find(quote) else {
            break;
        };
        out.push((name, plain(&value[1..=end])));
        rest = &value[end + 2..];
    }
    out
}

/// All elements of `text`, the outermost first; `None` when it is no XML or
/// is cut off.
pub fn read(text: &str) -> Option<Vec<Node>> {
    let mut nodes: Vec<Node> = Vec::new();
    let mut open: Vec<usize> = Vec::new();
    let mut rest = text;
    while let Some(at) = rest.find('<') {
        rest = &rest[at..];
        let skip = |end: &str| rest.find(end).map(|e| e + end.len());
        if rest.starts_with("<!--") {
            rest = &rest[skip("-->")?..];
        } else if rest.starts_with("<![CDATA[") {
            rest = &rest[skip("]]>")?..];
        } else if rest.starts_with("<?") {
            rest = &rest[skip("?>")?..];
        } else if rest.starts_with("<!") {
            // A document type may hold declarations in brackets.
            let end = tag_end(rest)?;
            let end = match rest[..end].find('[') {
                Some(_) => skip("]")? + tag_end(&rest[skip("]")?..])?,
                None => end,
            };
            rest = &rest[end + 1..];
        } else {
            let end = tag_end(rest)?;
            let tag = &rest[1..end];
            rest = &rest[end + 1..];
            if let Some(name) = tag.strip_prefix('/') {
                let own = nodes.get(open.pop()?)?;
                if own.name != local(name.trim()) {
                    return None;
                }
                continue;
            }
            let (tag, alone) = match tag.strip_suffix('/') {
                Some(t) => (t, true),
                None => (tag, false),
            };
            let cut = tag.find(char::is_whitespace).unwrap_or(tag.len());
            let place = nodes.len();
            nodes.push(Node {
                name: local(&tag[..cut]).to_owned(),
                attributes: attributes(&tag[cut..]),
                children: Vec::new(),
            });
            match open.last() {
                Some(parent) => nodes[*parent].children.push(place),
                None if place > 0 => return None,
                None => {}
            }
            if !alone {
                open.push(place);
                if open.len() > DEEPEST {
                    return None;
                }
            }
        }
    }
    (open.is_empty() && !nodes.is_empty()).then_some(nodes)
}

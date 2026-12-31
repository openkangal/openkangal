// SPDX-License-Identifier: AGPL-3.0-or-later
//! Reader of the text form of a mesh, for meshes made by other programs. The
//! format is described in docs/design/field-exchange.md.

use std::collections::HashMap;
use std::str::FromStr;

use super::mesh_text::{LengthUnit, HEADER, TYPES, VERSION};
use super::{check_name, ExchangeError};
use crate::{check_node_order, ElementBlock, Mesh};

/// Read a mesh and its sets. Numbers of nodes and elements may be any
/// distinct whole numbers; in the mesh they count in the order of the file.
/// Elements with a negative volume or middle nodes in another order are
/// refused, never turned.
pub fn read_mesh_text(text: &str) -> Result<Mesh, ExchangeError> {
    let mut lines = Lines::new(text);
    let mut words = Words::of(lines.expect("the header")?);
    if words.next()? != HEADER || words.next()? != VERSION {
        return Err(words.error(format!("the file must start with \"{HEADER} {VERSION}\"")));
    }
    words.finish()?;
    let mut words = Words::of(lines.expect("the unit")?);
    if words.next()? != "unit" {
        return Err(words.error("the second line must give the unit, such as \"unit mm\""));
    }
    let word = words.next()?;
    let scale = LengthUnit::ALL
        .iter()
        .find(|u| u.word() == word)
        .ok_or_else(|| words.error(format!("unknown length unit \"{word}\"")))?
        .in_mm();
    words.finish()?;

    let mut mesh = Mesh::default();
    let mut nodes = Numbers::new("node");
    let mut elements = Numbers::new("element");
    loop {
        let mut words = Words::of(lines.expect("\"end\"")?);
        let section = words.next()?;
        match section {
            "nodes" => {
                let count: usize = words.number()?;
                words.finish()?;
                for _ in 0..count {
                    let mut words = Words::of(lines.expect("a node")?);
                    nodes.add(&mut words)?;
                    let p: [f64; 3] = [words.number()?, words.number()?, words.number()?];
                    mesh.nodes.push(p.map(|v| scale * v));
                    words.finish()?;
                }
            }
            "elements" => {
                let word = words.next()?;
                let ty = TYPES
                    .iter()
                    .find(|t| t.0 == word)
                    .ok_or_else(|| words.error(format!("unknown element type \"{word}\"")))?
                    .1;
                let count: usize = words.number()?;
                words.finish()?;
                let mut conn = Vec::new();
                for _ in 0..count {
                    let mut words = Words::of(lines.expect("an element")?);
                    elements.add(&mut words)?;
                    for _ in 0..ty.node_count() {
                        conn.push(nodes.find(&mut words)?);
                    }
                    words.finish()?;
                }
                mesh.blocks.push(ElementBlock { ty, conn });
            }
            "node_set" | "element_set" | "side_set" => {
                let name = words.name()?;
                let count: usize = words.number()?;
                words.finish()?;
                let duplicate = if section == "side_set" {
                    let first_block = mesh.blocks.first().map_or(0, |b| b.len());
                    let faces = lines.items(count, |words| {
                        let e = elements.find(words)?;
                        let f: u8 = words.number()?;
                        if e as usize >= first_block {
                            return Err(words.error("faces must be of the first element block"));
                        }
                        if !(1..=4).contains(&f) {
                            return Err(words.error("a tetrahedron has the faces 1 to 4"));
                        }
                        Ok((e, f - 1))
                    })?;
                    mesh.side_sets.insert(name.clone(), faces).is_some()
                } else {
                    let (sets, numbers) = if section == "node_set" {
                        (&mut mesh.node_sets, &nodes)
                    } else {
                        (&mut mesh.element_sets, &elements)
                    };
                    let ids = lines.items(count, |words| numbers.find(words))?;
                    sets.insert(name.clone(), ids).is_some()
                };
                if duplicate {
                    return Err(ExchangeError::DuplicateName(name));
                }
            }
            "end" => {
                words.finish()?;
                break;
            }
            other => return Err(words.error(format!("unknown section \"{other}\""))),
        }
    }
    if let Some((line, _)) = lines.next() {
        return Err(ExchangeError::Line {
            line,
            reason: "there is text after \"end\"".to_string(),
        });
    }
    check_node_order(&mesh)?;
    Ok(mesh)
}

/// Lines with something on them, numbered from one, without comments.
struct Lines<'a> {
    inner: std::iter::Enumerate<std::str::Lines<'a>>,
    last: usize,
}

impl<'a> Lines<'a> {
    fn new(text: &'a str) -> Lines<'a> {
        Lines {
            inner: text
                .strip_prefix('\u{feff}')
                .unwrap_or(text)
                .lines()
                .enumerate(),
            last: 0,
        }
    }

    fn next(&mut self) -> Option<(usize, &'a str)> {
        for (i, line) in self.inner.by_ref() {
            self.last = i + 1;
            let line = without_comment(line).trim();
            if !line.is_empty() {
                return Some((i + 1, line));
            }
        }
        None
    }

    fn expect(&mut self, what: &str) -> Result<(usize, &'a str), ExchangeError> {
        self.next().ok_or_else(|| ExchangeError::Line {
            line: self.last,
            reason: format!("the file ends where {what} is expected"),
        })
    }

    /// `count` items over as many lines as they take. The last line must end
    /// with the last item.
    fn items<T>(
        &mut self,
        count: usize,
        mut item: impl FnMut(&mut Words) -> Result<T, ExchangeError>,
    ) -> Result<Vec<T>, ExchangeError> {
        let mut out = Vec::new();
        while out.len() < count {
            let mut words = Words::of(self.expect("a member of the set")?);
            while !words.rest.is_empty() {
                if out.len() == count {
                    return Err(words.error("the set has more members than announced"));
                }
                out.push(item(&mut words)?);
            }
        }
        Ok(out)
    }
}

/// The line up to a `#` outside quotes.
fn without_comment(line: &str) -> &str {
    let mut quoted = false;
    let mut escaped = false;
    for (i, c) in line.char_indices() {
        match c {
            _ if escaped => escaped = false,
            '\\' if quoted => escaped = true,
            '"' => quoted = !quoted,
            '#' if !quoted => return &line[..i],
            _ => {}
        }
    }
    line
}

/// The words of one line.
struct Words<'a> {
    line: usize,
    rest: &'a str,
}

impl<'a> Words<'a> {
    fn of((line, rest): (usize, &'a str)) -> Words<'a> {
        Words { line, rest }
    }

    fn error(&self, reason: impl Into<String>) -> ExchangeError {
        ExchangeError::Line {
            line: self.line,
            reason: reason.into(),
        }
    }

    fn next(&mut self) -> Result<&'a str, ExchangeError> {
        if self.rest.is_empty() {
            return Err(self.error("something is missing at the end of the line"));
        }
        let (word, rest) = self
            .rest
            .split_once(char::is_whitespace)
            .unwrap_or((self.rest, ""));
        self.rest = rest.trim_start();
        Ok(word)
    }

    fn number<T: FromStr>(&mut self) -> Result<T, ExchangeError> {
        let word = self.next()?;
        word.parse()
            .map_err(|_| self.error(format!("\"{word}\" is not a number that fits here")))
    }

    /// A name in quotes, with `\"` and `\\` for those two characters.
    fn name(&mut self) -> Result<String, ExchangeError> {
        let Some(body) = self.rest.strip_prefix('"') else {
            return Err(self.error("a set name must stand in quotes"));
        };
        let mut name = String::new();
        let mut chars = body.char_indices();
        while let Some((i, c)) = chars.next() {
            match c {
                '"' => {
                    self.rest = body[i + 1..].trim_start();
                    check_name(&name)?;
                    return Ok(name);
                }
                '\\' => match chars.next() {
                    Some((_, c @ ('"' | '\\'))) => name.push(c),
                    _ => return Err(self.error("a \\ must stand before \" or \\")),
                },
                c => name.push(c),
            }
        }
        Err(self.error("the set name does not end"))
    }

    fn finish(&self) -> Result<(), ExchangeError> {
        if self.rest.is_empty() {
            Ok(())
        } else {
            Err(self.error(format!("\"{}\" is too much on this line", self.rest)))
        }
    }
}

/// Numbers of the file and the places they stand for.
struct Numbers {
    what: &'static str,
    index: HashMap<u64, u32>,
}

impl Numbers {
    fn new(what: &'static str) -> Numbers {
        Numbers {
            what,
            index: HashMap::new(),
        }
    }

    fn add(&mut self, words: &mut Words) -> Result<(), ExchangeError> {
        let number: u64 = words.number()?;
        let next = self.index.len() as u32;
        if self.index.insert(number, next).is_some() {
            return Err(words.error(format!("{} {number} is there twice", self.what)));
        }
        Ok(())
    }

    fn find(&self, words: &mut Words) -> Result<u32, ExchangeError> {
        let number: u64 = words.number()?;
        self.index
            .get(&number)
            .copied()
            .ok_or_else(|| words.error(format!("{} {number} is not defined above", self.what)))
    }
}

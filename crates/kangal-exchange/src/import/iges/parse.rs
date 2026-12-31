// SPDX-License-Identifier: AGPL-3.0-or-later
//! The fixed-record form of an IGES 5.3 file: its sections, the global
//! parameters and the entities with their parameter data.
//!
//! An IGES file is 80-column records. Column 73 names the section (`S`
//! start, `G` global, `D` directory entry, `P` parameter data, `T`
//! terminate); columns 74 to 80 number the records of each section.
//!
//! - The global section is free-format parameters over columns 1 to 72.
//!   Its first two give the parameter and the record delimiter (`,` and
//!   `;` when left empty).
//! - A directory entry is two records of ten 8-column fields. The fields
//!   read here: entity type, parameter data pointer, transformation matrix
//!   pointer, status number (first record), and form number (second).
//!   Pointers to an entity are the record number of its first directory
//!   line, odd numbers 1, 3, 5, ...
//! - Parameter data is free-format over columns 1 to 64. Columns 66 to 72
//!   point back to the directory entry; one entity's records run until its
//!   record delimiter. The first parameter repeats the entity type.
//!
//! Values are integers, reals (`1.5`, `2.E3`, `1.0D-3`), Hollerith strings
//! `nH...` (n characters taken as they are, delimiters included) and empty
//! fields (a default). Nothing is interpreted here: `brep.rs` reads it.

use super::super::ImportError;
use std::collections::HashMap;

/// One parameter.
#[derive(Clone, Debug, PartialEq)]
pub enum Param {
    /// An empty field: the parameter's default.
    Empty,
    Int(i64),
    Real(f64),
    /// A Hollerith string, its characters as written.
    Str(String),
}

impl Param {
    /// A number (an integer reads as a real; empty reads as `None`).
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            Param::Int(v) => Some(*v as f64),
            Param::Real(v) => Some(*v),
            _ => None,
        }
    }

    /// An integer (a real with no fraction reads as one).
    pub fn as_i64(&self) -> Option<i64> {
        match self {
            Param::Int(v) => Some(*v),
            Param::Real(v) if v.fract() == 0.0 && v.abs() < 1e15 => Some(*v as i64),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Param::Str(s) => Some(s),
            _ => None,
        }
    }
}

/// The global section's parameters read here.
#[derive(Clone, Debug, PartialEq)]
pub struct Global {
    /// The parameter and record delimiters.
    pub delimiters: (u8, u8),
    /// The file name the sender gave (parameter 4).
    pub file_name: String,
    /// Model space scale (parameter 13), 1 by default.
    pub scale: f64,
    /// Units flag (parameter 14): 1 inch, 2 mm, 3 named by parameter 15,
    /// 4 foot, 5 mile, 6 metre, 7 km, 8 mil, 9 micron, 10 cm, 11 microinch.
    pub unit_flag: i64,
    /// Units name (parameter 15), for flag 3.
    pub unit_name: String,
    /// Minimum user-intended resolution (parameter 19), in model units.
    pub resolution: Option<f64>,
}

/// The status number's four two-digit parts.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub struct Status {
    /// 0 visible, 1 blanked.
    pub blank: u8,
    /// 0 independent, 1 physically dependent, 2 logically dependent, 3 both.
    pub subordinate: u8,
    /// 0 geometry, 1 annotation, 2 definition, 3 other, 4 logical, 5 2D
    /// parametric, 6 construction.
    pub entity_use: u8,
    pub hierarchy: u8,
}

/// One entity: its directory entry and its parameters.
#[derive(Clone, Debug, PartialEq)]
pub struct Entity {
    /// The record number of its first directory line (what pointers name).
    pub de: u32,
    pub kind: u32,
    pub form: i32,
    /// The directory entry of its transformation matrix (0: none).
    pub transform: u32,
    pub status: Status,
    /// The colour number field: 0 none, 1 to 8 the standard colours, a
    /// negative value a pointer to a colour definition (314).
    pub colour: i64,
    /// The parameters after the entity type.
    pub params: Vec<Param>,
}

impl Entity {
    /// Parameter `i` (from 1, the first after the entity type).
    pub fn param(&self, i: usize) -> &Param {
        static EMPTY: Param = Param::Empty;
        self.params.get(i.wrapping_sub(1)).unwrap_or(&EMPTY)
    }
}

/// The entities of a file by their directory pointer.
#[derive(Clone, Debug, Default)]
pub struct Graph {
    pub entities: Vec<Entity>,
    index: HashMap<u32, usize>,
}

impl Graph {
    pub fn get(&self, de: u32) -> Option<&Entity> {
        self.index.get(&de).map(|&i| &self.entities[i])
    }
}

/// A parsed file.
#[derive(Clone, Debug)]
pub struct File {
    pub global: Global,
    pub graph: Graph,
}

fn syntax(line: usize, what: impl std::fmt::Display) -> ImportError {
    ImportError::new("err_iges_syntax", format!("line {line}: {what}"))
}

fn not_iges(what: &str) -> ImportError {
    ImportError::new("err_iges_not_iges", what.into())
}

/// The 80-column records: by line breaks, or (a file written without
/// them) every 80 bytes. Trailing carriage returns go; short records are
/// padded with blanks.
fn records(bytes: &[u8]) -> Vec<Vec<u8>> {
    let has_breaks = bytes.iter().take(400).any(|&b| b == b'\n' || b == b'\r');
    let raw: Vec<&[u8]> = if has_breaks {
        bytes
            .split(|&b| b == b'\n')
            .map(|l| l.strip_suffix(b"\r").unwrap_or(l))
            .filter(|l| !l.iter().all(|b| b.is_ascii_whitespace()))
            .collect()
    } else {
        bytes.chunks(80).collect()
    };
    raw.into_iter()
        .map(|l| {
            let mut r = l.to_vec();
            r.resize(80.max(r.len()), b' ');
            r
        })
        .collect()
}

/// A free-format parameter stream: values split by `pd`, ended by `rd`.
/// Returns the values and the bytes used (up to and with the record
/// delimiter, or all).
pub fn values(
    text: &[u8],
    pd: u8,
    rd: u8,
    line: usize,
) -> Result<(Vec<Param>, usize), ImportError> {
    let mut out = Vec::new();
    let mut i = 0;
    loop {
        while i < text.len() && text[i] == b' ' {
            i += 1;
        }
        if i >= text.len() {
            return Ok((out, i));
        }
        let start = i;
        // A Hollerith string: digits, then H.
        let mut j = i;
        while j < text.len() && text[j].is_ascii_digit() {
            j += 1;
        }
        let value = if j > i && j < text.len() && (text[j] == b'H' || text[j] == b'h') {
            let n: usize = std::str::from_utf8(&text[i..j])
                .ok()
                .and_then(|s| s.parse().ok())
                .ok_or_else(|| syntax(line, "a string length"))?;
            let from = j + 1;
            let to = from.saturating_add(n).min(text.len());
            i = to;
            Param::Str(crate::import::legacy::text(&text[from..to]))
        } else {
            while i < text.len() && text[i] != pd && text[i] != rd {
                i += 1;
            }
            let word: String = String::from_utf8_lossy(&text[start..i])
                .chars()
                .filter(|c| !c.is_whitespace())
                .collect();
            number(&word).ok_or_else(|| syntax(line, format!("not a value: {word}")))?
        };
        while i < text.len() && text[i] == b' ' {
            i += 1;
        }
        out.push(value);
        match text.get(i) {
            Some(&c) if c == pd => i += 1,
            Some(&c) if c == rd => return Ok((out, i + 1)),
            None => return Ok((out, i)),
            Some(_) => return Err(syntax(line, "a value runs into the next")),
        }
    }
}

fn number(word: &str) -> Option<Param> {
    if word.is_empty() {
        return Some(Param::Empty);
    }
    let w = word.replace(['D', 'd'], "E");
    if !w.contains(['.', 'E', 'e']) {
        if let Ok(v) = w.parse::<i64>() {
            return Some(Param::Int(v));
        }
    }
    let w = if w.ends_with('.') { format!("{w}0") } else { w };
    let w = w.replace(".E", ".0E").replace(".e", ".0e");
    w.parse::<f64>()
        .ok()
        .filter(|v| v.is_finite())
        .map(Param::Real)
}

/// The two delimiters a global section starts with.
fn delimiters(g: &[u8]) -> (u8, u8) {
    let mut pd = b',';
    let mut i = 0;
    while i < g.len() && g[i] == b' ' {
        i += 1;
    }
    if g.get(i) == Some(&b'1') && matches!(g.get(i + 1), Some(b'H' | b'h')) {
        if let Some(&c) = g.get(i + 2) {
            pd = c;
        }
        i += 3;
    }
    // Past the first delimiter.
    while i < g.len() && g[i] != pd {
        i += 1;
    }
    i += 1;
    while i < g.len() && g[i] == b' ' {
        i += 1;
    }
    let rd = if g.get(i) == Some(&b'1') && matches!(g.get(i + 1), Some(b'H' | b'h')) {
        g.get(i + 2).copied().unwrap_or(b';')
    } else {
        b';'
    };
    (pd, rd)
}

fn field(r: &[u8], k: usize) -> &[u8] {
    &r[8 * k..8 * k + 8]
}

fn int_field(r: &[u8], k: usize, line: usize) -> Result<i64, ImportError> {
    let s = String::from_utf8_lossy(field(r, k));
    let t = s.trim();
    if t.is_empty() {
        return Ok(0);
    }
    t.parse()
        .map_err(|_| syntax(line, format!("directory field {}: {t}", k + 1)))
}

/// Parses an IGES file.
pub fn parse(bytes: &[u8]) -> Result<File, ImportError> {
    let recs = records(bytes);
    let section = |r: &Vec<u8>| r[72];
    if recs.is_empty() {
        return Err(not_iges("the file is empty"));
    }
    if recs.iter().any(|r| section(r) == b'C') {
        return Err(not_iges(
            "compressed IGES is not read; write the file uncompressed",
        ));
    }
    if !recs.iter().any(|r| section(r) == b'G') || !recs.iter().any(|r| section(r) == b'D') {
        return Err(not_iges("no global and directory sections in column 73"));
    }
    let mut g = Vec::new();
    let mut d: Vec<(usize, &Vec<u8>)> = Vec::new();
    let mut p: Vec<(usize, &Vec<u8>)> = Vec::new();
    let mut g_line = 0;
    for (n, r) in recs.iter().enumerate() {
        match section(r) {
            b'G' => {
                if g.is_empty() {
                    g_line = n + 1;
                }
                g.extend_from_slice(&r[..72]);
            }
            b'D' => d.push((n + 1, r)),
            b'P' => p.push((n + 1, r)),
            b'S' | b'T' => {}
            other => {
                return Err(syntax(
                    n + 1,
                    format!("section letter '{}' in column 73", other as char),
                ))
            }
        }
    }
    let (pd, rd) = delimiters(&g);
    let (gp, _) = values(&g, pd, rd, g_line)?;
    let gp_at = |i: usize| gp.get(i - 1).cloned().unwrap_or(Param::Empty);
    let global = Global {
        delimiters: (pd, rd),
        file_name: gp_at(4).as_str().unwrap_or("").to_owned(),
        scale: gp_at(13).as_f64().filter(|s| *s > 0.0).unwrap_or(1.0),
        unit_flag: gp_at(14).as_i64().unwrap_or(1),
        unit_name: gp_at(15).as_str().unwrap_or("").to_owned(),
        resolution: gp_at(19).as_f64().filter(|r| *r > 0.0),
    };
    if d.len() % 2 != 0 {
        return Err(syntax(
            d.last().map_or(0, |l| l.0),
            "a directory entry is cut short",
        ));
    }
    // Parameter data by the directory entry it points back to, in order.
    let mut text: HashMap<u32, (usize, Vec<u8>)> = HashMap::new();
    for &(n, r) in &p {
        let back = String::from_utf8_lossy(&r[65..72]);
        let de: u32 = back
            .trim()
            .parse()
            .map_err(|_| syntax(n, "a parameter line without its directory pointer"))?;
        let t = text.entry(de).or_insert_with(|| (n, Vec::new()));
        t.1.extend_from_slice(&r[..64]);
    }
    let mut graph = Graph::default();
    for pair in d.chunks(2) {
        let (n, a) = pair[0];
        let b = pair[1].1;
        let seq = String::from_utf8_lossy(&a[73..80]);
        let de: u32 = seq
            .trim()
            .parse()
            .map_err(|_| syntax(n, "a directory line without its number"))?;
        let kind = int_field(a, 0, n)?;
        let transform = int_field(a, 6, n)?;
        let status_text = String::from_utf8_lossy(field(a, 8)).replace(' ', "0");
        let digit = |k: usize| {
            status_text
                .get(2 * k..2 * k + 2)
                .and_then(|s| s.parse::<u8>().ok())
                .unwrap_or(0)
        };
        let status = Status {
            blank: digit(0),
            subordinate: digit(1),
            entity_use: digit(2),
            hierarchy: digit(3),
        };
        let form = int_field(b, 4, n + 1)?;
        // A colour field that does not read is no colour, not an error.
        let colour = int_field(b, 2, n + 1).unwrap_or(0);
        let params = match text.get(&de) {
            Some((line, t)) => {
                let (mut vs, _) = values(t, pd, rd, *line)?;
                if !vs.is_empty() {
                    vs.remove(0);
                }
                vs
            }
            None => Vec::new(),
        };
        graph.index.insert(de, graph.entities.len());
        graph.entities.push(Entity {
            de,
            kind: u32::try_from(kind).map_err(|_| syntax(n, "a negative entity type"))?,
            form: form as i32,
            transform: transform.unsigned_abs() as u32,
            status,
            colour,
            params,
        });
    }
    Ok(File { global, graph })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn values_read_numbers_strings_and_defaults() {
        let (v, used) = values(b"110,1.,2.5D1,,3HA,B,-4;rest", b',', b';', 1).unwrap();
        assert_eq!(
            v,
            vec![
                Param::Int(110),
                Param::Real(1.0),
                Param::Real(25.0),
                Param::Empty,
                Param::Str("A,B".into()),
                Param::Int(-4),
            ]
        );
        assert_eq!(&b"110,1.,2.5D1,,3HA,B,-4;rest"[used..], b"rest");
    }

    #[test]
    fn a_string_longer_than_the_file_ends_with_it() {
        for n in ["999", "18446744073709551615"] {
            let (v, _) = values(format!("{n}Habc").as_bytes(), b',', b';', 1).unwrap();
            assert_eq!(v, [Param::Str("abc".into())]);
        }
    }

    #[test]
    fn delimiters_default_and_given() {
        assert_eq!(delimiters(b",,4Hname;"), (b',', b';'));
        assert_eq!(delimiters(b"1H//1H#/4Hname#"), (b'/', b'#'));
    }
}

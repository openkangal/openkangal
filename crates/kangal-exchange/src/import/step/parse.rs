// SPDX-License-Identifier: AGPL-3.0-or-later
//! ISO 10303-21 (the STEP physical file): a tokenizer and the entity graph.
//!
//! The file is a header section and a data section of instances
//! `#id = NAME(params);` or, for a complex instance, `#id = (A(..) B(..));`.
//! Parameters are `$` (unset), `*` (derived), integers, reals, strings,
//! enumerations `.NAME.`, references `#id`, lists `(..)` and typed values
//! `NAME(..)`. Nothing is interpreted here: [`Graph`] holds every instance
//! by its id, and the mapping (`brep.rs`, `assembly.rs`) reads it.

use super::super::bounds::DEPTH;
use super::super::{legacy, ImportError};
use super::damage::{next_record, Damage};
use std::collections::HashMap;

/// One parameter of an instance.
#[derive(Clone, Debug, PartialEq)]
pub enum Param {
    /// `$`: no value.
    Null,
    /// `*`: a value derived from others.
    Derived,
    Int(i64),
    Real(f64),
    Str(String),
    /// `.NAME.`, without the dots (`.T.` is `T`).
    Enum(String),
    Ref(u64),
    List(Vec<Param>),
    /// A typed value `NAME(..)` inside a parameter list
    /// (`LENGTH_MEASURE(25.4)`).
    Typed(String, Vec<Param>),
}

impl Param {
    pub fn as_ref_id(&self) -> Option<u64> {
        match self {
            Param::Ref(id) => Some(*id),
            _ => None,
        }
    }

    /// A number (an integer reads as a real; a typed value as its first
    /// parameter).
    pub fn as_f64(&self) -> Option<f64> {
        match self {
            // `1.E999` is written like a number and is none.
            Param::Real(v) => Some(*v).filter(|v| v.is_finite()),
            Param::Int(v) => Some(*v as f64),
            Param::Typed(_, ps) => ps.first()?.as_f64(),
            _ => None,
        }
    }

    pub fn as_list(&self) -> Option<&[Param]> {
        match self {
            Param::List(items) => Some(items),
            _ => None,
        }
    }

    /// `.T.` true, `.F.` false.
    pub fn as_bool(&self) -> Option<bool> {
        match self {
            Param::Enum(e) if e == "T" => Some(true),
            Param::Enum(e) if e == "F" => Some(false),
            _ => None,
        }
    }

    pub fn as_str(&self) -> Option<&str> {
        match self {
            Param::Str(s) => Some(s),
            _ => None,
        }
    }

    pub fn as_enum(&self) -> Option<&str> {
        match self {
            Param::Enum(s) => Some(s),
            _ => None,
        }
    }
}

/// One record of an instance: an entity name and its parameters. A simple
/// instance has one, a complex instance one per entity it combines.
#[derive(Clone, Debug, PartialEq)]
pub struct Record {
    pub name: String,
    pub params: Vec<Param>,
}

/// An instance of the data section.
#[derive(Clone, Debug, PartialEq)]
pub struct Entity {
    pub records: Vec<Record>,
}

impl Entity {
    /// The record named `name` (upper case), for simple and complex
    /// instances alike.
    pub fn record(&self, name: &str) -> Option<&Record> {
        self.records.iter().find(|r| r.name == name)
    }

    pub fn is(&self, name: &str) -> bool {
        self.record(name).is_some()
    }

    /// The parameters of a simple instance named `name`.
    pub fn simple(&self, name: &str) -> Option<&[Param]> {
        match self.records.as_slice() {
            [r] if r.name == name => Some(&r.params),
            _ => None,
        }
    }

    /// The name an error message gives the instance: its entity, or for a
    /// complex instance the entity that says most (a B-spline before its
    /// supertypes), else every name joined.
    pub fn type_name(&self) -> String {
        match self.records.as_slice() {
            [r] => r.name.clone(),
            rs => rs
                .iter()
                .map(|r| r.name.as_str())
                .find(|n| n.contains("SPLINE") || n.contains("SURFACE") || n.contains("CURVE"))
                .map(str::to_owned)
                .unwrap_or_else(|| {
                    rs.iter()
                        .map(|r| r.name.as_str())
                        .collect::<Vec<_>>()
                        .join("+")
                }),
        }
    }
}

/// The parsed file: the schema names of the header and every instance of
/// the data section by id.
#[derive(Clone, Debug, Default)]
pub struct Graph {
    pub schema: Vec<String>,
    pub entities: HashMap<u64, Entity>,
    /// What of the file could not be read.
    pub damage: Damage,
    /// Millimetres in the unit of a file that names none
    /// ([`Taking::unit`](super::super::Taking)).
    pub unnamed: f64,
}

impl Graph {
    pub fn get(&self, id: u64) -> Option<&Entity> {
        self.entities.get(&id)
    }

    /// The ids of the simple or complex instances that have a record
    /// `name`, in increasing order.
    pub fn all(&self, name: &str) -> Vec<u64> {
        let mut ids: Vec<u64> = self
            .entities
            .iter()
            .filter(|(_, e)| e.is(name))
            .map(|(id, _)| *id)
            .collect();
        ids.sort_unstable();
        ids
    }
}

fn syntax(line: usize, what: &str) -> ImportError {
    ImportError::new("err_step_syntax", format!("line {line}: {what}"))
}

/// The tokenizer: a cursor over the bytes of the file that skips white
/// space and comments.
struct Lexer<'a> {
    bytes: &'a [u8],
    at: usize,
    line: usize,
    /// How many brackets are open.
    depth: usize,
}

impl<'a> Lexer<'a> {
    fn new(bytes: &'a [u8]) -> Self {
        Lexer {
            bytes,
            at: 0,
            line: 1,
            depth: 0,
        }
    }

    fn skip_space(&mut self) {
        while self.at < self.bytes.len() {
            match self.bytes[self.at] {
                b'\n' => {
                    self.line += 1;
                    self.at += 1;
                }
                b' ' | b'\t' | b'\r' => self.at += 1,
                b'/' if self.bytes.get(self.at + 1) == Some(&b'*') => {
                    self.at += 2;
                    while self.at < self.bytes.len()
                        && !(self.bytes[self.at] == b'*'
                            && self.bytes.get(self.at + 1) == Some(&b'/'))
                    {
                        if self.bytes[self.at] == b'\n' {
                            self.line += 1;
                        }
                        self.at += 1;
                    }
                    self.at = (self.at + 2).min(self.bytes.len());
                }
                _ => break,
            }
        }
    }

    fn peek(&mut self) -> Option<u8> {
        self.skip_space();
        self.bytes.get(self.at).copied()
    }

    fn expect(&mut self, c: u8) -> Result<(), ImportError> {
        if self.peek() == Some(c) {
            self.at += 1;
            Ok(())
        } else {
            Err(syntax(self.line, &format!("'{}' expected", c as char)))
        }
    }

    /// A keyword: letters, digits, `_` and `-` (`END-ISO-10303-21`),
    /// upper-cased.
    fn keyword(&mut self) -> Result<String, ImportError> {
        self.skip_space();
        let start = self.at;
        while self.at < self.bytes.len()
            && (self.bytes[self.at].is_ascii_alphanumeric()
                || self.bytes[self.at] == b'_'
                || self.bytes[self.at] == b'-')
        {
            self.at += 1;
        }
        if self.at == start {
            return Err(syntax(self.line, "a name expected"));
        }
        Ok(String::from_utf8_lossy(&self.bytes[start..self.at]).to_ascii_uppercase())
    }

    /// `#123`.
    fn id(&mut self) -> Result<u64, ImportError> {
        self.expect(b'#')?;
        let start = self.at;
        while self.at < self.bytes.len() && self.bytes[self.at].is_ascii_digit() {
            self.at += 1;
        }
        std::str::from_utf8(&self.bytes[start..self.at])
            .ok()
            .and_then(|s| s.parse().ok())
            .ok_or_else(|| syntax(self.line, "an instance number expected"))
    }

    /// `'...'`, a doubled quote standing for one, the Part 21 escapes
    /// decoded ([`decode`]).
    fn string(&mut self) -> Result<String, ImportError> {
        self.expect(b'\'')?;
        let mut out = Vec::new();
        loop {
            match self.bytes.get(self.at) {
                None => return Err(syntax(self.line, "a string is not closed")),
                Some(b'\'') if self.bytes.get(self.at + 1) == Some(&b'\'') => {
                    out.push(b'\'');
                    self.at += 2;
                }
                Some(b'\'') => {
                    self.at += 1;
                    break;
                }
                Some(&c) => {
                    if c == b'\n' {
                        self.line += 1;
                    }
                    out.push(c);
                    self.at += 1;
                }
            }
        }
        Ok(decode(&out))
    }

    /// An integer or a real: `12`, `-3.`, `1.5E-05`.
    fn number(&mut self) -> Result<Param, ImportError> {
        let start = self.at;
        let mut real = false;
        while let Some(&c) = self.bytes.get(self.at) {
            match c {
                b'0'..=b'9' | b'+' | b'-' => {}
                b'.' | b'E' | b'e' | b'D' | b'd' => real = true,
                _ => break,
            }
            self.at += 1;
        }
        let text = std::str::from_utf8(&self.bytes[start..self.at]).unwrap_or("");
        if !real {
            if let Ok(v) = text.parse::<i64>() {
                return Ok(Param::Int(v));
            }
        }
        // `1.` and `1.E5` are reals for STEP; Rust's parser takes both.
        // Some writers have the exponent of double precision, `1.D5`.
        (text.replace(['D', 'd'], "E").parse::<f64>())
            .map(Param::Real)
            .map_err(|_| syntax(self.line, &format!("'{text}' is not a number")))
    }

    /// One parameter.
    fn param(&mut self) -> Result<Param, ImportError> {
        match self.peek() {
            Some(b'$') => {
                self.at += 1;
                Ok(Param::Null)
            }
            Some(b'*') => {
                self.at += 1;
                Ok(Param::Derived)
            }
            Some(b'#') => self.id().map(Param::Ref),
            Some(b'\'') => self.string().map(Param::Str),
            Some(b'"') => {
                // A binary: kept as text.
                self.at += 1;
                let start = self.at;
                while self.at < self.bytes.len() && self.bytes[self.at] != b'"' {
                    self.at += 1;
                }
                let s = String::from_utf8_lossy(&self.bytes[start..self.at]).into_owned();
                self.expect(b'"')?;
                Ok(Param::Str(s))
            }
            Some(b'.') => {
                self.at += 1;
                let start = self.at;
                while self.at < self.bytes.len() && self.bytes[self.at] != b'.' {
                    self.at += 1;
                }
                let s = String::from_utf8_lossy(&self.bytes[start..self.at]).to_ascii_uppercase();
                self.expect(b'.')?;
                Ok(Param::Enum(s))
            }
            Some(b'(') => self.list().map(Param::List),
            Some(c) if c.is_ascii_digit() || c == b'-' || c == b'+' => self.number(),
            Some(c) if c.is_ascii_alphabetic() => {
                let name = self.keyword()?;
                let params = self.list()?;
                Ok(Param::Typed(name, params))
            }
            _ => Err(syntax(self.line, "a parameter expected")),
        }
    }

    /// `( p, p, ... )`, possibly empty. Brackets stand in each other at most
    /// [`DEPTH`] deep: each takes a piece of the stack.
    fn list(&mut self) -> Result<Vec<Param>, ImportError> {
        self.expect(b'(')?;
        if self.depth == DEPTH {
            let why = format!("brackets more than {DEPTH} deep");
            return Err(syntax(self.line, &why));
        }
        self.depth += 1;
        let out = self.items();
        self.depth -= 1;
        out
    }

    /// The parameters behind an open bracket, and its end.
    fn items(&mut self) -> Result<Vec<Param>, ImportError> {
        let mut out = Vec::new();
        if self.peek() == Some(b')') {
            self.at += 1;
            return Ok(out);
        }
        loop {
            out.push(self.param()?);
            match self.peek() {
                Some(b',') => self.at += 1,
                Some(b')') => {
                    self.at += 1;
                    return Ok(out);
                }
                _ => return Err(syntax(self.line, "',' or ')' expected")),
            }
        }
    }

    /// `#id = NAME(..);` or `#id = (A(..) B(..));`.
    fn instance(&mut self) -> Result<(u64, Entity), ImportError> {
        let id = self.id()?;
        self.expect(b'=')?;
        let records = if self.peek() == Some(b'(') {
            self.at += 1;
            let mut rs = Vec::new();
            while self.peek() != Some(b')') {
                rs.push(self.record()?);
            }
            if rs.is_empty() {
                return Err(syntax(self.line, "a name expected"));
            }
            self.at += 1;
            rs
        } else {
            vec![self.record()?]
        };
        self.expect(b';')?;
        Ok((id, Entity { records }))
    }

    /// `ENDSEC;`
    fn end_of_section(&mut self) -> Result<(), ImportError> {
        match self.keyword()?.as_str() {
            "ENDSEC" => self.expect(b';'),
            _ => Err(syntax(self.line, "ENDSEC expected")),
        }
    }

    /// Goes on at the byte `at`, further on, and counts the lines.
    fn go_to(&mut self, at: usize) {
        let passed = &self.bytes[self.at..at];
        self.line += passed.iter().filter(|b| **b == b'\n').count();
        self.at = at;
    }

    /// The number of the last line with something in it.
    fn last_line(&self) -> usize {
        let rest = self.bytes[self.at..].trim_ascii_end();
        self.line + rest.iter().filter(|b| **b == b'\n').count()
    }

    /// `NAME(params)`.
    fn record(&mut self) -> Result<Record, ImportError> {
        let name = self.keyword()?;
        let params = self.list()?;
        Ok(Record { name, params })
    }
}

/// Parses a STEP physical file.
pub fn parse(bytes: &[u8]) -> Result<Graph, ImportError> {
    let mut lx = Lexer::new(bytes);
    let mut graph = Graph {
        unnamed: 1.0,
        ..Graph::default()
    };
    let magic = lx.keyword()?;
    if magic != "ISO-10303-21" {
        return Err(ImportError::new(
            "err_step_not_step",
            "the file does not start with ISO-10303-21".into(),
        ));
    }
    lx.expect(b';')?;
    loop {
        let section = lx.keyword()?;
        match section.as_str() {
            "HEADER" => {
                lx.expect(b';')?;
                loop {
                    let name = lx.keyword()?;
                    if name == "ENDSEC" {
                        lx.expect(b';')?;
                        break;
                    }
                    let params = lx.list()?;
                    lx.expect(b';')?;
                    if name == "FILE_SCHEMA" {
                        if let Some(list) = params.first().and_then(Param::as_list) {
                            graph.schema = list
                                .iter()
                                .filter_map(|p| p.as_str().map(str::to_owned))
                                .collect();
                        }
                    }
                }
            }
            "DATA" => {
                // `DATA;` or `DATA('name', (schema));` (edition 3).
                if lx.peek() == Some(b'(') {
                    lx.list()?;
                }
                lx.expect(b';')?;
                if !data(&mut lx, &mut graph) {
                    break;
                }
            }
            "END-ISO-10303-21" => break,
            // Other sections (ANCHOR, REFERENCE, SIGNATURE of edition 3)
            // are skipped up to their ENDSEC.
            _ => loop {
                match lx.peek() {
                    None => return Ok(graph),
                    Some(b'\'') => {
                        lx.string()?;
                    }
                    Some(c) if c.is_ascii_alphabetic() => {
                        if lx.keyword()? == "ENDSEC" {
                            lx.expect(b';')?;
                            break;
                        }
                    }
                    Some(_) => lx.at += 1,
                }
            },
        }
        if lx.peek().is_none() {
            break;
        }
    }
    match graph.damage.refusal() {
        Some(why) if graph.entities.is_empty() => Err(why),
        _ => Ok(graph),
    }
}

/// The instances of a data section up to its end. One that cannot be read is
/// skipped and counted; false: the file ends in the middle.
fn data(lx: &mut Lexer, graph: &mut Graph) -> bool {
    loop {
        let (from, line) = (lx.at, lx.line);
        let why = match lx.peek() {
            Some(b'#') => match lx.instance() {
                Ok((id, entity)) => {
                    graph.entities.insert(id, entity);
                    continue;
                }
                Err(why) => why,
            },
            Some(b'E' | b'e') => match lx.end_of_section() {
                Ok(()) => return true,
                Err(why) => why,
            },
            Some(_) => syntax(lx.line, "an instance expected"),
            None => {
                graph.damage.cut_off = Some(lx.line);
                return false;
            }
        };
        // Back to where it began: what stopped it may be the next one's.
        (lx.at, lx.line) = (from, line);
        lx.depth = 0;
        lx.skip_space();
        let begun = lx.line;
        let Some(next) = next_record(lx.bytes, lx.at + 1) else {
            graph.damage.cut_off = Some(lx.last_line());
            graph.damage.first.get_or_insert(why);
            return false;
        };
        graph.damage.skip(begun, why);
        lx.go_to(next);
    }
}

/// The text of a Part 21 string: `\\` a backslash, `\X2\hhhh...\X0\`
/// UTF-16 code units, `\X4\hhhhhhhh...\X0\` code points, `\X\hh` a
/// Latin-1 byte, `\S\c` the character `c` + 128, `\Pc\` (a code page)
/// dropped; other bytes as UTF-8, or as [`legacy::text`].
fn decode(raw: &[u8]) -> String {
    if !raw.contains(&b'\\') {
        return legacy::text(raw);
    }
    let hex =
        |b: &[u8]| -> Option<u32> { u32::from_str_radix(std::str::from_utf8(b).ok()?, 16).ok() };
    let mut out = String::new();
    let mut plain = Vec::new();
    let flush = |out: &mut String, plain: &mut Vec<u8>| {
        out.push_str(&legacy::text(plain));
        plain.clear();
    };
    let mut i = 0;
    while i < raw.len() {
        let rest = &raw[i..];
        if rest.starts_with(b"\\\\") {
            plain.push(b'\\');
            i += 2;
        } else if rest.starts_with(b"\\X2\\") || rest.starts_with(b"\\X4\\") {
            flush(&mut out, &mut plain);
            let width = if rest[2] == b'2' { 4 } else { 8 };
            let Some(end) = rest[4..].windows(4).position(|w| w == b"\\X0\\") else {
                plain.extend_from_slice(rest);
                break;
            };
            let body = &rest[4..4 + end];
            let units: Vec<u32> = body.chunks(width).filter_map(hex).collect();
            if width == 4 {
                let units: Vec<u16> = units.iter().map(|&u| u as u16).collect();
                out.push_str(&String::from_utf16_lossy(&units));
            } else {
                out.extend(units.iter().filter_map(|&u| char::from_u32(u)));
            }
            i += 4 + end + 4;
        } else if rest.starts_with(b"\\X\\") && rest.len() >= 5 {
            flush(&mut out, &mut plain);
            match hex(&rest[3..5]).and_then(char::from_u32) {
                Some(c) => out.push(c),
                None => out.push('?'),
            }
            i += 5;
        } else if rest.starts_with(b"\\S\\") && rest.len() >= 4 {
            flush(&mut out, &mut plain);
            out.extend(char::from_u32(u32::from(rest[3]) + 128));
            i += 4;
        } else if rest.starts_with(b"\\P") && rest.get(3) == Some(&b'\\') {
            i += 4;
        } else {
            plain.push(raw[i]);
            i += 1;
        }
    }
    flush(&mut out, &mut plain);
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_number_without_end_is_none() {
        assert_eq!(Param::Real(f64::INFINITY).as_f64(), None);
        assert_eq!(Param::Real(2.5).as_f64(), Some(2.5));
    }

    #[test]
    fn simple_and_complex_instances_are_read() {
        let text = b"ISO-10303-21;\nHEADER;\nFILE_DESCRIPTION(('x'),'2;1');\n\
            FILE_SCHEMA(('CONFIG_CONTROL_DESIGN'));\nENDSEC;\n/* note */\nDATA;\n\
            #1=CARTESIAN_POINT('it''s',(0.,1.5E1,-2));\n\
            #2=(LENGTH_UNIT()NAMED_UNIT(*)SI_UNIT(.MILLI.,.METRE.));\n\
            #3=LENGTH_MEASURE_WITH_UNIT(LENGTH_MEASURE(25.4),#2);\n\
            ENDSEC;\nEND-ISO-10303-21;\n";
        let g = parse(text).unwrap();
        assert_eq!(g.schema, vec!["CONFIG_CONTROL_DESIGN"]);
        let p = g.get(1).unwrap().simple("CARTESIAN_POINT").unwrap();
        assert_eq!(p[0], Param::Str("it's".into()));
        assert_eq!(
            decode(b"Kapak \\X2\\011F00FC\\X0\\ a\\\\b \\X\\E9 \\S\\i"),
            "Kapak \u{11f}\u{fc} a\\b \u{e9} \u{e9}"
        );
        // Only `\Pc\` is a code page, no other letter before a `P`.
        assert_eq!(decode(b"\\PE\\AP0\\X2\\011F\\X0\\"), "AP0\u{11f}");
        assert_eq!(decode(b"\\X4\\0001F529\\X0\\"), "\u{1f529}");
        let xyz: Vec<f64> = p[1]
            .as_list()
            .unwrap()
            .iter()
            .map(|v| v.as_f64().unwrap())
            .collect();
        assert_eq!(xyz, vec![0.0, 15.0, -2.0]);
        let u = g.get(2).unwrap();
        assert!(u.is("LENGTH_UNIT") && u.is("SI_UNIT"));
        assert_eq!(
            u.record("SI_UNIT").unwrap().params[0],
            Param::Enum("MILLI".into())
        );
        let m = g
            .get(3)
            .unwrap()
            .simple("LENGTH_MEASURE_WITH_UNIT")
            .unwrap();
        assert_eq!(m[0].as_f64(), Some(25.4));
        assert_eq!(m[1], Param::Ref(2));
    }

    #[test]
    fn an_instance_of_nothing_is_refused() {
        let e = parse(b"ISO-10303-21;\nDATA;\n#1=();\nENDSEC;").unwrap_err();
        assert!(e.detail.contains("line 3"), "{}", e.detail);
    }

    #[test]
    fn brackets_deeper_than_any_file_needs_are_refused() {
        let nested = |n: usize| {
            let (open, close) = ("(".repeat(n), ")".repeat(n));
            let data = format!("#1=A({open}1{close});\n");
            parse(format!("ISO-10303-21;\nDATA;\n{data}ENDSEC;").as_bytes())
        };
        assert!(nested(DEPTH - 1).is_ok());
        for n in [DEPTH, 200_000, 1_000_000] {
            let e = nested(n).unwrap_err();
            assert_eq!(e.key, "err_step_syntax");
            assert!(e.detail.contains("deep"), "{}", e.detail);
        }
    }

    /// One bad record, whatever is wrong in it, costs itself only.
    #[test]
    fn a_record_that_cannot_be_read_is_skipped_and_counted() {
        let deep = "(".repeat(200_000);
        for bad in [
            "#2=B(1.2.3);",
            "#2=B(#1,,);",
            "#2=B('open);",
            "#2=B(1)",
            "#=B(1);",
            "#2 B(1);",
            "#2=();",
            "stray words",
            &format!("#2=B({deep}"),
        ] {
            let data = format!("#1=A('one');\n{bad}\n#3=C(#1);\n#4=D('it''s');");
            let text = format!("ISO-10303-21;\nDATA;\n{data}\nENDSEC;\nEND-ISO-10303-21;");
            let g = parse(text.as_bytes()).unwrap();
            let mut ids: Vec<u64> = g.entities.keys().copied().collect();
            ids.sort_unstable();
            let short: String = bad.chars().take(20).collect();
            assert_eq!(ids, [1, 3, 4], "{short}");
            assert_eq!((g.damage.records, g.damage.cut_off), (1, None), "{short}");
            assert_eq!(g.damage.lines, [4], "{short}");
            assert!(g.damage.said().unwrap().contains("line 4"), "{short}");
        }
    }

    #[test]
    fn a_file_cut_off_anywhere_keeps_what_is_whole() {
        let text = "ISO-10303-21;\nHEADER;\nENDSEC;\nDATA;\n#1=A('one');\n#2=B((1.,2.),#1);\n\
                    ENDSEC;\nEND-ISO-10303-21;\n";
        let end = text.find("ENDSEC;\nEND-").unwrap();
        for at in text.find("#2").unwrap()..end {
            let g = parse(&text.as_bytes()[..at]).unwrap();
            let whole = usize::from(text[..at].contains("#1);"));
            assert_eq!(g.entities.len(), 1 + whole, "{}", &text[..at]);
            assert!(g.damage.cut_off.is_some_and(|l| l == 5 || l == 6), "{at}");
        }
        assert_eq!(parse(text.as_bytes()).unwrap().damage, Damage::default());
        // Cut before the first record is whole, it is refused as cut off.
        let e = parse(&text.as_bytes()[..text.find("one").unwrap()]).unwrap_err();
        assert_eq!((e.key, &*e.detail), ("err_step_cut_off", "5"));
    }

    #[test]
    fn numbers_and_names_of_older_writers_are_read() {
        let g = parse(b"ISO-10303-21;DATA;#1=P('Geh\xe4use',6.D1,-2.5d-1);ENDSEC;").unwrap();
        let p = g.get(1).unwrap().simple("P").unwrap();
        assert_eq!(p[0].as_str(), Some("Geh\u{e4}use"));
        assert_eq!((p[1].as_f64(), p[2].as_f64()), (Some(60.0), Some(-0.25)));
    }

    #[test]
    fn a_broken_file_names_its_line() {
        let e = parse(b"ISO-10303-21;\nDATA;\n#1=LINE('',#2,;\nENDSEC;").unwrap_err();
        assert_eq!(e.key, "err_step_syntax");
        assert!(e.detail.contains("line 3"), "{}", e.detail);
    }
}

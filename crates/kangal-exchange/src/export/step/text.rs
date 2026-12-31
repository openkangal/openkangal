// SPDX-License-Identifier: AGPL-3.0-or-later
//! The text of a STEP physical file: numbers, strings, references and the
//! numbered entity list of the data section.

use glam::DVec3;
use std::collections::HashMap;

/// A real as Part 21 writes it: always with a decimal point (`1.`,
/// `0.25`, `1.5E-07`), the shortest text that reads back to the same
/// number.
pub fn real(v: f64) -> String {
    if v == 0.0 || !v.is_finite() {
        return "0.".into();
    }
    let a = v.abs();
    if (1e-5..1e15).contains(&a) {
        let s = format!("{v}");
        return if s.contains('.') { s } else { format!("{s}.") };
    }
    let s = format!("{v:E}");
    let (m, e) = s.split_once('E').unwrap_or((&s, "0"));
    let m = if m.contains('.') {
        m.to_owned()
    } else {
        format!("{m}.")
    };
    format!("{m}E{e}")
}

/// A string literal: quotes doubled, a backslash doubled, characters
/// outside printable ASCII as `\X2\hhhh\X0\`, those past `U+FFFF` as
/// `\X4\hhhhhhhh\X0\` (no pairs of surrogates: Part 21 has code points).
pub fn string(s: &str) -> String {
    let mut out = String::from("'");
    // The run of wide characters being written: 2 or 4 bytes each.
    let mut open = 0;
    let mut run = |out: &mut String, bytes: u8| {
        if open != bytes {
            if open != 0 {
                out.push_str("\\X0\\");
            }
            if bytes != 0 {
                out.push_str(&format!("\\X{bytes}\\"));
            }
            open = bytes;
        }
    };
    for c in s.chars() {
        match c {
            ' '..='~' => {
                run(&mut out, 0);
                match c {
                    '\'' => out.push_str("''"),
                    '\\' => out.push_str("\\\\"),
                    c => out.push(c),
                }
            }
            '\u{10000}'.. => {
                run(&mut out, 4);
                out.push_str(&format!("{:08X}", u32::from(c)));
            }
            _ => {
                run(&mut out, 2);
                out.push_str(&format!("{:04X}", u32::from(c)));
            }
        }
    }
    run(&mut out, 0);
    out.push('\'');
    out
}

/// `(a,b,c)`.
pub fn list<I: IntoIterator<Item = String>>(items: I) -> String {
    let v: Vec<String> = items.into_iter().collect();
    format!("({})", v.join(","))
}

/// `(#a,#b)`.
pub fn refs(ids: &[u64]) -> String {
    list(ids.iter().map(|i| format!("#{i}")))
}

/// `(x,y,z)`.
pub fn triple(p: DVec3) -> String {
    format!("({},{},{})", real(p.x), real(p.y), real(p.z))
}

/// The entities of the data section, numbered from 1 in the order they
/// were added (a reserved number is filled later).
#[derive(Default)]
pub struct Writer {
    lines: Vec<Option<String>>,
    directions: HashMap<[u64; 3], u64>,
}

impl Writer {
    /// Adds an entity (its text without `#n=` and `;`); its number.
    pub fn add(&mut self, text: String) -> u64 {
        self.lines.push(Some(text));
        self.lines.len() as u64
    }

    /// A number whose entity is given later with [`Writer::set`].
    pub fn reserve(&mut self) -> u64 {
        self.lines.push(None);
        self.lines.len() as u64
    }

    pub fn set(&mut self, id: u64, text: String) {
        self.lines[id as usize - 1] = Some(text);
    }

    pub fn point(&mut self, p: DVec3) -> u64 {
        self.add(format!("CARTESIAN_POINT('',{})", triple(p)))
    }

    /// A direction, shared by every use of the same one.
    pub fn direction(&mut self, d: DVec3) -> u64 {
        let key = [d.x.to_bits(), d.y.to_bits(), d.z.to_bits()];
        if let Some(&id) = self.directions.get(&key) {
            return id;
        }
        let id = self.add(format!("DIRECTION('',{})", triple(d)));
        self.directions.insert(key, id);
        id
    }

    /// `AXIS2_PLACEMENT_3D` at `origin` with axis `z` and reference
    /// direction `x`.
    pub fn placement(&mut self, origin: DVec3, z: DVec3, x: DVec3) -> u64 {
        let o = self.point(origin);
        let z = self.direction(z);
        let x = self.direction(x);
        self.add(format!("AXIS2_PLACEMENT_3D('',#{o},#{z},#{x})"))
    }

    /// The whole file: `header` holds the header entities.
    pub fn finish(self, header: &str) -> String {
        let mut out = String::with_capacity(64 * self.lines.len() + 512);
        out.push_str("ISO-10303-21;\nHEADER;\n");
        out.push_str(header);
        out.push_str("ENDSEC;\nDATA;\n");
        for (i, line) in self.lines.iter().enumerate() {
            let text = line.as_deref().unwrap_or("REPRESENTATION_ITEM('')");
            out.push_str(&format!("#{}={};\n", i + 1, text));
        }
        out.push_str("ENDSEC;\nEND-ISO-10303-21;\n");
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn reals_read_back_exactly_and_have_a_point() {
        for v in [
            1.0,
            -2.5,
            0.1 + 0.2,
            1e-7,
            -3.25e-12,
            6.02e23,
            123456.789,
            std::f64::consts::PI,
        ] {
            let s = real(v);
            assert!(s.contains('.'), "{s}");
            let back: f64 = s.replace("E", "e").parse().unwrap();
            assert_eq!(back, v, "{s}");
        }
        assert_eq!(real(0.0), "0.");
        assert_eq!(real(-0.0), "0.");
        assert_eq!(real(25.4), "25.4");
        assert_eq!(real(10.0), "10.");
    }

    #[test]
    fn strings_escape_quotes_backslashes_and_wide_characters() {
        assert_eq!(string("Pin's"), "'Pin''s'");
        assert_eq!(string("a\\b"), "'a\\\\b'");
        assert_eq!(string("Kapak ğ"), "'Kapak \\X2\\011F\\X0\\'");
        assert_eq!(
            string("\u{1f529}ğü M8"),
            "'\\X4\\0001F529\\X0\\\\X2\\011F00FC\\X0\\ M8'"
        );
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
// Additional permission under section 7 of the GNU AGPL, version 3:
// If you convey this file, unmodified and in source or compiled form, as
// part of a model exported by OpenKangal, the rest of that exported model
// (its data, equations, parameters and any code of your own) is not covered
// by the GNU AGPL because of this file, and you may convey the whole under
// terms of your choice. Keep this notice and the address of the source of
// this file with it. Modified versions of this file remain under the AGPL.
// This permission holds for files that carry this notice only.
//! The data of a model as the file beside the library: JSON, of which this
//! reads just what it writes.

use crate::network::Network;
use std::fmt::Write as _;

/// The form of the data; another one is not read.
const FORM: f64 = 1.0;

impl Network {
    pub fn to_text(&self) -> String {
        let list = |all: &[f64]| {
            let each: Vec<String> = all.iter().map(|v| format!("{v:?}")).collect();
            each.join(", ")
        };
        let mut out = String::from("{\n");
        let _ = writeln!(out, "  \"form\": {FORM:?},");
        let _ = writeln!(out, "  \"start\": {:?},", self.start);
        let _ = writeln!(out, "  \"resistance\": [{}],", list(&self.resistance));
        let _ = writeln!(out, "  \"time\": [{}]", list(&self.time));
        out.push_str("}\n");
        out
    }

    /// None: it is not such a text.
    pub fn from_text(text: &str) -> Option<Network> {
        let mut form = None;
        let mut start = None;
        let mut resistance = None;
        let mut time = None;
        let mut rest = Rest(text);
        rest.sign('{')?;
        loop {
            let name = rest.name()?;
            rest.sign(':')?;
            match name {
                "form" => form = Some(rest.number()?),
                "start" => start = Some(rest.number()?),
                "resistance" => resistance = Some(rest.list()?),
                "time" => time = Some(rest.list()?),
                _ => return None,
            }
            if rest.sign(',').is_none() {
                break;
            }
        }
        rest.sign('}')?;
        (rest.0.trim().is_empty() && form == Some(FORM)).then_some(Network {
            start: start?,
            resistance: resistance?,
            time: time?,
        })
    }
}

/// What is not read yet.
struct Rest<'a>(&'a str);

impl<'a> Rest<'a> {
    fn sign(&mut self, sign: char) -> Option<()> {
        self.0 = self.0.trim_start().strip_prefix(sign)?;
        Some(())
    }

    /// A text without any sign that is written otherwise in JSON.
    fn name(&mut self) -> Option<&'a str> {
        self.sign('"')?;
        let (name, rest) = self.0.split_once('"')?;
        self.0 = rest;
        Some(name)
    }

    fn number(&mut self) -> Option<f64> {
        let text = self.0.trim_start();
        let is_part = |c: char| c.is_ascii_digit() || "+-.eE".contains(c);
        let end = text.find(|c| !is_part(c)).unwrap_or(text.len());
        let (number, rest) = text.split_at(end);
        self.0 = rest;
        number.parse().ok()
    }

    fn list(&mut self) -> Option<Vec<f64>> {
        self.sign('[')?;
        let mut out = vec![self.number()?];
        while self.sign(',').is_some() {
            out.push(self.number()?);
        }
        self.sign(']')?;
        Some(out)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn every_digit_comes_back_and_nothing_else_is_read() {
        let own = Network {
            start: 293.15,
            resistance: vec![0.1 + 0.2, -1e-17, 1.0 / 3.0],
            time: vec![1e-300, 2.0, 1e21],
        };
        let text = own.to_text();
        assert_eq!(Network::from_text(&text), Some(own));
        let bad = [
            String::new(),
            "{}".to_owned(),
            text.replace("\"form\": 1.0", "\"form\": 2.0"),
            text.replace("start", "begin"),
            text.replace("2.0,", "NaN,"),
            text[..text.len() - 3].to_owned(),
            format!("{text}x"),
        ];
        for bad in bad {
            assert_eq!(Network::from_text(&bad), None, "{bad}");
        }
    }
}

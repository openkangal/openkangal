// SPDX-License-Identifier: AGPL-3.0-or-later
//! What of a STEP file cannot be read (docs/design/import.md, "A damaged
//! file"): a record nothing needs, or an end that was cut off, does not cost
//! the rest. What needs a lost record is refused for itself; what was lost
//! is always said.

use super::super::ImportError;

/// How many lines are named; the rest is counted.
const NAMED: usize = 5;

/// The records of a file that were skipped, and where it ends too early.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Damage {
    pub records: usize,
    /// The lines of the first ones.
    pub lines: Vec<usize>,
    /// Why the first cannot be read.
    pub first: Option<ImportError>,
    /// The line at which the file ends in the middle.
    pub cut_off: Option<usize>,
}

impl Damage {
    pub(super) fn skip(&mut self, line: usize, why: ImportError) {
        self.records += 1;
        if self.lines.len() < NAMED && !self.lines.contains(&line) {
            self.lines.push(line);
        }
        self.first.get_or_insert(why);
    }

    /// In words; `None`: the file is whole.
    pub fn said(&self) -> Option<String> {
        let mut said = Vec::new();
        if self.records > 0 {
            let lines: Vec<String> = self.lines.iter().map(usize::to_string).collect();
            let more = if self.records > lines.len() {
                ", ..."
            } else {
                ""
            };
            let (what, at) = match self.records {
                1 => ("1 record that cannot be read was".to_owned(), "line"),
                n => (format!("{n} records that cannot be read were"), "lines"),
            };
            said.push(format!("{what} left out ({at} {}{more})", lines.join(", ")));
        }
        if let Some(line) = self.cut_off {
            said.push(format!(
                "the file ends in the middle, at line {line}: what came after is missing"
            ));
        }
        (!said.is_empty()).then(|| said.join("; "))
    }

    /// Why a file with this damage gave nothing.
    pub(super) fn refusal(&self) -> Option<ImportError> {
        match self.cut_off {
            Some(line) => Some(ImportError::new("err_step_cut_off", line.to_string())),
            None => self.first.clone(),
        }
    }
}

/// Where the next record begins behind `from`: at a `#`, a number and a `=`
/// after a `;` or at the start of a line, or at the end of the section.
pub(super) fn next_record(bytes: &[u8], from: usize) -> Option<usize> {
    // Only blanks since a `;` or the start of a line.
    let mut fresh = false;
    for (at, &b) in bytes.iter().enumerate().skip(from) {
        match b {
            b';' | b'\n' => fresh = true,
            b' ' | b'\t' | b'\r' => {}
            b'#' if fresh && begins(&bytes[at + 1..]) => return Some(at),
            b'E' if fresh && bytes[at..].starts_with(b"ENDSEC") => return Some(at),
            _ => fresh = false,
        }
    }
    None
}

/// Does a number and a `=` follow?
fn begins(rest: &[u8]) -> bool {
    let digits = rest.iter().take_while(|b| b.is_ascii_digit()).count();
    let mut after = rest[digits..].iter().filter(|b| !b.is_ascii_whitespace());
    digits > 0 && after.next() == Some(&b'=')
}

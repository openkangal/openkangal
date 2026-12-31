// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part's own thread table (docs/design/hole-extras.md): threads that are
//! in no table of the program, written as rows of text
//! `name; major; pitch; tap drill; form`.

use crate::body::{Detail, Failure};
use crate::doc::{Document, Hole, HoleRules, OwnThread, ThreadStandard};
use kangal_standard::thread::{ThreadForm, ThreadSize};

/// The columns of a row, as the window and the text name them.
pub const OWN_COLUMNS: &str = "name; major; pitch; tap drill; 60 or 55";

fn size(row: &OwnThread) -> ThreadSize {
    ThreadSize {
        name: "",
        diameter: row.diameter,
        pitch: row.pitch,
        form: match row.fifty_five {
            true => ThreadForm::FiftyFive,
            false => ThreadForm::Sixty,
        },
    }
}

impl OwnThread {
    /// The diameter drilled before tapping.
    pub fn tap_drill(&self) -> f64 {
        self.drill.unwrap_or(self.diameter - self.pitch)
    }

    /// Gives `hole` this thread: typed values with its name beside them, and
    /// the tap drill as the hole.
    pub fn give(&self, hole: &mut Hole) {
        hole.thread.standard = ThreadStandard::Custom;
        hole.thread.diameter = self.diameter;
        hole.thread.pitch = self.pitch;
        hole.diameter = self.tap_drill();
        hole.more.own_thread = Some(self.name.clone());
    }
}

/// The own thread `hole` was given, while it still has its values.
pub fn own_of(doc: &Document, hole: &Hole) -> Option<usize> {
    own_in(&doc.state.hole_rules, hole)
}

/// [`own_of`] with the rules of the part.
pub fn own_in(rules: &HoleRules, hole: &Hole) -> Option<usize> {
    let name = hole.more.own_thread.as_ref()?;
    let same = |a: f64, b: f64| (a - b).abs() < 1e-9;
    rules.threads.iter().position(|t| {
        t.name == *name
            && hole.thread.standard == ThreadStandard::Custom
            && same(t.diameter, hole.thread.diameter)
            && same(t.pitch, hole.thread.pitch)
    })
}

/// The rows as text, one to a line.
pub fn own_table(rows: &[OwnThread]) -> String {
    let line = |t: &OwnThread| {
        let mm = super::fit::mm;
        let drill = t.drill.map(mm).unwrap_or_default();
        let form = if t.fifty_five { 55 } else { 60 };
        let (d, p) = (mm(t.diameter), mm(t.pitch));
        format!("{}; {d}; {p}; {drill}; {form}", t.name)
    };
    rows.iter().map(line).collect::<Vec<_>>().join("\n")
}

fn wrong(key: &'static str, line: usize) -> Failure {
    Failure {
        key,
        detail: Some(Detail::raw(line.to_string())),
    }
}

/// Reads rows of text; the failure carries the number of the line.
pub fn read_own(text: &str) -> Result<Vec<OwnThread>, Failure> {
    let mut out: Vec<OwnThread> = Vec::new();
    for (n, line) in (1..).zip(text.lines()) {
        if line.trim().is_empty() {
            continue;
        }
        let cells: Vec<&str> = line.split(';').map(str::trim).collect();
        let number = |k: usize| -> Result<Option<f64>, Failure> {
            match cells.get(k).copied().unwrap_or("") {
                "" => Ok(None),
                text => match text.replace(',', ".").parse::<f64>() {
                    Ok(v) if v.is_finite() => Ok(Some(v)),
                    _ => Err(wrong("err_own_thread_number", n)),
                },
            }
        };
        let name = cells[0];
        if name.is_empty() || out.iter().any(|t| t.name == name) {
            return Err(wrong("err_own_thread_name", n));
        }
        let (Some(diameter), Some(pitch)) = (number(1)?, number(2)?) else {
            return Err(wrong("err_own_thread_number", n));
        };
        if !(pitch > 0.0 && pitch < diameter / 2.0) {
            return Err(wrong("err_own_thread_pitch", n));
        }
        let fifty_five = match number(4)? {
            None => false,
            Some(v) if v == 60.0 => false,
            Some(v) if v == 55.0 => true,
            Some(_) => return Err(wrong("err_own_thread_form", n)),
        };
        let row = OwnThread {
            name: name.to_owned(),
            diameter,
            pitch,
            drill: number(3)?,
            fifty_five,
        };
        // Between a quarter of a pitch under the minor diameter and the pitch
        // diameter: else the tap has nothing to cut or does not go in.
        let s = size(&row);
        let span = s.minor_internal() - pitch / 4.0..=s.pitch_diameter();
        if row.drill.is_some_and(|d| !span.contains(&d)) {
            return Err(wrong("err_own_thread_drill", n));
        }
        out.push(row);
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::doc::FeatureId;

    #[test]
    fn rows_are_read_written_and_given_to_a_hole() {
        let text = "Lamp 14; 13.9; 2.822; 11.6; 55\nCamera; 6.35; 1.27; ; 60";
        let rows = read_own(text).unwrap();
        assert_eq!(rows.len(), 2);
        assert!(rows[0].fifty_five && rows[1].drill.is_none());
        assert_eq!(read_own(&own_table(&rows)).unwrap(), rows);
        let mut hole = Hole::new(FeatureId(1));
        hole.thread.threaded = true;
        rows[1].give(&mut hole);
        assert!((hole.diameter - 5.08).abs() < 1e-12);
        let mut doc = Document::new();
        doc.state.hole_rules.threads = rows;
        assert_eq!(own_of(&doc, &hole), Some(1));
        hole.thread.pitch = 1.0;
        assert_eq!(own_of(&doc, &hole), None);
    }

    #[test]
    fn a_wrong_row_is_told_by_its_number() {
        let key = |text: &str| read_own(text).unwrap_err().key;
        assert_eq!(key("A; 10; 1.5\nA; 12; 1.5"), "err_own_thread_name");
        assert_eq!(key("A; ten; 1.5"), "err_own_thread_number");
        assert_eq!(key("A; 10; 5"), "err_own_thread_pitch");
        assert_eq!(key("A; 10; 1.5; 8.5; 45"), "err_own_thread_form");
        assert_eq!(key("A; 10; 1.5; 9.9"), "err_own_thread_drill");
        assert_eq!(key("A; 10; 1.5; 6"), "err_own_thread_drill");
        let second = read_own("A; 10; 1.5\n\nB; 1; 1").unwrap_err();
        assert_eq!(second.detail, Some(Detail::raw("3")));
    }
}

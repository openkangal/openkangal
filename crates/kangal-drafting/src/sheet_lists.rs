// SPDX-License-Identifier: AGPL-3.0-or-later
//! What stands on the title block of a sheet (docs/design/drawing-sheets.md,
//! "Notes of the block" and "List of changes"): the notes that hold for the
//! whole drawing, a row each, and above them the changes, the newest next to
//! the block. A drawing without notes and changes has neither.

use crate::drafting_symbols::table::{Align, Growth, Table};
use crate::drafting_symbols::{line, text, Style};
use crate::drawing::{DrawingSheet, Orientation};
use crate::drawing_pens::{MARGIN, MARGIN_LEFT, TITLE_BLOCK};
use crate::drawing_style::{DrawingStyle, Pens};
use glam::DVec2;
use kangal_kernel::draw2d::{Anchor, Stroke};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// The notes with a row of their own in the window, by the name a text of the
/// sheet reads them with (`<General tolerance>`).
pub const NOTES: [&str; 5] = [
    "General tolerance",
    "Edges",
    "Surface",
    "Units",
    "Copyright",
];
/// The height of one note above the block, mm.
const NOTE_ROW: f64 = 8.0;
/// The height of one change, mm.
const CHANGE_ROW: f64 = 6.0;
/// The letters in the list, mm: small enough for its rows on every paper.
const CHANGE_LETTERS: f64 = 2.5;
/// So many changes stand on the sheet; the older ones are told in one line.
pub const SHOWN: usize = 8;
/// The letters changes are counted with: those easily read as another are
/// left out.
const LETTERS: &[u8] = b"ABCDEFGHJKLMNPRTUVWY";

/// A change of the drawing.
#[derive(Clone, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub struct Change {
    /// `A`, `B`, ... or a number.
    pub letter: String,
    /// The field of the sheet's grid it is in (`C7`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub zone: String,
    pub text: String,
    /// `2026-12-30`.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub date: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub who: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub approved: String,
    /// The revision and iteration in the vault it was taken from (`B.3`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub version: String,
}

/// What all sheets of a drawing have in common, as each needs it to be drawn;
/// the file keeps it once (`Drawing::dress`).
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Common {
    pub style: Option<DrawingStyle>,
    pub notes: BTreeMap<String, String>,
    pub changes: Vec<Change>,
}

/// The `n`th letter, from 1: `A` ... `Y`, `AA`, `AB`.
pub fn change_letter(mut n: usize) -> String {
    let mut out = Vec::new();
    while n > 0 {
        n -= 1;
        out.push(char::from(LETTERS[n % LETTERS.len()]));
        n /= LETTERS.len();
    }
    out.iter().rev().collect()
}

/// What the change after `changes` is called: the letter after the highest one
/// in use, a number where the last one has one.
pub fn next_change(changes: &[Change]) -> String {
    let last = changes.last().map(|c| c.letter.trim());
    if let Some(n) = last.and_then(|l| l.parse::<u32>().ok()) {
        return (n + 1).to_string();
    }
    let place = |letter: &str| {
        letter.bytes().try_fold(0usize, |n, b| {
            let at = LETTERS.iter().position(|l| *l == b.to_ascii_uppercase())?;
            n.checked_mul(LETTERS.len())?.checked_add(at + 1)
        })
    };
    let highest = changes.iter().filter_map(|c| place(c.letter.trim())).max();
    change_letter(highest.unwrap_or(0) + 1)
}

/// The letter of grid row `j` (ISO 5457 leaves out I and O).
pub fn grid_letter(j: usize) -> String {
    let letters: Vec<char> = ('A'..='Z').filter(|c| !matches!(c, 'I' | 'O')).collect();
    let n = letters.len();
    if j < n {
        letters[j].to_string()
    } else {
        format!("{}{}", letters[(j / n - 1) % n], letters[j % n])
    }
}

/// The field of the grid of `sheet` point `p` is in, `C7`; `None`: it is not
/// inside the frame, or the sheet has none.
pub fn zone(sheet: &DrawingSheet, p: DVec2) -> Option<String> {
    let lo = DVec2::new(MARGIN_LEFT, MARGIN);
    let hi = sheet.size() - DVec2::splat(MARGIN);
    if sheet.no_frame || !(p.cmpge(lo).all() && p.cmple(hi).all()) {
        return None;
    }
    let (long, short) = sheet.grid();
    let (cols, rows) = match sheet.orientation {
        Orientation::Landscape => (long, short),
        Orientation::Portrait => (short, long),
    };
    let at = |share: f64, n: usize| ((share * n as f64) as usize).min(n - 1);
    let col = at((p.x - lo.x) / (hi.x - lo.x), cols);
    let row = at((hi.y - p.y) / (hi.y - lo.y), rows);
    Some(format!("{}{}", grid_letter(row), col + 1))
}

impl DrawingSheet {
    /// The notes that hold on it: those of the drawing, its own instead where
    /// it has some.
    pub fn all_notes(&self) -> BTreeMap<String, String> {
        let mut out = self.common.notes.clone();
        out.extend(self.notes.iter().map(|(k, v)| (k.clone(), v.clone())));
        out.retain(|_, v| !v.trim().is_empty());
        out
    }

    /// The rows its notes take on the built-in block: the usual ones in their
    /// order, then those with a name of their own.
    fn note_rows(&self) -> Vec<(String, String)> {
        if self.no_title_block || self.template.is_some() {
            // A block from a file says them where it names them.
            return Vec::new();
        }
        let mut all = self.all_notes();
        let usual = NOTES.iter().filter_map(|n| all.remove_entry(*n));
        let mut out: Vec<_> = usual.collect();
        out.extend(all);
        out
    }

    /// How high the title block is itself, mm.
    fn block_height(&self) -> f64 {
        match &self.template {
            _ if self.no_title_block => 0.0,
            Some(t) => t.block_size().unwrap_or(TITLE_BLOCK).y,
            None => TITLE_BLOCK.y,
        }
    }

    /// Does its frame come from a file, so that nobody knows where the block
    /// in it ends?
    fn own_frame(&self) -> bool {
        !self.no_title_block && self.template.as_ref().is_some_and(|t| t.whole)
    }

    /// How high its notes and changes stand on the title block, mm.
    pub fn lists_height(&self) -> f64 {
        let notes = NOTE_ROW * self.note_rows().len() as f64;
        match self.change_table() {
            Some(t) if !self.own_frame() => notes + CHANGE_ROW * t.rows.len() as f64,
            _ => notes,
        }
    }

    /// The changes as a table; `None`: there are none.
    fn change_table(&self) -> Option<Table> {
        let all = &self.common.changes;
        if all.is_empty() {
            return None;
        }
        let mut rows = vec![["Rev", "Zone", "Change", "Date", "By", "Approved"]
            .map(str::to_owned)
            .to_vec()];
        for c in all.iter().rev().take(SHOWN) {
            let row = [&c.letter, &c.zone, &c.text, &c.date, &c.who, &c.approved];
            rows.push(row.map(|t| t.replace('\n', " ")).to_vec());
        }
        if all.len() > SHOWN {
            let older = format!("{} older changes: see the list", all.len() - SHOWN);
            rows.push(vec![String::new(), String::new(), older]);
        }
        let widths = [12.0, 14.0, 84.0, 24.0, 23.0, 23.0];
        Some(Table {
            widths: widths.map(Some).to_vec(),
            align: vec![Align::Center, Align::Center, Align::Left, Align::Center],
            rows,
            header: true,
            row_height: CHANGE_ROW,
            growth: match self.own_frame() {
                true => Growth::Down,
                false => Growth::Up,
            },
        })
    }

    /// Its notes and changes, drawn.
    pub fn list_strokes(&self) -> Vec<Stroke> {
        let mut out = Vec::new();
        let size = self.size();
        let left = size.x - MARGIN - TITLE_BLOCK.x;
        let mut y = MARGIN + self.block_height();
        let pens = Pens::of(self.common.style.as_ref());
        let rows = self.note_rows();
        for (name, value) in rows.iter().rev() {
            let lo = DVec2::new(left, y);
            let hi = lo + DVec2::new(TITLE_BLOCK.x, NOTE_ROW);
            out.push(line(DVec2::new(lo.x, hi.y), hi, pens.thin));
            out.push(line(lo, DVec2::new(lo.x, hi.y), pens.frame));
            out.push(line(DVec2::new(hi.x, lo.y), hi, pens.frame));
            let mut write = |at: DVec2, h: f64, anchor, said: &str| {
                out.push(text(at, h, 0.0, anchor, said, pens.thin));
            };
            let head = lo + DVec2::new(1.5, NOTE_ROW - 1.0);
            write(head, 1.8, Anchor::TopLeft, name);
            let said = value.replace('\n', " ");
            write(lo + DVec2::splat(1.5), 2.5, Anchor::BottomLeft, &said);
            y += NOTE_ROW;
        }
        if let Some(t) = self.change_table() {
            let at = match self.own_frame() {
                true => DVec2::new(left, size.y - MARGIN),
                false => DVec2::new(left, y),
            };
            let style = Style {
                text_height: CHANGE_LETTERS,
                ..crate::drawing_style::notes(self.common.style.as_ref())
            };
            out.extend(t.strokes(at, &style));
        }
        out
    }

    /// How notes and tables are drawn on it.
    pub fn style(&self) -> Style {
        crate::drawing_style::notes(self.common.style.as_ref())
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn change(letter: &str) -> Change {
        Change {
            letter: letter.into(),
            text: format!("Change {letter}"),
            ..Change::default()
        }
    }

    #[test]
    fn letters_leave_out_what_is_misread() {
        let said = [1, 2, 8, 9, 20, 21, 22].map(change_letter);
        assert_eq!(said, ["A", "B", "H", "J", "Y", "AA", "AB"]);
        assert_eq!(next_change(&[]), "A");
        assert_eq!(next_change(&[change("H")]), "J");
        assert_eq!(next_change(&[change("X"), change("Y")]), "AA");
        assert_eq!(next_change(&[change("9")]), "10");
    }

    #[test]
    fn the_newest_change_stands_next_to_the_block() {
        let mut s = DrawingSheet::new(1, "S".into());
        assert_eq!(s.lists_height(), 0.0);
        assert!(s.list_strokes().is_empty());
        s.common.changes = (1..=10).map(|n| change(&change_letter(n))).collect();
        let t = s.change_table().unwrap();
        assert_eq!(t.rows.len(), 10, "a head, eight changes, the rest in one");
        assert_eq!(t.rows[1][0], "K");
        assert_eq!(t.rows[9][2], "2 older changes: see the list");
        assert_eq!(s.lists_height(), 60.0);
    }

    #[test]
    fn a_note_of_the_sheet_stands_in_place_of_the_drawings() {
        let mut s = DrawingSheet::new(1, "S".into());
        s.common.notes = [("Edges", "broken 0.3"), ("Surface", "Ra 3.2")]
            .map(|(k, v)| (k.to_owned(), v.to_owned()))
            .into();
        s.notes.insert("Edges".into(), "sharp".into());
        let rows = s.note_rows();
        assert_eq!(rows[0], ("Edges".into(), "sharp".into()));
        assert_eq!((rows.len(), s.lists_height()), (2, 16.0));
        s.no_title_block = true;
        assert_eq!(s.lists_height(), 0.0);
    }

    #[test]
    fn a_place_on_the_sheet_has_a_field() {
        let s = DrawingSheet::new(1, "S".into());
        assert_eq!(zone(&s, DVec2::new(21.0, 830.0)).as_deref(), Some("A1"));
        assert_eq!(zone(&s, DVec2::new(1178.0, 830.0)).as_deref(), Some("A24"));
        assert_eq!(zone(&s, DVec2::new(5.0, 5.0)), None);
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a drawing says of a hole (docs/design/shop-notes.md): its data as the
//! part has them, which of them a note writes, and the rows of a hole table.
//! The words are made anew from the data each time, so a note says what the
//! hole is.

mod find;
mod table;

pub use find::{at, measured, refresh};
pub(crate) use table::table as table_of;
pub use table::{filled, HoleTableLook, DETAIL_COLUMNS, KIND_COLUMNS};

use crate::drafting_symbols::hole_signs::HoleSign;
use crate::drafting_symbols::{Style, TextBlock};
use crate::drawing_dim::StoredTolerance;
use glam::{DVec2, DVec3};
use serde::{Deserialize, Serialize};

fn is_false(b: &bool) -> bool {
    !*b
}

fn no_tolerance(t: &StoredTolerance) -> bool {
    *t == StoredTolerance::None
}

/// The thread of a hole.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HoleThread {
    /// `M8`, `M10x1`, `1/4-20 UNC`.
    pub name: String,
    #[serde(default, skip_serializing_if = "is_false")]
    pub left: bool,
    /// Its depth, mm; absent: as far as the hole goes.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth: Option<f64>,
}

/// The wider top of a hole; lengths in mm, angles in degrees.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub enum HoleHead {
    Bore {
        diameter: f64,
        depth: f64,
    },
    Sink {
        diameter: f64,
        angle: f64,
    },
    /// A bore with a cone below it.
    Drill {
        diameter: f64,
        depth: f64,
        angle: f64,
    },
}

impl HoleHead {
    pub fn diameter(&self) -> f64 {
        match self {
            HoleHead::Bore { diameter, .. }
            | HoleHead::Sink { diameter, .. }
            | HoleHead::Drill { diameter, .. } => *diameter,
        }
    }
}

/// The data of a hole.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HoleSpec {
    /// The feature that makes it: `Hole.1`, `Plate\Hole.1` in a product.
    /// Empty: none does, and the size was measured on the drawing.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub feature: String,
    /// The hole itself, the core of a thread; mm.
    pub diameter: f64,
    #[serde(default, skip_serializing_if = "no_tolerance")]
    pub tolerance: StoredTolerance,
    /// How deep; absent: through, or not known.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub depth: Option<f64>,
    /// It goes through the part.
    #[serde(default, skip_serializing_if = "is_false")]
    pub through: bool,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub thread: Option<HoleThread>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub head: Option<HoleHead>,
    /// How many the feature and its copies make.
    pub count: usize,
}

/// A hole of a document a view can show.
#[derive(Clone, Debug, PartialEq)]
pub struct HoleSource {
    pub spec: HoleSpec,
    /// Where each begins, in the document's space, and the unit direction it
    /// goes in.
    pub places: Vec<[DVec3; 2]>,
    /// How far it goes from there, mm.
    pub reach: f64,
}

/// A part of a hole note that can be left out.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum NotePart {
    Count,
    Tolerance,
    /// The depth of the hole, that of the thread.
    Depth,
    /// The hole a thread is cut in, on a line of its own.
    Core,
    /// The wider top, on a line of its own.
    Head,
}

impl NotePart {
    pub const ALL: [NotePart; 5] = [
        NotePart::Count,
        NotePart::Tolerance,
        NotePart::Depth,
        NotePart::Core,
        NotePart::Head,
    ];
}

/// What a hole note writes.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct HoleNoteLook {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<NotePart>,
    /// `THRU` after a hole that goes through.
    #[serde(default, skip_serializing_if = "is_false")]
    pub through: bool,
    /// The line of the head comes first.
    #[serde(default, skip_serializing_if = "is_false")]
    pub head_first: bool,
    /// The class of the thread (`6H`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub class: String,
    /// A line of one's own at the end.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub after: String,
}

impl HoleNoteLook {
    pub fn shows(&self, part: NotePart) -> bool {
        !self.left_out.contains(&part)
    }

    pub fn show(&mut self, part: NotePart, on: bool) {
        self.left_out.retain(|p| *p != part);
        if !on {
            self.left_out.push(part);
        }
    }
}

/// A word or a sign of a note.
#[derive(Clone, Debug, PartialEq)]
enum Bit {
    Word(String),
    Sign(HoleSign),
}

/// The tolerance as a word: `H7`, `±0.1`, `+0.2/0`.
fn tolerance_word(t: &StoredTolerance, words: &Style) -> String {
    let n = |v: f64| {
        let v = v / words.units.length();
        crate::drafting_symbols::tolerance::signed(words, words.precision / 10.0, v)
    };
    match t {
        StoredTolerance::None => String::new(),
        StoredTolerance::Symmetric(v) => format!("±{}", n(v.abs()).trim_start_matches('+')),
        StoredTolerance::Deviations { upper, lower } | StoredTolerance::Limits { upper, lower } => {
            format!("{}/{}", n(*upper), n(*lower))
        }
        StoredTolerance::Class { class, .. } => class.clone(),
    }
}

impl HoleSpec {
    /// The same kind of hole, wherever it is and whatever makes it?
    pub fn like(&self, other: &HoleSpec) -> bool {
        let bare = |s: &HoleSpec| HoleSpec {
            feature: String::new(),
            count: 0,
            ..s.clone()
        };
        bare(self) == bare(other)
    }

    /// The radii of the circles it shows from above.
    pub fn radii(&self) -> Vec<f64> {
        let mut out = vec![self.diameter / 2.0];
        out.extend(self.head.map(|h| h.diameter() / 2.0));
        out
    }

    fn lines(&self, look: &HoleNoteLook, words: &Style) -> Vec<Vec<Bit>> {
        let word = |s: String| Bit::Word(s);
        let size = |d: f64| Bit::Word(format!("Ø{}", words.length(d)));
        let deep = |d: f64| [Bit::Sign(HoleSign::Depth), Bit::Word(words.length(d))];
        let depth_of = |line: &mut Vec<Bit>, d: Option<f64>| {
            if let Some(d) = d.filter(|_| look.shows(NotePart::Depth)) {
                line.extend(deep(d));
            }
        };
        let fit = tolerance_word(&self.tolerance, words);
        let fit = (!fit.is_empty() && look.shows(NotePart::Tolerance)).then_some(fit);
        let mut first = Vec::new();
        if self.count > 1 && look.shows(NotePart::Count) {
            first.push(word(format!("{}x", self.count)));
        }
        let mut core = None;
        match &self.thread {
            Some(t) => {
                first.push(word(t.name.clone()));
                if t.left {
                    first.push(word("LH".into()));
                }
                if !look.class.trim().is_empty() {
                    first.push(word("-".into()));
                    first.push(word(look.class.trim().into()));
                }
                depth_of(&mut first, t.depth);
                if !self.through && look.shows(NotePart::Core) {
                    let mut line = vec![size(self.diameter)];
                    line.extend(fit.map(word));
                    depth_of(&mut line, self.depth);
                    core = Some(line);
                }
            }
            None => {
                first.push(size(self.diameter));
                first.extend(fit.map(word));
                depth_of(&mut first, self.depth);
            }
        }
        if self.through && look.through {
            first.push(word("THRU".into()));
        }
        let head = self.head.filter(|_| look.shows(NotePart::Head));
        let head = head.map(|h| {
            let angle = |a: f64| {
                let a = words.number(a, words.angle_precision);
                Bit::Word(format!("x {a}°"))
            };
            match h {
                HoleHead::Bore { diameter, depth } => {
                    let mut line = vec![Bit::Sign(HoleSign::Bore), size(diameter)];
                    line.extend(deep(depth));
                    line
                }
                HoleHead::Sink { diameter, angle: a } => {
                    vec![Bit::Sign(HoleSign::Sink), size(diameter), angle(a)]
                }
                HoleHead::Drill {
                    diameter,
                    depth,
                    angle: a,
                } => {
                    let mut line = vec![Bit::Sign(HoleSign::Bore), size(diameter)];
                    line.extend(deep(depth));
                    line.push(angle(a));
                    line
                }
            }
        });
        let mut out = vec![first];
        out.extend(core);
        match (head, look.head_first) {
            // The count stays in front of all.
            (Some(mut h), true) => {
                if self.count > 1 && look.shows(NotePart::Count) {
                    h.insert(0, out[0].remove(0));
                }
                out.insert(0, h);
            }
            (h, _) => out.extend(h),
        }
        if !look.after.trim().is_empty() {
            out.push(vec![word(look.after.trim().into())]);
        }
        out
    }

    /// The note as text, one line below the other.
    pub fn note(&self, look: &HoleNoteLook, words: &Style) -> String {
        let bit = |b: &Bit| match b {
            Bit::Word(w) => w.clone(),
            Bit::Sign(s) => s.letter().to_string(),
        };
        let line = |l: &Vec<Bit>| l.iter().map(bit).collect::<Vec<_>>().join(" ");
        let lines: Vec<String> = self.lines(look, words).iter().map(line).collect();
        lines.join("\n")
    }

    /// The note as it is drawn: its signs are lines. `words` writes the
    /// numbers, `h` is the height of the letters where it is drawn.
    pub fn block(&self, look: &HoleNoteLook, words: &Style, h: f64) -> TextBlock {
        let mut out = TextBlock::default();
        for (i, line) in self.lines(look, words).iter().enumerate() {
            let mut row = TextBlock::default();
            for bit in line {
                let next = match bit {
                    Bit::Word(w) => TextBlock::single(w, h),
                    Bit::Sign(s) => s.block(h),
                };
                row.append(next, 0.35 * h);
            }
            let by = DVec2::new(0.0, -1.7 * h * i as f64);
            out.runs
                .extend(row.runs.into_iter().map(|(p, h, s)| (p + by, h, s)));
            let moved = |l: Vec<DVec2>| l.into_iter().map(|p| p + by).collect();
            out.lines.extend(row.lines.into_iter().map(moved));
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    pub(super) fn plain(diameter: f64) -> HoleSpec {
        HoleSpec {
            feature: "Hole.1".into(),
            diameter,
            tolerance: StoredTolerance::None,
            depth: None,
            through: true,
            thread: None,
            head: None,
            count: 1,
        }
    }

    fn says(s: &HoleSpec, look: &HoleNoteLook) -> String {
        s.note(look, &Style::default())
    }

    #[test]
    fn the_words_of_a_note_are_the_data_of_the_hole() {
        let look = HoleNoteLook::default();
        let tapped = |name: &str, core: f64| HoleSpec {
            count: 4,
            through: false,
            depth: Some(20.0),
            thread: Some(HoleThread {
                name: name.into(),
                left: false,
                depth: Some(16.0),
            }),
            ..plain(core)
        };
        assert_eq!(says(&tapped("M8", 6.75), &look), "4x M8 ↧ 16\nØ6.75 ↧ 20");
        assert_eq!(says(&tapped("M10", 8.5), &look), "4x M10 ↧ 16\nØ8.5 ↧ 20");
        let mut fine = tapped("M10x1", 9.0);
        fine.count = 1;
        fine.thread = Some(HoleThread {
            name: "M10x1".into(),
            left: true,
            depth: Some(20.0),
        });
        let mut class = HoleNoteLook {
            class: "6H".into(),
            ..Default::default()
        };
        class.show(NotePart::Core, false);
        assert_eq!(says(&fine, &class), "M10x1 LH - 6H ↧ 20");
        let sunk = HoleSpec {
            count: 6,
            head: Some(HoleHead::Bore {
                diameter: 15.0,
                depth: 8.6,
            }),
            ..plain(9.0)
        };
        assert_eq!(says(&sunk, &look), "6x Ø9\n⌴ Ø15 ↧ 8.6");
        let first = HoleNoteLook {
            head_first: true,
            through: true,
            ..Default::default()
        };
        assert_eq!(says(&sunk, &first), "6x ⌴ Ø15 ↧ 8.6\nØ9 THRU");
        let fit = HoleSpec {
            count: 2,
            tolerance: StoredTolerance::Class {
                class: "H7".into(),
                values: false,
            },
            ..plain(10.0)
        };
        assert_eq!(says(&fit, &look), "2x Ø10 H7");
        let cone = HoleSpec {
            head: Some(HoleHead::Sink {
                diameter: 12.0,
                angle: 90.0,
            }),
            ..plain(6.0)
        };
        assert_eq!(says(&cone, &look), "Ø6\n⌵ Ø12 x 90°");
    }

    #[test]
    fn the_signs_are_drawn_beside_the_words() {
        let sunk = HoleSpec {
            head: Some(HoleHead::Bore {
                diameter: 15.0,
                depth: 8.6,
            }),
            ..plain(9.0)
        };
        let b = sunk.block(&HoleNoteLook::default(), &Style::default(), 3.5);
        let words: Vec<&str> = b.runs.iter().map(|r| r.2.as_str()).collect();
        assert_eq!(words, ["Ø9", "Ø15", "8.6"]);
        assert_eq!(b.lines.len(), 4, "a bore and the three strokes of a depth");
        assert!(b.runs[1].0.y < b.runs[0].0.y);
        assert!(b.runs[1].0.x < b.runs[2].0.x);
    }
}

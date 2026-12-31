// SPDX-License-Identifier: AGPL-3.0-or-later
//! Geometrical tolerances and datum features of a drawing view
//! (docs/design/drafting.md section 10): what they say, what they point at
//! and their strokes.

use super::{nearest, v2, GeomRef};
use crate::drafting_symbols::gdt::{self, Characteristic, ControlFrame, DatumRef};
use crate::drafting_symbols::{self as symbols, Style};
use crate::drawing::{ItemId, View};
use glam::DVec2;
use kangal_kernel::draw2d::{Anchor, Stroke};
use kangal_notes::frame_check::{self, Known, Place, Said, Wrong};
use serde::{Deserialize, Serialize};

/// What a tolerance frame or datum points at.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Attach {
    /// An edge of the view, at the point of it nearest `near`.
    Edge { edge: GeomRef, near: [f64; 2] },
    /// A dimension of the same view (its id).
    Dimension(ItemId),
    /// A note of the part the view shows, which says what it says: only its
    /// place is the drawing's own (docs/design/part-notes.md).
    Part {
        /// The id of the note in the part.
        note: u32,
        /// Where it points, view plane, as the part had it last.
        at: [f64; 2],
    },
}

/// The 14 ISO 1101 characteristics, by their stored names.
pub const CHARACTERISTICS: [(&str, Characteristic); 14] = [
    ("Straightness", Characteristic::Straightness),
    ("Flatness", Characteristic::Flatness),
    ("Roundness", Characteristic::Roundness),
    ("Cylindricity", Characteristic::Cylindricity),
    ("LineProfile", Characteristic::LineProfile),
    ("SurfaceProfile", Characteristic::SurfaceProfile),
    ("Parallelism", Characteristic::Parallelism),
    ("Perpendicularity", Characteristic::Perpendicularity),
    ("Angularity", Characteristic::Angularity),
    ("Position", Characteristic::Position),
    ("Concentricity", Characteristic::Concentricity),
    ("Symmetry", Characteristic::Symmetry),
    ("CircularRunout", Characteristic::CircularRunout),
    ("TotalRunout", Characteristic::TotalRunout),
];

/// The choice keys of the characteristics, in [`CHARACTERISTICS`] order.
pub const CHARACTERISTIC_KEYS: &[&str] = &[
    "drw_gdt_straightness",
    "drw_gdt_flatness",
    "drw_gdt_roundness",
    "drw_gdt_cylindricity",
    "drw_gdt_line_profile",
    "drw_gdt_surface_profile",
    "drw_gdt_parallelism",
    "drw_gdt_perpendicularity",
    "drw_gdt_angularity",
    "drw_gdt_position",
    "drw_gdt_concentricity",
    "drw_gdt_symmetry",
    "drw_gdt_circular_runout",
    "drw_gdt_total_runout",
];

/// The index in [`CHARACTERISTICS`] of a stored name.
pub fn characteristic_index(name: &str) -> Option<usize> {
    CHARACTERISTICS.iter().position(|(n, _)| *n == name)
}

/// The material modifier a stored letter stands for.
pub fn material(letter: &str) -> Option<gdt::Material> {
    gdt::Material::of_letter(letter)
}

/// The second line of a feature control frame: a tolerance of its own on the
/// same feature.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct FrameLine {
    /// A name of [`CHARACTERISTICS`].
    pub characteristic: String,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub diameter_zone: bool,
    pub value: String,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub datums: Vec<String>,
    /// As [`NoteKind::Frame`]'s.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<String>,
}

/// The letters a tolerance can be marked with, in the order they are written:
/// a projected zone with its length, the free state, the tangent plane, a zone
/// that lies unevenly with its offset, a common zone.
const MARKS: [&str; 5] = ["P", "F", "T", "U", "CZ"];

/// The mark `text` (`P10`) says: its letters and its value.
fn mark(text: &str) -> Option<gdt::Mark> {
    let end = text.find(|c: char| !c.is_ascii_alphabetic());
    let (letters, value) = text.split_at(end.unwrap_or(text.len()));
    let wrong =
        !value.is_empty() && (matches!(letters, "F" | "T" | "CZ") || value.parse::<f64>().is_err());
    (MARKS.contains(&letters) && !wrong).then(|| gdt::Mark {
        letters: letters.to_owned(),
        value: value.to_owned(),
        circled: letters != "CZ",
    })
}

/// The marks typed as `text` (`P10 F CZ`), in the order they are written;
/// `None`: one of them is not known.
pub fn parse_marks(text: &str) -> Option<Vec<String>> {
    let all = text.split([' ', ',']).map(|s| s.trim().to_uppercase());
    let mut out: Vec<String> = all.filter(|s| !s.is_empty()).collect();
    let place = |s: &str| {
        let m = mark(s)?;
        MARKS.iter().position(|l| *l == m.letters)
    };
    if out.iter().any(|s| place(s).is_none()) {
        return None;
    }
    out.sort_by_key(|s| place(s));
    out.dedup_by_key(|s| place(s));
    Some(out)
}

/// The datums typed as `text` ("A B(M), C"), three at most.
pub fn parse_datums(text: &str) -> Vec<String> {
    text.split([' ', ','])
        .map(|s| s.trim().to_uppercase())
        .filter(|s| !s.is_empty())
        .take(3)
        .collect()
}

/// What a note says.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum NoteKind {
    /// A feature control frame (ISO 1101).
    Frame {
        /// A name of [`CHARACTERISTICS`].
        characteristic: String,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        diameter_zone: bool,
        /// The tolerance value as written ("0.05").
        value: String,
        /// Primary, secondary, tertiary datums ("A", "A-B"); a datum may
        /// end in its material modifier ("A(M)").
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        datums: Vec<String>,
        /// The material condition of the tolerance value: "M" (maximum, Ⓜ) or
        /// "L" (least, Ⓛ).
        #[serde(default, skip_serializing_if = "Option::is_none")]
        modifier: Option<String>,
        /// It holds all around the outline shown: a circle on the leader's
        /// knee.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        all_around: bool,
        /// A second line under the first.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        second: Option<FrameLine>,
        /// What follows the value: `P10` (projected, with its length), `F`
        /// (free state), `T` (tangent plane), `U0.1` (uneven, with its
        /// offset), `CZ` (common zone).
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        marks: Vec<String>,
        /// The zone is a ball: SØ before the value.
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        ball_zone: bool,
        /// A text over the frame (`4x`).
        #[serde(default, skip_serializing_if = "String::is_empty")]
        above: String,
        /// A text under it.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        below: String,
    },
    /// A datum feature indicator with its letter.
    Datum { letter: String },
    /// A size, a surface texture or a text of the part, as written there; a
    /// line break starts a new line.
    Said { text: String },
}

/// A geometrical tolerance or datum feature of a view.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct GdtNote {
    pub id: ItemId,
    pub kind: NoteKind,
    pub attach: Attach,
    /// Where the frame is (its lower left corner; a datum's square: its
    /// centre), view plane.
    pub at: [f64; 2],
    /// What it is attached to was not found when the view was last
    /// projected.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lost: bool,
}

impl GdtNote {
    pub fn at(&self) -> DVec2 {
        v2(self.at)
    }

    /// The point it points at, on the paper of its view; `None` when its
    /// dimension is gone.
    pub fn target(&self, v: &View) -> Option<DVec2> {
        match &self.attach {
            Attach::Edge { edge, near } => {
                Some(v.fold().to_paper(nearest(&edge.last, v2(*near)).1))
            }
            Attach::Dimension(id) => v
                .dimensions
                .iter()
                .find(|d| d.id == *id)
                .map(|d| d.anchor(&v.fold())),
            Attach::Part { at, .. } => Some(v.fold().to_paper(v2(*at))),
        }
    }

    /// Its name: "Position 0.05 A", "Datum A".
    pub fn label(&self) -> String {
        match &self.kind {
            NoteKind::Frame {
                characteristic,
                value,
                datums,
                ..
            } => {
                let mut s = format!("{characteristic} {value}");
                for d in datums {
                    s.push(' ');
                    s.push_str(d);
                }
                s
            }
            NoteKind::Datum { letter } => format!("Datum {letter}"),
            NoteKind::Said { text } => text.replace('\n', " / "),
        }
    }

    /// Its strokes in the view plane.
    pub fn plane_strokes(&self, v: &View, style: &Style) -> Vec<Stroke> {
        let Some(target) = self.target(v) else {
            return Vec::new();
        };
        let at = v.fold().to_paper(self.at());
        match &self.kind {
            NoteKind::Frame {
                characteristic,
                diameter_zone,
                value,
                datums,
                modifier,
                all_around,
                second,
                marks,
                ball_zone,
                above,
                below,
            } => {
                let frame =
                    |c: &str, zone, value: &String, modifier, datums: &[String]| ControlFrame {
                        characteristic: characteristic_index(c)
                            .map_or(Characteristic::Position, |i| CHARACTERISTICS[i].1),
                        diameter_zone: zone,
                        ball_zone: false,
                        value: value.clone(),
                        modifier,
                        marks: Vec::new(),
                        datums: datums.iter().map(|d| DatumRef::read(d)).collect(),
                    };
                let m = modifier.as_deref().and_then(material);
                let marked = |all: &[String]| all.iter().filter_map(|m| mark(m)).collect();
                let mut first = frame(characteristic, *diameter_zone, value, m, datums);
                first.ball_zone = *ball_zone;
                first.marks = marked(marks);
                let mut out = gdt::control_frame_with_leader(&first, at, target, style);
                if *all_around {
                    let knee = gdt::leader_knee(at, target, style);
                    out.push(crate::drafting_symbols::circle(
                        knee,
                        0.5 * style.text_height,
                        style.thin,
                    ));
                }
                if let Some(l) = second {
                    let lower = at - DVec2::Y * gdt::frame_height(style);
                    let mut line = frame(
                        &l.characteristic,
                        l.diameter_zone,
                        &l.value,
                        None,
                        &l.datums,
                    );
                    line.marks = marked(&l.marks);
                    out.extend(gdt::control_frame(&line, lower, style));
                }
                // The texts over and under it begin where it does.
                let high = gdt::frame_height(style);
                let lines = if second.is_some() { 1.0 } else { 0.0 };
                let over = at + DVec2::Y * (high + style.text_offset);
                let under = at - DVec2::Y * (lines * high + style.text_offset);
                let texts = [
                    (over, Anchor::BottomLeft, above),
                    (under, Anchor::TopLeft, below),
                ];
                for (p, anchor, said) in texts {
                    if !said.is_empty() {
                        let h = style.text_height;
                        out.push(symbols::text(p, h, 0.0, anchor, said, style.thin));
                    }
                }
                out
            }
            NoteKind::Datum { letter } => gdt::datum_feature(target, at, letter, true, style),
            NoteKind::Said { text } => said(text, at, target, style),
        }
    }
}

/// The lines of `text` over the shoulder of a leader from `target`.
fn said(text: &str, at: DVec2, target: DVec2, style: &Style) -> Vec<Stroke> {
    let h = style.text_height;
    let lines: Vec<&str> = text.lines().collect();
    let width = |l: &&str| kangal_exchange::export::sheet2d::text_width(l, h);
    let wide = lines.iter().map(width).fold(0.0, f64::max);
    let end = at + DVec2::X * (wide + 2.0 * style.text_gap);
    // The leader comes from the side the target is on.
    let shoulder = match target.x > at.x + wide / 2.0 {
        true => [target, end, at],
        false => [target, at, end],
    };
    let kind = crate::drafting_symbols::arrow::ArrowKind::Filled;
    let mut out = symbols::annotation::leader(&shoulder, kind, style);
    for (i, line) in lines.iter().rev().enumerate() {
        let up = style.text_offset + i as f64 * style.line_spacing * h;
        let foot = at + DVec2::new(style.text_gap, up);
        out.push(symbols::text(
            foot,
            h,
            0.0,
            Anchor::BottomLeft,
            line,
            style.thin,
        ));
    }
    out
}

/// How many features `text` over a frame counts: 4 of `4x` and `4 x`.
fn count_in(text: &str) -> Option<usize> {
    let digits = text.trim().split(|c: char| !c.is_ascii_digit()).next()?;
    let rest = text.trim()[digits.len()..].trim_start();
    rest.starts_with(['x', 'X', '\u{d7}'])
        .then(|| digits.parse().ok())?
}

/// What is wrong with a frame of a drawing (its second line too), the worst
/// first. `letters`: the datums there are, with the part's; `size`: what it
/// points at has a size.
pub fn frame_faults(kind: &NoteKind, letters: &[Known], size: Option<bool>) -> Vec<Wrong> {
    let NoteKind::Frame {
        characteristic,
        diameter_zone,
        value,
        datums,
        modifier,
        second,
        marks,
        ball_zone,
        above,
        ..
    } = kind
    else {
        return Vec::new();
    };
    // Several features in one zone are a pattern of their own.
    let several = marks.iter().any(|m| m == "CZ");
    let place = Place {
        known: Some(letters),
        count: match several {
            true => None,
            false => Some(count_in(above).unwrap_or(1)),
        },
        size,
        ..Place::default()
    };
    let check = |name: &str, round_zone, value: &str, modifier, datums: &[String]| {
        let datums: Vec<DatumRef> = datums.iter().map(|d| DatumRef::read(d)).collect();
        let said = Said {
            characteristic: Characteristic::of_name(name).unwrap_or(Characteristic::Position),
            round_zone,
            value,
            modifier,
            datums: &datums,
        };
        frame_check::check(&said, &place)
    };
    let m = modifier.as_deref().and_then(material);
    let mut out = check(
        characteristic,
        *diameter_zone || *ball_zone,
        value,
        m,
        datums,
    );
    if let Some(l) = second {
        out.extend(check(
            &l.characteristic,
            l.diameter_zone,
            &l.value,
            None,
            &l.datums,
        ));
    }
    out.sort();
    out.dedup();
    out
}

/// The datums `views` have, by their letters.
pub fn datum_letters<'a>(views: impl Iterator<Item = &'a View>) -> Vec<Known> {
    let of = |n: &GdtNote| match &n.kind {
        NoteKind::Datum { letter } => Some(Known {
            letter: letter.clone(),
            ..Known::default()
        }),
        _ => None,
    };
    views.flat_map(|v| v.gdt.iter().filter_map(of)).collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_frame_without_datums_stands_for_a_pattern() {
        let frame = |above: &str, datums: &[&str]| NoteKind::Frame {
            characteristic: "Position".into(),
            diameter_zone: true,
            value: "0.1".into(),
            datums: datums.iter().map(|d| d.to_string()).collect(),
            modifier: None,
            all_around: false,
            second: None,
            marks: Vec::new(),
            ball_zone: false,
            above: above.into(),
            below: String::new(),
        };
        let a = [Known {
            letter: "A".into(),
            ..Known::default()
        }];
        let wrong = |kind: &NoteKind| frame_faults(kind, &a, None);
        assert_eq!(wrong(&frame("4x", &[])), []);
        assert_eq!(wrong(&frame("4 x M6", &[])), []);
        assert_eq!(wrong(&frame("", &[])), [Wrong::OneNeedsDatum]);
        assert_eq!(wrong(&frame("", &["A"])), []);
        let b = Wrong::UnknownLetter("B".into());
        assert_eq!(wrong(&frame("", &["A", "B"])), [b]);
    }

    #[test]
    fn marks_are_written_in_their_order_whatever_was_typed() {
        let said = parse_marks("cz, f p10").unwrap();
        assert_eq!(said, ["P10", "F", "CZ"]);
        assert_eq!(parse_marks("U-0.1").unwrap(), ["U-0.1"]);
        assert_eq!(parse_marks("").unwrap(), Vec::<String>::new());
        for wrong in ["Q", "F3", "Pten", "10"] {
            assert_eq!(parse_marks(wrong), None, "{wrong}");
        }
    }
}

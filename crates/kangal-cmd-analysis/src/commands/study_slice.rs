// SPDX-License-Identifier: AGPL-3.0-or-later
//! The slice a study is computed on, as rows of its dialog and as lines of the
//! report (docs/design/slices.md, "In the window"): what it stands for, and
//! its plane or axis, typed or taken from a face or an edge.

use super::thrown_axis::line_of;
use crate::analysis::{Slice, SliceWay, StudyKind};
use crate::build::Shape;
use crate::command::{Cx, Field, FieldValue, Pick, SelItem};
use crate::i18n::{tr, Lang};
use crate::naming::SubRef;
use crate::units::{NumberFormat, Quantity};
use glam::DVec3;
use kangal_kernel::surface::Surface;

const WAY: &str = "f_ana_slice";
const ON: &str = "f_ana_slice_on";
const TOWARD: [&str; 3] = ["f_ana_slice_x", "f_ana_slice_y", "f_ana_slice_z"];
const POINT: [&str; 3] = ["f_ana_slice_px", "f_ana_slice_py", "f_ana_slice_pz"];
const OFF: &str = "f_ana_slice_off";
const DEPTH: &str = "f_ana_slice_depth";
/// First the whole bodies, then the ways in the order of [`SliceWay::ALL`].
const WAYS: &[&str] = &[
    "ana_slice_whole",
    "ana_slice_stress",
    "ana_slice_strain",
    "ana_slice_ends",
    "ana_slice_round",
];
/// Smaller parts of a direction are rounding.
const TINY: f64 = 1e-12;

/// The rows of the slice and what was clicked for it.
#[derive(Default)]
pub(super) struct Slices {
    pub on: Option<Slice>,
    clicked: Option<Pick>,
}

/// The direction across a flat face, or the axis of what is round.
fn taken(solid: &Shape, sub: SubRef) -> Option<(DVec3, DVec3)> {
    if let SubRef::Face(f) = sub {
        let face = solid.solid.faces.get(f)?;
        if let Surface::Plane(p) = &face.surface {
            return Some((p.origin, p.normal()));
        }
    }
    line_of(solid, sub)
}

/// Can a slice of this `way` be laid by `sub`? A flat face has no
/// axis; the axis of a round face or an edge serves both.
fn fits(way: SliceWay, solid: &Shape, sub: SubRef) -> bool {
    let is_flat = matches!(sub, SubRef::Face(f)
        if solid.solid.faces.get(f).is_some_and(|f| matches!(f.surface, Surface::Plane(_))));
    !(way.is_round() && is_flat)
}

fn way_of(slice: Option<Slice>) -> usize {
    let own = slice.and_then(|s| SliceWay::ALL.iter().position(|w| *w == s.way));
    own.map_or(0, |i| i + 1)
}

impl Slices {
    pub(super) fn of(on: Option<Slice>) -> Slices {
        Slices { on, clicked: None }
    }

    /// Is the next click in the view for its box?
    pub(super) fn takes_clicks(&self) -> bool {
        self.on.is_some()
    }

    pub(super) fn push_rows(&self, kind: StudyKind, out: &mut Vec<Field>) {
        if !kind.takes_slices() {
            return;
        }
        let mut push = |key, value| out.push(Field { key, value });
        push(
            WAY,
            FieldValue::Choice {
                options: WAYS,
                selected: way_of(self.on),
            },
        );
        let Some(s) = self.on else { return };
        push(
            ON,
            FieldValue::Slot {
                filled: self.clicked,
                active: true,
            },
        );
        for (key, v) in TOWARD.into_iter().zip(s.toward) {
            push(key, FieldValue::Number(v));
        }
        if s.way.is_round() {
            for (key, v) in POINT.into_iter().zip(s.point) {
                push(key, FieldValue::Length(v));
            }
            return;
        }
        push(OFF, FieldValue::Length(s.off_middle));
        if s.way.has_depth() {
            push(DEPTH, FieldValue::Length(s.depth.unwrap_or(0.0)));
        }
    }

    /// Row `key` changed. Is it one of these?
    pub(super) fn set(&mut self, key: &str, value: &FieldValue) -> bool {
        if let (WAY, FieldValue::Choice { selected, .. }) = (key, value) {
            let way = selected.checked_sub(1).and_then(|i| SliceWay::ALL.get(i));
            self.on = way.map(|way| Slice {
                way: *way,
                ..self.on.unwrap_or(Slice::usual(*way))
            });
            if self.on.is_none() {
                self.clicked = None;
            }
            return true;
        }
        let Some(s) = &mut self.on else { return false };
        match (key, value) {
            (ON, FieldValue::Slot { filled: None, .. }) => self.clicked = None,
            (ON, _) => {}
            (OFF, FieldValue::Length(v)) => s.off_middle = *v,
            (DEPTH, FieldValue::Length(v)) => s.depth = (*v > 0.0).then_some(*v),
            (key, FieldValue::Number(v)) => {
                let Some(i) = TOWARD.iter().position(|k| *k == key) else {
                    return false;
                };
                s.toward[i] = *v;
                self.clicked = None;
            }
            (key, FieldValue::Length(v)) => {
                let Some(i) = POINT.iter().position(|k| *k == key) else {
                    return false;
                };
                s.point[i] = *v;
                self.clicked = None;
            }
            _ => return false,
        }
        true
    }

    /// `item` was clicked in the view.
    pub(super) fn pick(&mut self, cx: &Cx, item: &SelItem) {
        let (SelItem::Sub { feature, name }, Some(s)) = (item, &mut self.on) else {
            return;
        };
        let mut solids = cx.analysis.source.iter().flat_map(|s| s.solids());
        let found = solids.find_map(|solid| {
            let sub = solid.resolve(name).ok()?;
            let line = taken(solid, sub).filter(|_| fits(s.way, solid, sub))?;
            Some((sub, line))
        });
        let Some((sub, (point, along))) = found else {
            return;
        };
        let clean = |v: f64| if v.abs() < TINY { 0.0 } else { v };
        s.toward = along.to_array().map(clean);
        if s.way.is_round() {
            s.point = point.to_array().map(clean);
        }
        self.clicked = Some(Pick::Sub(*feature, sub));
    }

    /// Why it cannot be computed as it is said.
    pub(super) fn lacks(&self) -> Option<&'static str> {
        let none = |s: Slice| s.toward.iter().all(|v| v.abs() < TINY);
        self.on.is_some_and(none).then_some("err_ana_slice_toward")
    }
}

/// What the number of row `key` measures; the others are lengths or numbers.
pub(super) fn quantity_of(key: &str) -> Option<Quantity> {
    TOWARD.contains(&key).then_some(Quantity::Real)
}

/// The lines of the report: text keys and values.
pub(crate) fn lines(slice: &Slice, lang: Lang, f: &NumberFormat) -> Vec<(&'static str, String)> {
    let toward = slice.toward.map(|v| f.result_number(Quantity::Real, v));
    let point = slice.point.map(|v| f.result(Quantity::Length, v));
    let mut out = vec![
        (WAY, tr(lang, WAYS[way_of(Some(*slice))]).to_owned()),
        ("ana_rep_slice_toward", toward.join(", ")),
    ];
    if slice.way.is_round() {
        out.push(("ana_rep_slice_point", point.join(", ")));
    } else if slice.off_middle != 0.0 {
        out.push((OFF, f.result(Quantity::Length, slice.off_middle)));
    }
    if let Some(depth) = slice.depth.filter(|_| slice.way.has_depth()) {
        out.push((DEPTH, f.result(Quantity::Length, depth)));
    }
    out
}

/// `(key, English, Turkish)`; English only for now.
pub(crate) const TEXT: &[(&str, &str, &str)] = &[
    (WAY, "Bodies taken as", ""),
    ("ana_slice_whole", "Whole bodies", ""),
    ("ana_slice_stress", "Slice of a thin plate", ""),
    ("ana_slice_strain", "Slice of a long body, ends held", ""),
    ("ana_slice_ends", "Slice of a long body, ends free", ""),
    ("ana_slice_round", "Slice of a round body", ""),
    (ON, "Across a face, or along an edge or axis", ""),
    ("f_ana_slice_x", "Direction, X", ""),
    ("f_ana_slice_y", "Direction, Y", ""),
    ("f_ana_slice_z", "Direction, Z", ""),
    ("f_ana_slice_px", "Point of the axis, X", ""),
    ("f_ana_slice_py", "Point of the axis, Y", ""),
    ("f_ana_slice_pz", "Point of the axis, Z", ""),
    (OFF, "Off the middle of the bodies", ""),
    (DEPTH, "Length the loads are for (0: as drawn)", ""),
    ("ana_rep_slice_toward", "Direction of the slice", ""),
    ("ana_rep_slice_point", "Point of its axis", ""),
    (
        "err_ana_slice_toward",
        "The slice has no direction: click a face or an edge, or type one",
        "",
    ),
    (
        "err_ana_slice_input",
        "Results of a slice go only to a study on the same slice with the same mesh, and only temperatures",
        "",
    ),
];

#[cfg(test)]
mod tests {
    use super::*;

    fn chosen(selected: usize) -> FieldValue {
        FieldValue::Choice {
            options: WAYS,
            selected,
        }
    }

    #[test]
    fn the_rows_follow_what_the_slice_stands_for() {
        let mut own = Slices::default();
        let keys = |s: &Slices| {
            let mut out = Vec::new();
            s.push_rows(StudyKind::Static, &mut out);
            out.into_iter().map(|f| f.key).collect::<Vec<_>>()
        };
        assert_eq!(keys(&own), [WAY]);
        assert!(own.set(WAY, &chosen(2)));
        assert!(keys(&own).contains(&DEPTH) && !keys(&own).contains(&POINT[0]));
        assert!(own.set(DEPTH, &FieldValue::Length(25.0)));
        assert_eq!(own.on.unwrap().depth, Some(25.0));
        assert!(own.set(WAY, &chosen(4)));
        assert_eq!(own.on.unwrap().way, SliceWay::Round);
        assert!(keys(&own).contains(&POINT[0]) && !keys(&own).contains(&OFF));
        for key in TOWARD {
            own.set(key, &FieldValue::Number(0.0));
        }
        assert_eq!(own.lacks(), Some("err_ana_slice_toward"));
        assert!(own.set(WAY, &chosen(0)));
        assert_eq!((own.on, own.lacks()), (None, None));
        let mut none = Vec::new();
        own.push_rows(StudyKind::Combined, &mut none);
        assert!(none.is_empty());
    }
}

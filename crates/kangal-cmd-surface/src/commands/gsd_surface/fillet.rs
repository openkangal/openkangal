// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Fillet Definition dialog's boxes and rows
//! (docs/design/fillet-options.md §11).

use super::form::{choice, one, place, row, toggle, toggle_one, BoxDef, Form, Want};
use crate::command::{Field, FieldValue};
use crate::doc::{FeatureKind, FilletSection, Reference, Variation};
use crate::surface_fillet::{FilletSupport, GsdFillet, RoundSize};

const FIRST: &str = "f_sfillet_first";
const SECOND: &str = "f_sfillet_second";
const MIDDLE: &str = "f_sfillet_middle";
const HOLD: &str = "f_sfillet_hold";
const STOPS: &str = "f_sfillet_stops";
/// Most stops of a round.
const MOST: usize = 2;

/// What gives the size, in the order of [`RoundSize::ALL`].
const SIZES: &[&str] = &[
    "opt_sfillet_radius",
    "opt_sfillet_two_radii",
    "opt_sfillet_width",
    "opt_sfillet_hold",
];
const VARIATIONS: &[&str] = &["opt_sfillet_soft", "opt_sfillet_even"];
/// Which surfaces are trimmed: both, the first, the second, none.
const TRIMS: &[&str] = &[
    "opt_sfillet_trim_both",
    "opt_sfillet_trim_first",
    "opt_sfillet_trim_second",
    "opt_sfillet_trim_none",
];
const ENDS: &[&str] = &["opt_sfillet_short", "opt_sfillet_long"];

/// The list of sections, in the order of [`FilletSection::ALL`].
const SECTIONS: &[&str] = &[
    "opt_sfillet_circular",
    "opt_sfillet_conic",
    "opt_sfillet_curvature",
];

#[derive(Clone, Debug, Default)]
pub(super) struct FilletForm {
    pub data: GsdFillet,
}

impl FilletForm {
    fn side(&mut self, second: bool) -> &mut FilletSupport {
        if second {
            &mut self.data.second
        } else {
            &mut self.data.first
        }
    }

    /// A third surface gives the size and the ends.
    fn three(&self) -> bool {
        self.data.middle.is_some()
    }

    fn trim_row(&self) -> Field {
        let selected = match self.data.trims() {
            [true, true] => 0,
            [true, false] => 1,
            [false, true] => 2,
            [false, false] => 3,
        };
        choice("f_sfillet_trim", TRIMS, selected)
    }
}

impl Form for FilletForm {
    fn boxes(&self) -> Vec<BoxDef> {
        let mut boxes = vec![(FIRST, false), (SECOND, false), (MIDDLE, false)];
        if !self.three() {
            if self.data.size == RoundSize::HoldCurve {
                boxes.push((HOLD, true));
            }
            boxes.push((STOPS, true));
        }
        boxes
    }

    fn want(&self, key: &str) -> Want {
        match key {
            HOLD => Want::SkinEdge,
            STOPS => Want::Limit,
            _ => Want::Surface,
        }
    }

    fn optional(&self, key: &str) -> bool {
        matches!(key, MIDDLE | STOPS)
    }

    fn prompt(&self, key: &str) -> &'static str {
        match key {
            FIRST => "prompt_sfillet_first",
            SECOND => "prompt_sfillet_second",
            MIDDLE => "prompt_sfillet_middle",
            HOLD => "prompt_sfillet_hold",
            _ => "prompt_sfillet_stops",
        }
    }

    fn holds(&self, key: &str) -> Vec<Reference> {
        match key {
            FIRST => one(&self.data.first.surface),
            SECOND => one(&self.data.second.surface),
            MIDDLE => (self.data.middle.iter())
                .flat_map(|m| one(&m.surface))
                .collect(),
            HOLD => self.data.hold.clone(),
            STOPS => self.data.stops.clone(),
            _ => Vec::new(),
        }
    }

    fn clear(&mut self, key: &str) {
        match key {
            MIDDLE => self.data.middle = None,
            HOLD => self.data.hold.clear(),
            STOPS => self.data.stops.clear(),
            _ => self.side(key == SECOND).surface = None,
        }
    }

    fn refuses(&self, key: &str, r: &Reference) -> Option<&'static str> {
        let x = &self.data;
        let full = key == STOPS && x.stops.len() >= MOST && !x.stops.contains(r);
        let face = matches!(r, Reference::Sub(crate::naming::SubName::Face(_)));
        match key {
            HOLD if face => Some("err_gsd_box_skin_edge"),
            _ => full.then_some("err_sfillet_stops"),
        }
    }

    fn put(&mut self, key: &str, r: Reference) {
        let x = &mut self.data;
        match key {
            MIDDLE => {
                let same = x
                    .middle
                    .as_ref()
                    .is_some_and(|m| m.surface.as_ref() == Some(&r));
                x.middle = (!same).then(|| FilletSupport {
                    surface: Some(r),
                    reversed: x.middle.as_ref().is_some_and(|m| m.reversed),
                });
            }
            HOLD => toggle(&mut x.hold, r),
            STOPS => toggle(&mut x.stops, r),
            _ => toggle_one(&mut self.side(key == SECOND).surface, r),
        }
    }

    fn rows(&self) -> Vec<Field> {
        let x = &self.data;
        let mut rows = vec![
            row("f_sfillet_flip1", FieldValue::Bool(x.first.reversed)),
            row("f_sfillet_flip2", FieldValue::Bool(x.second.reversed)),
        ];
        if let Some(middle) = &x.middle {
            rows.push(row("f_sfillet_flip3", FieldValue::Bool(middle.reversed)));
            rows.push(self.trim_row());
            return rows;
        }
        rows.push(choice(
            "f_sfillet_size",
            SIZES,
            place(&RoundSize::ALL, &x.size),
        ));
        match x.size {
            RoundSize::Radius => rows.push(row("f_sfillet_radius", FieldValue::Length(x.radius))),
            RoundSize::TwoRadii => {
                rows.push(row("f_sfillet_radius", FieldValue::Length(x.radius)));
                rows.push(row(
                    "f_sfillet_end_radius",
                    FieldValue::Length(x.end_radius),
                ));
                let even = usize::from(!x.variation.is_cubic());
                rows.push(choice("f_sfillet_variation", VARIATIONS, even));
            }
            RoundSize::Width => rows.push(row("f_sfillet_width", FieldValue::Length(x.width))),
            RoundSize::HoldCurve => {}
        }
        rows.push(choice(
            "f_sfillet_section",
            SECTIONS,
            place(&FilletSection::ALL, &x.section),
        ));
        match x.section {
            FilletSection::Circular => {}
            FilletSection::Conic => rows.push(row("f_sfillet_conic", FieldValue::Number(x.conic))),
            FilletSection::Curvature => {
                rows.push(row("f_sfillet_tension", FieldValue::Number(x.tension)));
            }
        }
        rows.push(choice("f_sfillet_ends", ENDS, usize::from(x.long)));
        if x.stops.len() == 1 {
            rows.push(row("f_sfillet_other_part", FieldValue::Bool(x.other_part)));
        }
        rows.push(self.trim_row());
        rows
    }

    fn set(&mut self, key: &str, value: FieldValue) -> bool {
        let x = &mut self.data;
        match (key, value) {
            ("f_sfillet_flip1", FieldValue::Bool(b)) => x.first.reversed = b,
            ("f_sfillet_flip2", FieldValue::Bool(b)) => x.second.reversed = b,
            ("f_sfillet_flip3", FieldValue::Bool(b)) => {
                if let Some(m) = &mut x.middle {
                    m.reversed = b;
                }
            }
            ("f_sfillet_size", FieldValue::Choice { selected, .. }) => {
                if let Some(s) = RoundSize::ALL.get(selected) {
                    x.size = *s;
                }
            }
            ("f_sfillet_radius", FieldValue::Length(r)) => x.radius = r,
            ("f_sfillet_end_radius", FieldValue::Length(r)) => x.end_radius = r,
            ("f_sfillet_width", FieldValue::Length(w)) => x.width = w,
            ("f_sfillet_variation", FieldValue::Choice { selected, .. }) => {
                x.variation = if selected == 0 {
                    Variation::Cubic
                } else {
                    Variation::Linear
                };
            }
            ("f_sfillet_ends", FieldValue::Choice { selected, .. }) => x.long = selected == 1,
            ("f_sfillet_other_part", FieldValue::Bool(b)) => x.other_part = b,
            ("f_sfillet_section", FieldValue::Choice { selected, .. }) => {
                if let Some(s) = FilletSection::ALL.get(selected) {
                    x.section = *s;
                }
            }
            ("f_sfillet_conic", FieldValue::Number(v)) => x.conic = v,
            ("f_sfillet_tension", FieldValue::Number(v)) => x.tension = v,
            ("f_sfillet_trim", FieldValue::Choice { selected, .. }) => {
                x.untrimmed = selected == 3;
                x.whole_first = selected == 2;
                x.whole_second = selected == 1;
            }
            _ => {}
        }
        false
    }

    fn data(&self) -> FeatureKind {
        FeatureKind::SurfaceFillet(self.data.clone())
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of Bodies that say where the material of a body points
//! (docs/design/directions.md, "Axes of a body"): along the axes of the
//! document or of an axis system, or round a line, with an angle. They are
//! shown only for a material whose values differ by direction.

use super::piece_rims::main_axis;
use crate::analysis::{Grain, GrainFrom};
use crate::analysis_source::Source;
use crate::analysis_symbols::{axis_of, weighted_middle};
use crate::build::Shape;
use crate::command::{Field, FieldValue};
use crate::i18n::{tr, Lang};
use glam::DVec3;

pub(super) const FROM: &str = "f_ana_grain_from";
const FIRST: &str = "f_ana_grain_first";
const ANGLE: &str = "f_ana_grain_angle";
pub(super) const LINE: &str = "f_ana_grain_line";
const THROUGH: [&str; 3] = ["f_ana_grain_x", "f_ana_grain_y", "f_ana_grain_z"];
const ALONG: [&str; 3] = [
    "f_ana_grain_along_x",
    "f_ana_grain_along_y",
    "f_ana_grain_along_z",
];
const AXES: &[&str] = &["ana_toward_x", "ana_toward_y", "ana_toward_z"];
const ROUND: &[&str] = &["ana_grain_outwards", "ana_grain_round", "ana_grain_along"];
/// The rows of the list before the axis systems.
const FIXED: [&str; 3] = ["ana_grain_none", "ana_grain_document", "ana_grain_line"];

type Line = (DVec3, DVec3);

/// What the document offers to count the axes from.
#[derive(Default)]
pub(super) struct Offered {
    systems: Vec<(String, [[f64; 3]; 3])>,
    lines: Vec<(String, Line)>,
    fixed: Vec<String>,
    typed: String,
}

/// The line most of the round faces of `solid` lie about.
fn round_line(solid: &Shape) -> Option<Line> {
    let area = |f| weighted_middle(solid, &[f]).1;
    main_axis(solid.solid.faces.len(), |f| axis_of(solid, f), area)
}

fn clean(v: DVec3) -> [f64; 3] {
    v.to_array().map(|x| if x.abs() < 1e-12 { 0.0 } else { x })
}

impl Offered {
    /// `solid` is the body whose rows are shown.
    pub(super) fn of(source: Option<&Source>, solid: Option<&Shape>, lang: Lang) -> Offered {
        let mut out = Offered {
            fixed: FIXED.iter().map(|k| tr(lang, k).to_owned()).collect(),
            typed: tr(lang, "ana_thrown_typed").to_owned(),
            ..Offered::default()
        };
        let own = solid.and_then(round_line);
        out.lines
            .extend(own.map(|l| (tr(lang, "ana_grain_own_line").to_owned(), l)));
        if let Some(of) = source.map(|s| &s.reference) {
            for s in &of.systems {
                out.systems.push((s.name.clone(), s.axes.map(clean)));
                for (key, axis) in AXES.iter().zip(s.axes) {
                    let name = format!("{}, {}", s.name, tr(lang, key));
                    out.lines.push((name, (s.origin, axis)));
                }
            }
            let lines = of.lines.iter();
            out.lines
                .extend(lines.map(|l| (l.name.clone(), (l.point, l.along))));
        }
        out
    }

    fn chosen(&self, grain: Option<Grain>) -> usize {
        match grain.map(|g| g.from) {
            None => 0,
            Some(GrainFrom::Part) => 1,
            Some(GrainFrom::Round { .. }) => 2,
            Some(GrainFrom::System(axes)) => {
                let at = self.systems.iter().position(|s| s.1 == axes);
                at.map_or(FIXED.len() + self.systems.len(), |i| FIXED.len() + i)
            }
        }
    }

    pub(super) fn push_rows(&self, grain: Option<Grain>, out: &mut Vec<Field>) {
        let mut push = |key, value| out.push(Field { key, value });
        let list = |rows, selected| FieldValue::List {
            rows,
            selected: Some(selected),
        };
        push(FROM, list(self.names(grain).len(), self.chosen(grain)));
        let Some(own) = grain else { return };
        if let GrainFrom::Round { through, along } = own.from {
            push(LINE, list(self.lines.len() + 1, self.line(through, along)));
            for (key, v) in THROUGH.into_iter().zip(through) {
                push(key, FieldValue::Length(v));
            }
            for (key, v) in ALONG.into_iter().zip(along) {
                push(key, FieldValue::Number(v));
            }
        }
        let options = match own.from {
            GrainFrom::Round { .. } => ROUND,
            _ => AXES,
        };
        let selected = usize::from(own.first);
        push(FIRST, FieldValue::Choice { options, selected });
        push(ANGLE, FieldValue::Angle(own.angle.to_radians()));
    }

    /// The row of the line that is this one; 0: typed.
    fn line(&self, through: [f64; 3], along: [f64; 3]) -> usize {
        let is = |l: &(String, Line)| clean(l.1 .0) == through && clean(l.1 .1) == along;
        self.lines.iter().position(is).map_or(0, |i| i + 1)
    }

    /// The rows of list [`FROM`]; axes of a system that is not there any more
    /// have one of their own.
    fn names(&self, grain: Option<Grain>) -> Vec<String> {
        let systems = self.systems.iter().map(|s| s.0.clone());
        let mut out: Vec<String> = self.fixed.iter().cloned().chain(systems).collect();
        if self.chosen(grain) == out.len() {
            out.push(self.typed.clone());
        }
        out
    }

    /// The rows of list `key`, when it is one of these.
    pub(super) fn list(&self, key: &str, grain: Option<Grain>) -> Option<Vec<String>> {
        match key {
            FROM => Some(self.names(grain)),
            LINE => {
                let lines = self.lines.iter().map(|l| l.0.clone());
                Some(std::iter::once(self.typed.clone()).chain(lines).collect())
            }
            _ => None,
        }
    }

    /// `grain` after row `row` of list `key` was chosen.
    pub(super) fn select(&self, key: &str, row: usize, grain: Option<Grain>) -> Option<Grain> {
        let mut own = grain.unwrap_or_default();
        if key == LINE {
            if let Some((_, (point, along))) = row.checked_sub(1).and_then(|i| self.lines.get(i)) {
                own.from = GrainFrom::Round {
                    through: clean(*point),
                    along: clean(*along),
                };
            }
            return Some(own);
        }
        match row {
            0 => return None,
            1 => own.from = GrainFrom::Part,
            2 => {
                if matches!(own.from, GrainFrom::Round { .. }) {
                    return grain;
                }
                let (point, along) = (self.lines.first()).map_or((DVec3::ZERO, DVec3::Z), |l| l.1);
                own.from = GrainFrom::Round {
                    through: clean(point),
                    along: clean(along),
                };
                // A winding goes round.
                own.first = 1;
            }
            i => match self.systems.get(i - FIXED.len()) {
                Some(s) => own.from = GrainFrom::System(s.1),
                None => return grain,
            },
        }
        Some(own)
    }
}

/// Puts `value` of row `key` into `grain`; a value that gives no axes is left
/// out.
pub(super) fn set(grain: &mut Grain, key: &str, value: FieldValue) {
    let mut own = *grain;
    let at = |keys: [&str; 3]| keys.iter().position(|k| *k == key);
    match (value, &mut own.from) {
        (FieldValue::Choice { selected, .. }, _) if key == FIRST => {
            own.first = u8::try_from(selected).unwrap_or(0);
        }
        (FieldValue::Angle(v), _) if key == ANGLE => own.angle = v.to_degrees(),
        (FieldValue::Length(v), GrainFrom::Round { through, .. }) => {
            if let Some(i) = at(THROUGH) {
                through[i] = v;
            }
        }
        (FieldValue::Number(v), GrainFrom::Round { along, .. }) => {
            if let Some(i) = at(ALONG) {
                along[i] = v;
            }
        }
        _ => {}
    }
    if own.is_usable() {
        *grain = own;
    }
}

/// Is `key` one of these rows?
pub(super) fn is_of(key: &str) -> bool {
    key.starts_with("f_ana_grain_")
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_line_is_proposed_and_can_be_typed_over() {
        let offered = Offered {
            fixed: vec![String::new(); 3],
            lines: vec![("own".into(), (DVec3::X, DVec3::Z))],
            systems: vec![("System".into(), clean3())],
            ..Offered::default()
        };
        let mut own = offered.select(FROM, 2, None).unwrap();
        let round = |through, along| GrainFrom::Round { through, along };
        assert_eq!(own.from, round([1.0, 0.0, 0.0], [0.0, 0.0, 1.0]));
        assert_eq!((own.first, offered.chosen(Some(own))), (1, 2));
        set(&mut own, THROUGH[1], FieldValue::Length(4.0));
        assert_eq!(own.from, round([1.0, 4.0, 0.0], [0.0, 0.0, 1.0]));
        // No direction at all is not taken.
        set(&mut own, ALONG[2], FieldValue::Number(0.0));
        assert_eq!(own.from, round([1.0, 4.0, 0.0], [0.0, 0.0, 1.0]));
        set(&mut own, ANGLE, FieldValue::Angle(0.5));
        assert!((own.angle - 0.5f64.to_degrees()).abs() < 1e-12);
        let own = offered.select(FROM, 3, Some(own)).unwrap();
        assert_eq!(own.from, GrainFrom::System(clean3()));
        assert_eq!(offered.select(FROM, 0, Some(own)), None);
    }

    fn clean3() -> [[f64; 3]; 3] {
        [[0.0, 1.0, 0.0], [-1.0, 0.0, 0.0], [0.0, 0.0, 1.0]]
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! The axis a turning body let something go about, taken from the design:
//! a straight or round edge, a round face, a line or an axis of an axis
//! system (docs/design/impact-cases.md, "Let go from a turning body"). What
//! is taken stands in the typed rows, where it can be changed.

use super::piece_rims::main_axis;
use super::thrown::{is, THROWN};
use crate::analysis::{ItemId, StudyKind, Thrown};
use crate::analysis_source::Source;
use crate::analysis_symbols::{axis_of, weighted_middle};
use crate::build::Shape;
use crate::command::{Cx, Field, FieldValue, Pick, SelItem};
use crate::i18n::{tr, Lang};
use crate::naming::SubRef;
use glam::DVec3;
use kangal_kernel::curve::Curve;

const ON: &str = "f_ana_thrown_on";
const DATUM: &str = "f_ana_thrown_datum";
/// Smaller parts of a direction are rounding.
const TINY: f64 = 1e-12;

/// A point and a direction.
type Line = (DVec3, DVec3);

/// The lines the part offers and what was clicked.
#[derive(Default)]
pub(super) struct Axes {
    offered: Vec<(String, Line)>,
    typed: String,
    clicked: Option<Pick>,
    chosen: usize,
    /// The axis was said: none is proposed any more.
    own: bool,
}

/// The axis `sub` of `solid` has.
pub(super) fn line_of(solid: &Shape, sub: SubRef) -> Option<Line> {
    match sub {
        SubRef::Face(f) => axis_of(solid, f),
        SubRef::Edge(e) => {
            let edge = solid.solid.edges.get(e)?;
            match &edge.curve {
                Curve::Line(_) => {
                    let [a, b] = [edge.eval(edge.t0), edge.eval(edge.t1)];
                    Some((a, (b - a).try_normalize()?))
                }
                Curve::Circle(c) => Some((c.center, c.normal())),
                _ => None,
            }
        }
        SubRef::Vertex(_) => None,
    }
}

/// Lets `thrown` turn about `line`, the way round it had as far as it can.
fn put(thrown: &mut Thrown, (point, along): Line) {
    let now = DVec3::from_array(thrown.direction());
    let along = if along.dot(now) < 0.0 { -along } else { along };
    let clean = |v: f64| if v.abs() < TINY { 0.0 } else { v };
    thrown.through = point.to_array().map(clean);
    let along = along.to_array().map(clean);
    let all = crate::analysis::Toward::ALL;
    let axis = all.into_iter().find(|t| t.direction() == along);
    thrown.about = axis.unwrap_or(thrown.about);
    thrown.along = axis.is_none().then_some(along);
}

impl Axes {
    pub(super) fn of(kind: StudyKind, source: Option<&Source>, lang: Lang) -> Axes {
        let mut offered = Vec::new();
        if let Some(of) = source.map(|s| &s.reference) {
            let names = ["ana_toward_x", "ana_toward_y", "ana_toward_z"];
            for s in &of.systems {
                for (key, axis) in names.into_iter().zip(s.axes) {
                    offered.push((format!("{}, {}", s.name, tr(lang, key)), (s.origin, axis)));
                }
            }
            let lines = of.lines.iter();
            offered.extend(lines.map(|l| (l.name.clone(), (l.point, l.along))));
        }
        Axes {
            offered,
            typed: tr(lang, "ana_thrown_typed").to_owned(),
            own: matches!(kind, StudyKind::Impact(h) if h.thrown.is_some_and(|t| {
                Thrown { piece: None, ..t } != Thrown::USUAL
            })),
            ..Axes::default()
        }
    }

    /// Proposes the axis of the round faces of `solid`, the body that turned,
    /// until one is said.
    pub(super) fn propose(&self, kind: &mut StudyKind, solid: &Shape) {
        let StudyKind::Impact(hit) = kind else { return };
        let Some(thrown) = hit.thrown.as_mut().filter(|_| !self.own) else {
            return;
        };
        let count = solid.solid.faces.len();
        let area = |f| weighted_middle(solid, &[f]).1;
        if let Some(line) = main_axis(count, |f| axis_of(solid, f), area) {
            put(thrown, line);
        }
    }

    /// Puts its rows below the switch in `out`; `active`: the next click in
    /// the view is for its box.
    pub(super) fn put_rows(&self, kind: StudyKind, active: bool, out: &mut Vec<Field>) {
        let switch = out.iter().position(|f| f.key == THROWN);
        let Some(switch) = switch.filter(|_| is(kind)) else {
            return;
        };
        let filled = self.clicked;
        let mut own = vec![Field {
            key: ON,
            value: FieldValue::Slot { filled, active },
        }];
        if !self.offered.is_empty() {
            own.push(Field {
                key: DATUM,
                value: FieldValue::List {
                    rows: self.offered.len() + 1,
                    selected: Some(self.chosen),
                },
            });
        }
        out.splice(switch + 1..switch + 1, own);
    }

    /// The rows of list `key`, when it is this one.
    pub(super) fn list(&self, key: &str) -> Option<Vec<String>> {
        let names = self.offered.iter().map(|o| o.0.clone());
        (key == DATUM).then(|| std::iter::once(self.typed.clone()).chain(names).collect())
    }

    pub(super) fn select(&mut self, kind: &mut StudyKind, key: &str, row: Option<usize>) {
        let (DATUM, StudyKind::Impact(hit)) = (key, kind) else {
            return;
        };
        self.chosen = row.filter(|r| *r <= self.offered.len()).unwrap_or(0);
        self.clicked = None;
        let line = self.chosen.checked_sub(1).map(|i| self.offered[i].1);
        if let (Some(thrown), Some(line)) = (&mut hit.thrown, line) {
            put(thrown, line);
            self.own = true;
        }
    }

    /// `item` was clicked in the view. The body it is of.
    pub(super) fn pick(&mut self, cx: &Cx, kind: &mut StudyKind, item: &SelItem) -> Option<ItemId> {
        let (SelItem::Sub { feature, name }, StudyKind::Impact(hit)) = (item, kind) else {
            return None;
        };
        let solids = cx.analysis.source.iter().flat_map(|s| s.solids());
        let mut found = solids.filter_map(|s| {
            let sub = s.resolve(name).ok()?;
            Some((s.feature, sub, line_of(s, sub)?))
        });
        let (shown, sub, line) = found.next()?;
        put(hit.thrown.as_mut()?, line);
        self.clicked = Some(Pick::Sub(*feature, sub));
        (self.chosen, self.own) = (0, true);
        cx.doc.analysis()?.body_shown(shown).map(|b| b.id)
    }

    /// Row `key` changed: the box was emptied, or the axis typed over. Is the
    /// next click for its box now?
    pub(super) fn set(&mut self, key: &str, value: &FieldValue) -> bool {
        let emptied = matches!((key, value), (ON, FieldValue::Slot { filled: None, .. }));
        let typed = super::thrown::is_of_axis(key);
        if emptied || key == THROWN || typed {
            (self.clicked, self.chosen) = (None, 0);
            self.own = typed || (self.own && key != THROWN);
        }
        matches!((key, value), (ON, FieldValue::Slot { active: true, .. }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Hit, Toward};

    #[test]
    fn a_line_keeps_the_way_round_and_fills_the_typed_rows() {
        let mut own = Thrown::USUAL;
        put(&mut own, (DVec3::new(5.0, 6.0, 7.0), -DVec3::Z));
        assert_eq!((own.about, own.along), (Toward::Z, None));
        assert_eq!(own.through, [5.0, 6.0, 7.0]);
        let slanted = DVec3::new(0.6, 0.0, 0.8);
        put(&mut own, (DVec3::ZERO, slanted));
        assert_eq!(own.along, Some([0.6, 0.0, 0.8]));
        assert!((DVec3::from_array(own.direction()) - slanted).length() < 1e-12);
    }

    #[test]
    fn a_datum_axis_is_chosen_and_typing_lets_it_go() {
        let mut axes = Axes {
            offered: vec![("Axis".into(), (DVec3::X, DVec3::Y))],
            typed: "typed".into(),
            ..Axes::default()
        };
        let mut kind = StudyKind::Impact(Hit {
            thrown: Some(Thrown::USUAL),
            ..Hit::USUAL
        });
        axes.select(&mut kind, DATUM, Some(1));
        let StudyKind::Impact(hit) = kind else {
            unreachable!()
        };
        let own = hit.thrown.unwrap();
        assert_eq!((own.about, own.through), (Toward::Y, [1.0, 0.0, 0.0]));
        assert_eq!(axes.chosen, 1);
        axes.set("f_ana_thrown_x", &FieldValue::Length(3.0));
        assert_eq!(axes.chosen, 0);
        assert_eq!(axes.list(DATUM).unwrap().len(), 2);
    }
}

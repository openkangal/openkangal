// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Constraint and Contact commands: one or two picks, then a click for the
//! place of the value.

use super::fit::{as_pair, class, existing, line_distance_parallel, parallel, picked_ref, Class};
use crate::auto_constraint;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Request, ToolSettings};
use crate::commands::circle_sides;
use crate::commands::surplus;
use crate::constrain::{measure, on_current_branch, settle_keeping_radii};
use crate::doc::FeatureId;
use crate::sketch::{ConstraintId, ConstraintKind, Measure, Part, Ref, Sketch, SketchEntity};

/// The centre of a circle, for constraints that measure from it.
pub(super) fn centre(sketch: &Sketch, r: &Ref) -> Ref {
    match r
        .element()
        .and_then(|id| sketch.element(id))
        .map(|e| e.curve.clone())
    {
        Some(
            SketchEntity::Circle { .. } | SketchEntity::Arc { .. } | SketchEntity::Ellipse { .. },
        ) if r.part == Part::Curve => Ref {
            part: Part::Center,
            ..*r
        },
        _ => *r,
    }
}

/// What the quick Constraint command makes of one or two references:
/// a line's length or a circle's radius; between two elements, their
/// distance, or the angle between two lines that are not parallel.
fn quick(
    sketch: &Sketch,
    refs: &[Ref],
    along: Option<Measure>,
    side: usize,
) -> Option<ConstraintKind> {
    use Class::*;
    use ConstraintKind::*;
    let classes: Vec<Class> = refs
        .iter()
        .map(|r| class(sketch, r))
        .collect::<Option<_>>()?;
    Some(match classes.as_slice() {
        // An axis alone has no length.
        [Line] if refs[0].element().is_none() => return None,
        // An infinite line has no length either.
        [Line] if refs[0].element().is_some_and(|id| sketch.is_infinite(id)) => return None,
        [Line] => Length {
            line: refs[0],
            value: 0.0,
        },
        // A full circle gets a diameter, an arc a radius.
        [Circle] if full_circle(sketch, &refs[0]) => Diameter {
            circle: refs[0],
            value: 0.0,
        },
        [Circle] => Radius {
            circle: refs[0],
            value: 0.0,
        },
        // An ellipse's main size is its major semi-axis.
        [Ellipse] => SemiMajor {
            ellipse: refs[0],
            value: 0.0,
        },
        [Line, Line] => {
            if parallel(sketch, &refs[0], &refs[1]) {
                Distance {
                    a: refs[0],
                    b: refs[1],
                    value: 0.0,
                    side: 1,
                }
            } else {
                Angle {
                    a: refs[0],
                    b: refs[1],
                    value: 0.0,
                }
            }
        }
        // Two points measured along H or V (Measure Direction).
        [Point, Point] if along.is_some() => DirectedDistance {
            a: refs[0],
            b: refs[1],
            value: 0.0,
            side: 1,
            dir: along?,
        },
        [_, _] => Distance {
            a: circle_sides::end(sketch, &refs[0], side)
                .unwrap_or_else(|| centre(sketch, &refs[0])),
            b: circle_sides::end(sketch, &refs[1], side)
                .unwrap_or_else(|| centre(sketch, &refs[1])),
            value: 0.0,
            side: 1,
        },
        _ => return None,
    })
}

/// Whether `r` is the curve of a full circle (not an arc).
fn full_circle(sketch: &Sketch, r: &Ref) -> bool {
    r.element()
        .and_then(|id| sketch.element(id))
        .is_some_and(|e| matches!(e.curve, SketchEntity::Circle { .. }))
}

/// What the Contact command makes of two references: coincidence of points, of
/// a point and a curve or of two lines (collinear), tangency of a line and a
/// circle, concentricity of two circles.
fn contact(sketch: &Sketch, refs: &[Ref]) -> Option<ConstraintKind> {
    use Class::*;
    use ConstraintKind::*;
    let classes: Vec<Class> = refs
        .iter()
        .map(|r| class(sketch, r))
        .collect::<Option<_>>()?;
    Some(match classes.as_slice() {
        [Point, _] | [_, Point] => Coincident {
            a: refs[0],
            b: refs[1],
        },
        [Line, Circle | Ellipse | Spline]
        | [Circle, Line | Ellipse | Spline]
        | [Ellipse, Line | Circle]
        | [Spline, Line | Circle] => Tangent {
            a: refs[0],
            b: refs[1],
            side: 1,
        },
        [Ellipse, Ellipse] => Concentric {
            a: refs[0],
            b: refs[1],
        },
        [Circle, Circle] => Concentric {
            a: refs[0],
            b: refs[1],
        },
        // Two axes are fixed; nothing to make.
        [Line, Line] if refs.iter().all(|r| r.element().is_none()) => return None,
        [Line, Line] => Coincident {
            a: refs[0],
            b: refs[1],
        },
        _ => return None,
    })
}

/// Adds a constraint on the branch the geometry is on, a dimension at its
/// measured value, with its value shown at `label` when given. Returns its
/// id, and whether it is a size too many: that one is read-only unless
/// `as_size`.
fn add_constraint(
    cx: &mut Cx,
    sketch_id: FeatureId,
    kind: ConstraintKind,
    label: Option<glam::DVec2>,
    as_size: bool,
) -> Option<(ConstraintId, bool)> {
    cx.doc.checkpoint();
    let sketch = cx.doc.sketch_mut(sketch_id)?;
    // A coincidence of two lines (Contact) is kept as its two ends on the
    // other line, as the dialog makes it.
    if let Some(ends) = as_pair(sketch, &kind) {
        let mut first = None;
        for end in ends {
            if existing(sketch, &end).is_none() {
                let end = on_current_branch(sketch, end);
                let id = sketch.constrain(end);
                settle_keeping_radii(sketch, id);
                first = first.or(Some(id));
            }
        }
        return first.map(|id| (id, false));
    }
    let mut kind = on_current_branch(sketch, kind);
    if let Some(v) = measure(sketch, &kind) {
        kind.set_value(v);
    }
    let implied = line_distance_parallel(sketch, &kind);
    let id = match label {
        Some(at) => sketch.constrain_at(kind, at),
        None => sketch.constrain(kind),
    };
    // A coincidence of two points replaces the point-on-curve it implies.
    auto_constraint::replace_implied(sketch, id);
    let too_many = surplus::is_one(sketch, id);
    if too_many && !as_size {
        surplus::set(sketch, id, false);
        return Some((id, true));
    }
    // A contact or a coincidence with a circle moves the circle, not its
    // size.
    settle_keeping_radii(sketch, id);
    if let Some(parallel) = implied {
        auto_constraint::add(sketch, parallel);
    }
    Some((id, too_many))
}

/// The quick Constraint command (one element: its dimension, placed where
/// you click; two elements: their distance or angle, made at the second pick
/// and then placed where you click) and the Contact command (two elements
/// brought into contact).
///
/// A two-element dimension exists from the second pick (or from the start,
/// with two elements preselected), at the place the view chooses; the click
/// that follows only moves its value there. Whatever else ends the command
/// (Esc, another command, leaving the sketch, an agent's next call) leaves
/// it where it is, so it is never lost and the command never waits on it
/// (docs/design/sketch-dimensions.md).
pub struct PickConstraint {
    contact: bool,
    sketch: Option<FeatureId>,
    first: Option<Ref>,
    /// The two-element dimension made, whose value follows the cursor
    /// until a click places it, with its kind as made.
    placing: Option<(ConstraintId, ConstraintKind)>,
    /// The dimension of the first element alone, once it is picked.
    single: Option<ConstraintKind>,
    cursor: Option<glam::DVec2>,
    /// The measure direction of a dimension between two points (the mode row
    /// of the settings window); `None` is the true distance.
    along: Option<Measure>,
    /// What a distance to a circle is measured from (`circle_sides::SIDES`).
    circles: usize,
    /// The dimension being placed is a size too many.
    too_many: bool,
    /// A size too many stays a size (`surplus`).
    as_size: bool,
}

/// Key of the measure direction row and its options (i18n keys).
const MEASURE: &str = "constraint_measure";
const MEASURES: [&str; 3] = ["measure_true", "measure_h", "measure_v"];

impl PickConstraint {
    pub fn quick() -> Self {
        PickConstraint {
            contact: false,
            sketch: None,
            first: None,
            placing: None,
            single: None,
            cursor: None,
            along: None,
            circles: 0,
            too_many: false,
            as_size: false,
        }
    }

    pub fn contact() -> Self {
        PickConstraint {
            contact: true,
            sketch: None,
            first: None,
            placing: None,
            single: None,
            cursor: None,
            along: None,
            circles: 0,
            too_many: false,
            as_size: false,
        }
    }

    fn make(&self, sketch: &Sketch, refs: &[Ref]) -> Option<ConstraintKind> {
        if self.contact {
            contact(sketch, refs)
        } else {
            quick(sketch, refs, self.along, self.circles)
        }
    }

    /// Makes the constraint of two elements. A dimension then waits for the
    /// click that places its value (`Flow::Continue`); anything else is
    /// done.
    fn make_two(&mut self, cx: &mut Cx, sketch_id: FeatureId, kind: ConstraintKind) -> Flow {
        let added = add_constraint(cx, sketch_id, kind, None, self.as_size);
        let id = added.map(|(id, _)| id);
        self.too_many = added.is_some_and(|(_, too_many)| too_many);
        cx.selection.clear();
        self.first = None;
        self.single = None;
        let made = id.and_then(|id| Some((id, cx.doc.sketch(sketch_id)?.constraint(id)?)));
        match made {
            Some((id, c)) if !self.contact && c.kind.value().is_some() => {
                self.placing = Some((id, c.kind.clone()));
                Flow::Continue
            }
            _ => Flow::Finish,
        }
    }
}

impl Command for PickConstraint {
    fn id(&self) -> &'static str {
        if self.contact {
            "contact"
        } else {
            "constraint"
        }
    }

    fn prompt(&self) -> &'static str {
        if self.placing.is_some() {
            return if self.too_many {
                "prompt_constraint_surplus"
            } else {
                "prompt_constraint_place"
            };
        }
        match (self.contact, self.first.is_some()) {
            (false, false) => "prompt_constraint_first",
            (false, true) => "prompt_constraint_second",
            (true, false) => "prompt_contact_first",
            (true, true) => "prompt_contact_second",
        }
    }

    fn request(&self) -> Request {
        if self.placing.is_some() {
            // Every click places the value, on geometry or not.
            return Request {
                pick: None,
                point: true,
                dialog: false,
            };
        }
        Request {
            pick: Some(crate::command::SelFilter::SketchGeometry),
            // A click on empty space places a single-element dimension.
            point: !self.contact && self.first.is_some(),
            dialog: false,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let sketch_id = cx.active_sketch.ok_or("err_select_to_constrain")?;
        self.sketch = Some(sketch_id);
        self.circles = cx.memory.circle_side;
        // Selection -> command: two selected elements that fit are constrained
        // at once (a dimension then follows the cursor to be placed);
        // otherwise the command starts and waits for picks.
        let refs = cx.selected_refs(sketch_id);
        if refs.len() == 2 {
            if let Some(kind) = cx.doc.sketch(sketch_id).and_then(|s| self.make(s, &refs)) {
                return Ok(self.make_two(cx, sketch_id, kind));
            }
        }
        // One selected element is the first pick.
        if refs.len() == 1 {
            self.first = Some(refs[0]);
            self.single = cx
                .doc
                .sketch(sketch_id)
                .and_then(|s| quick(s, &refs, self.along, self.circles));
        }
        cx.selection.clear();
        Ok(Flow::Continue)
    }

    fn pick(&mut self, cx: &mut Cx, item: &crate::command::SelItem) -> Flow {
        let (Some(sketch_id), Some(r)) = (self.sketch, picked_ref(item)) else {
            return Flow::Continue;
        };
        let Some(first) = self.first else {
            self.first = Some(r);
            if !self.contact {
                self.single = cx
                    .doc
                    .sketch(sketch_id)
                    .and_then(|s| quick(s, &[r], self.along, self.circles));
            }
            cx.select_only_item(item.clone());
            return Flow::Continue;
        };
        if first == r {
            return Flow::Continue;
        }
        let kind = cx
            .doc
            .sketch(sketch_id)
            .and_then(|s| self.make(s, &[first, r]));
        match kind {
            Some(kind) => self.make_two(cx, sketch_id, kind),
            None => Flow::Continue,
        }
    }

    fn hover(&mut self, p: glam::DVec2) {
        self.cursor = Some(p);
    }

    fn holds_pick(&self) -> bool {
        self.first.is_some()
    }

    fn remember(&self, memory: &mut crate::command::ToolMemory) {
        if !self.contact {
            memory.circle_side = self.circles;
        }
    }

    fn settings(&self) -> ToolSettings {
        if self.contact {
            return ToolSettings::default();
        }
        let selected = match self.along {
            None => 0,
            Some(Measure::Horizontal) => 1,
            Some(Measure::Vertical) => 2,
        };
        let mut rows = vec![Field {
            key: MEASURE,
            value: FieldValue::Choice {
                options: &MEASURES,
                selected,
            },
        }];
        let mut more = vec![Field {
            key: circle_sides::ROW,
            value: FieldValue::Choice {
                options: &circle_sides::SIDES,
                selected: self.circles,
            },
        }];
        // The question stands in sight while it is asked.
        let asked = self.placing.is_some() && self.too_many;
        let place = if asked { &mut rows } else { &mut more };
        place.push(surplus::row(self.as_size));
        ToolSettings { rows, more }
    }

    fn set_setting(&mut self, key: &str, value: FieldValue) -> bool {
        let FieldValue::Choice { selected, .. } = value else {
            return false;
        };
        if key == circle_sides::ROW {
            self.circles = selected.min(circle_sides::SIDES.len() - 1);
            return true;
        }
        if key == surplus::ROW {
            self.as_size = selected == 1;
            return true;
        }
        if key != MEASURE {
            return false;
        }
        self.along = match selected {
            1 => Some(Measure::Horizontal),
            2 => Some(Measure::Vertical),
            _ => None,
        };
        true
    }

    fn dimension_preview(&self) -> Option<(ConstraintKind, glam::DVec2)> {
        if self.contact {
            return None;
        }
        if let Some((_, kind)) = &self.placing {
            return Some((kind.clone(), self.cursor?));
        }
        Some((self.single.clone()?, self.cursor?))
    }

    fn placing(&self) -> Option<ConstraintId> {
        self.placing.as_ref().map(|(id, _)| *id)
    }

    fn point(&mut self, cx: &mut Cx, p: glam::DVec2) -> Flow {
        if let (Some(sketch_id), Some((id, _))) = (self.sketch, self.placing.take()) {
            // Part of the undo step that made it.
            if let Some(sketch) = cx.doc.sketch_mut(sketch_id) {
                let there = (sketch.constraint(id))
                    .and_then(|c| crate::constrain::angle_sector::at(sketch, &c.kind, p));
                let made = sketch.constraints.iter_mut().find(|c| c.id == id);
                if let (Some(kind), Some(c)) = (there, made) {
                    c.kind = kind;
                }
                sketch.place_label(id, p);
                if self.too_many {
                    surplus::set(sketch, id, self.as_size);
                }
            }
            return Flow::Finish;
        }
        let (Some(sketch_id), Some(first)) = (self.sketch, self.first) else {
            return Flow::Continue;
        };
        let kind = cx
            .doc
            .sketch(sketch_id)
            .and_then(|s| quick(s, &[first], self.along, self.circles));
        match kind {
            Some(kind) => {
                add_constraint(cx, sketch_id, kind, Some(p), self.as_size);
                cx.selection.clear();
                Flow::Finish
            }
            None => Flow::Continue,
        }
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! The window of a dimension: its value, and what it measures.

use super::fit::{class, is_arc, Class};
use crate::command::{Command, Cx, Field, FieldValue, Flow, Request};
use crate::commands::arc_chord;
use crate::commands::circle_sides;
use crate::commands::reconnect::Supports;
use crate::commands::tolerance_rows::ToleranceRows;
use crate::constrain::{measure, on_current_branch};
use crate::doc::FeatureId;
use crate::sketch::{ConstraintId, ConstraintKind, ElementId, Measure, Part, Ref, Sketch};

/// The Measure direction choices of a distance between two points or a line's
/// length (Constraint Definition).
const MEASURE_DIRECTIONS: &[&str] = &["opt_measure_along", "opt_measure_h", "opt_measure_v"];
/// The Radius / Diameter switch of a circle's dimension.
const RADIUS_DIAMETER: &[&str] = &["opt_radius", "opt_diameter"];
/// Which angle of two lines (`angle_sector`).
const SECTOR: &str = "f_angle_sector";
const SECTORS: [&str; 2] = ["f_angle_between", "f_angle_beside"];

/// Constraint Definition: double-click a dimension, type its new
/// value; tick Reference to make it a driven dimension (its value then follows
/// the geometry, shown in brackets), Deactivate to leave it out of the solve,
/// switch a distance's Measure direction or a circle's Radius / Diameter.
pub struct DimensionEdit {
    sketch: FeatureId,
    id: ConstraintId,
    /// The constraint as the dialog will write it (direction and radius /
    /// diameter switches applied).
    kind: ConstraintKind,
    /// The value shown to the user: a dimension's value is never negative (an
    /// angle's sense is the order of its lines).
    value: f64,
    reference: bool,
    deactivated: bool,
    /// The dimension measures between two points (or a line's ends), so it
    /// has a Measure direction.
    points: bool,
    /// The side its circle ends are measured from.
    circles: [Option<usize>; 2],
    /// The arc whose length or chord it is (`arc_chord`).
    arc: Option<(ElementId, usize)>,
    /// The elements it stands on, as boxes (Reconnect).
    supports: Supports,
    /// It has a value (a geometric constraint has none).
    dimension: bool,
    tolerance: ToleranceRows,
}

impl DimensionEdit {
    /// The dialog of constraint `c` of `sketch` (feature `id`): its value, if
    /// it is a dimension, and its elements. `None` for one with neither.
    pub fn of(id: FeatureId, sketch: &Sketch, c: &crate::sketch::Constraint) -> Option<Self> {
        let supports = Supports::of(&c.kind);
        let dimension = c.kind.value().is_some();
        if !dimension && !supports.any() {
            return None;
        }
        let v = c.kind.value().unwrap_or_default();
        let points = match &c.kind {
            // An arc's length is measured along it: no Measure direction.
            ConstraintKind::Length { line, .. } => !is_arc(sketch, line),
            ConstraintKind::DirectedDistance { .. } => true,
            ConstraintKind::Distance { a, b, .. } => point_pair(sketch, a, b),
            _ => false,
        };
        Some(DimensionEdit {
            sketch: id,
            id: c.id,
            kind: c.kind.clone(),
            value: v.abs(),
            reference: c.is_reference(),
            deactivated: c.deactivated,
            points,
            circles: circle_sides::of(sketch, &c.kind),
            arc: arc_chord::of(sketch, &c.kind),
            supports,
            dimension,
            tolerance: ToleranceRows::of(c.tolerance),
        })
    }

    /// The constraint goes to `kind` (other elements): the rows that depend
    /// on them are made again.
    fn moved_to(&mut self, sketch: &Sketch, kind: ConstraintKind) {
        self.points = match &kind {
            ConstraintKind::Length { line, .. } => !is_arc(sketch, line),
            ConstraintKind::DirectedDistance { .. } => true,
            ConstraintKind::Distance { a, b, .. } => point_pair(sketch, a, b),
            _ => false,
        };
        self.arc = arc_chord::of(sketch, &kind);
        self.circles = circle_sides::of(sketch, &kind);
        self.value = kind.value().unwrap_or(self.value).abs();
        self.kind = kind;
    }

    fn angle(&self) -> bool {
        matches!(
            self.kind,
            ConstraintKind::Angle { .. } | ConstraintKind::ArcAngle { .. }
        )
    }

    /// A value of 0 is allowed (a directed distance means "aligned").
    fn zero_ok(&self) -> bool {
        matches!(self.kind, ConstraintKind::DirectedDistance { .. })
    }

    /// The Measure direction row's choice.
    fn direction(&self) -> usize {
        match &self.kind {
            ConstraintKind::DirectedDistance { dir, .. } => match dir {
                Measure::Horizontal => 1,
                Measure::Vertical => 2,
            },
            _ => 0,
        }
    }

    /// The dimension measured the other way (`choice` in
    /// [`MEASURE_DIRECTIONS`]), its value taken from the geometry.
    fn redirect(&mut self, sketch: &Sketch, choice: usize) {
        let (a, b) = match &self.kind {
            ConstraintKind::Length { line, .. } => match line.element() {
                Some(id) => (Ref::start(id), Ref::end(id)),
                None => return,
            },
            ConstraintKind::Distance { a, b, .. }
            | ConstraintKind::DirectedDistance { a, b, .. } => (*a, *b),
            _ => return,
        };
        let kind = match choice {
            0 => match (a.element(), b.element()) {
                // An arc's Length is that of the arc, not between its ends.
                (Some(x), Some(y))
                    if x == y
                        && a.part == Part::Start
                        && b.part == Part::End
                        && !is_arc(sketch, &Ref::curve(x)) =>
                {
                    ConstraintKind::Length {
                        line: Ref::curve(x),
                        value: 0.0,
                    }
                }
                _ => ConstraintKind::Distance {
                    a,
                    b,
                    value: 0.0,
                    side: 1,
                },
            },
            1 | 2 => ConstraintKind::DirectedDistance {
                a,
                b,
                value: 0.0,
                side: 1,
                dir: if choice == 1 {
                    Measure::Horizontal
                } else {
                    Measure::Vertical
                },
            },
            _ => return,
        };
        self.measured(sketch, kind);
    }

    /// The dimension is `kind` from now on, with the value the geometry has.
    fn measured(&mut self, sketch: &Sketch, kind: ConstraintKind) {
        let mut kind = on_current_branch(sketch, kind);
        if let Some(v) = measure(sketch, &kind) {
            kind.set_value(v.abs());
            self.value = v.abs();
        }
        self.kind = on_current_branch(sketch, kind);
    }

    /// The Radius / Diameter switch: the same circle, the value doubled or
    /// halved.
    fn switch_radius(&mut self, diameter: bool) {
        self.kind = match (&self.kind, diameter) {
            (ConstraintKind::Radius { circle, .. }, true) => {
                self.value *= 2.0;
                ConstraintKind::Diameter {
                    circle: *circle,
                    value: self.value,
                }
            }
            (ConstraintKind::Diameter { circle, .. }, false) => {
                self.value /= 2.0;
                ConstraintKind::Radius {
                    circle: *circle,
                    value: self.value,
                }
            }
            _ => return,
        };
    }
}

/// Are `a` and `b` both points (ends, centres, sketch points)?
fn point_pair(sketch: &Sketch, a: &Ref, b: &Ref) -> bool {
    class(sketch, a) == Some(Class::Point) && class(sketch, b) == Some(Class::Point)
}

impl Command for DimensionEdit {
    fn id(&self) -> &'static str {
        "dimension_edit"
    }

    fn prompt(&self) -> &'static str {
        if self.supports.waits() {
            "prompt_reconnect"
        } else if self.dimension {
            "prompt_dimension"
        } else {
            "prompt_constraint_definition"
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: self
                .supports
                .waits()
                .then_some(crate::command::SelFilter::SketchGeometry),
            dialog: true,
            ..Default::default()
        }
    }

    fn fields(&self) -> Vec<Field> {
        let value = if self.reference {
            // A reference dimension shows the geometry's value.
            FieldValue::Reading {
                value: self.value,
                unit: if self.angle() {
                    crate::command::Unit::Angle
                } else {
                    crate::command::Unit::Length
                },
                approx: false,
            }
        } else if self.angle() {
            FieldValue::Angle(self.value)
        } else {
            FieldValue::Length(self.value)
        };
        let mut fields = Vec::new();
        if self.dimension {
            fields.push(Field {
                key: "f_value",
                value,
            });
            fields.push(Field {
                key: "f_reference",
                value: FieldValue::Bool(self.reference),
            });
        }
        fields.push(Field {
            key: "f_deactivate",
            value: FieldValue::Bool(self.deactivated),
        });
        if self.points {
            fields.push(Field {
                key: "f_measure_dir",
                value: FieldValue::Choice {
                    options: MEASURE_DIRECTIONS,
                    selected: self.direction(),
                },
            });
        }
        if matches!(
            self.kind,
            ConstraintKind::Radius { .. } | ConstraintKind::Diameter { .. }
        ) {
            fields.push(Field {
                key: "f_radius_diameter",
                value: FieldValue::Choice {
                    options: RADIUS_DIAMETER,
                    selected: usize::from(matches!(self.kind, ConstraintKind::Diameter { .. })),
                },
            });
        }
        if let Some(beside) = crate::constrain::angle_sector::beside(&self.kind) {
            fields.push(Field {
                key: SECTOR,
                value: FieldValue::Choice {
                    options: &SECTORS,
                    selected: usize::from(beside),
                },
            });
        }
        fields.extend(self.tolerance.rows(self.dimension, self.angle()));
        fields.extend(arc_chord::row(self.arc));
        fields.extend(circle_sides::rows(self.circles));
        fields.extend(self.supports.rows());
        fields
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if self.supports.activate(key) {
            return;
        }
        match (key, value) {
            ("f_value", FieldValue::Length(v) | FieldValue::Angle(v)) if !self.reference => {
                self.value = v;
            }
            ("f_reference", FieldValue::Bool(b)) => self.reference = b,
            (SECTOR, FieldValue::Choice { selected, .. }) => {
                let beside = crate::constrain::angle_sector::beside(&self.kind);
                if beside == Some(selected == 0) {
                    self.kind.set_value(self.value);
                    self.kind = crate::constrain::angle_sector::supplement(&self.kind);
                    self.value = self.kind.value().unwrap_or(self.value);
                }
            }
            (key, value) if self.tolerance.set(key, &value) => {}
            ("f_deactivate", FieldValue::Bool(b)) => self.deactivated = b,
            ("f_radius_diameter", FieldValue::Choice { selected, .. }) => {
                self.switch_radius(selected == 1)
            }
            _ => {}
        }
    }

    /// Reconnect: the picked element takes the place of the active box's.
    fn pick(&mut self, cx: &mut Cx, item: &crate::command::SelItem) -> Flow {
        if let Some(sketch) = cx.doc.sketch(self.sketch) {
            if let Some(kind) = self.supports.pick(sketch, &self.kind, item) {
                self.moved_to(sketch, kind);
            }
        }
        Flow::Continue
    }

    /// The Measure direction takes its new value from the geometry.
    fn set_field_in(&mut self, cx: &mut Cx, key: &str, value: FieldValue) {
        if let ("f_measure_dir", FieldValue::Choice { selected, .. }) = (key, &value) {
            if self.points && self.direction() != *selected {
                if let Some(sketch) = cx.doc.sketch(self.sketch).cloned() {
                    self.redirect(&sketch, *selected);
                }
            }
            return;
        }
        if let (Some(sketch), FieldValue::Choice { selected, .. }) =
            (cx.doc.sketch(self.sketch).cloned(), &value)
        {
            if let Some(kind) = arc_chord::switched(self.arc, key, *selected) {
                self.measured(&sketch, kind);
                self.moved_to(&sketch, self.kind.clone());
                return;
            }
        }
        if let (Some(sketch), FieldValue::Choice { selected, .. }) =
            (cx.doc.sketch(self.sketch), &value)
        {
            if let Some(kind) = circle_sides::switched(sketch, &self.kind, key, *selected) {
                self.value = kind.value().unwrap_or(self.value).abs();
                self.circles = circle_sides::of(sketch, &kind);
                self.kind = kind;
                return;
            }
        }
        self.set_field(key, value);
    }

    /// The value is the dimension's parameter (parameters.md §2).
    fn param_target(&self, key: &str) -> Option<crate::params::ParamRef> {
        (key == "f_value").then(|| {
            crate::params::ParamRef::feature(
                self.sketch,
                crate::params::fields::dimension_path(self.id),
            )
        })
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.dimension
            && !self.reference
            && (self.value.is_nan() || self.value < 0.0 || (self.value == 0.0 && !self.zero_ok()))
        {
            return Err("err_value");
        }
        let tolerance = self.tolerance.checked()?;
        cx.doc.checkpoint();
        let Some(sketch) = cx.doc.sketch_mut(self.sketch) else {
            return Ok(Flow::Finish);
        };
        let Some(c) = sketch.constraints.iter_mut().find(|c| c.id == self.id) else {
            return Ok(Flow::Finish);
        };
        if c.kind.refs() != self.kind.refs() {
            // The value goes with the elements it measures.
            c.label = None;
        }
        c.kind = self.kind.clone();
        if self.dimension && !self.reference {
            c.kind.set_value(self.value);
        }
        c.mode = if self.reference {
            crate::sketch::ConstraintMode::Reference
        } else {
            crate::sketch::ConstraintMode::Driving
        };
        c.deactivated = self.deactivated;
        if self.dimension {
            c.tolerance = tolerance;
        }
        crate::constrain::measure_references(sketch);
        Ok(Flow::Finish)
    }
}

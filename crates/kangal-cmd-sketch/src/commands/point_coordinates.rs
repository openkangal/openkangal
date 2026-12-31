// SPDX-License-Identifier: AGPL-3.0-or-later
//! Point by Using Coordinates (CREATE): the second mode of the Point tool
//! (`workbench::mode_families`, family `fam_point`). A dialog with Cartesian
//! (H, V) or Polar (Radius, Angle) values, taken from the sketch origin or
//! from a sketch point picked in the box (a point selected before the tool
//! starts fills it).
//!
//! OK makes the point. Relative to the origin, a Cartesian point also gets
//! its H and V dimensions (the distances to the V and the H axis, so the
//! point is fixed by them); relative to another point, the same two values
//! stay as a horizontal and a vertical distance dimension (Measure Direction)
//! between the new point and the reference; a polar point is made without
//! constraints, or with Keep radius and angle on a construction line that
//! has both as dimensions.
//!
//! Circle Using Coordinates (the mode of the Circle family with a dialog) is
//! the same dialog for the centre plus the circle's Radius: OK makes the
//! circle, its centre dimensioned as the point would be, and a Radius
//! dimension.
use crate::command::{
    number_text, Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem,
    FIELD_DECIMALS,
};
use crate::constrain::on_current_branch;
use crate::i18n::{tr, Lang};
use crate::sketch::{ConstraintKind, ElementRole, Geom, Measure, Part, Ref, Sketch, SketchEntity};
use glam::DVec2;

const REFERENCE: &str = "pc_reference";
const NOTE: &str = "pc_note";
const SYSTEM: &str = "pc_system";
const H: &str = "pc_h";
const V: &str = "pc_v";
const RADIUS: &str = "pc_radius";
const ANGLE: &str = "pc_angle";
const CIRCLE_RADIUS: &str = "cc_radius";
const KEEP: &str = "pc_keep";

/// The coordinate systems of the dialog (i18n keys).
const SYSTEMS: [&str; 2] = ["pc_cartesian", "pc_polar"];
const CARTESIAN: usize = 0;
const POLAR: usize = 1;

pub struct PointCoordinates {
    /// The point the values are relative to; `None` is the sketch origin.
    reference: Option<Ref>,
    /// Where it was when it was picked (or the origin).
    base: DVec2,
    /// The reference box takes the next pick.
    active: bool,
    system: usize,
    h: f64,
    v: f64,
    radius: f64,
    angle: f64,
    /// Polar: a construction line holds the radius and the angle.
    keep: bool,
    /// Circle Using Coordinates: the circle's radius.
    circle: Option<f64>,
    /// The point OK made, for the formulas of H and V.
    made: Option<(crate::doc::FeatureId, crate::sketch::ElementId)>,
}

impl PointCoordinates {
    pub fn new() -> Self {
        PointCoordinates {
            reference: None,
            base: DVec2::ZERO,
            active: true,
            system: CARTESIAN,
            h: 0.0,
            v: 0.0,
            radius: 0.0,
            angle: 0.0,
            keep: false,
            circle: None,
            made: None,
        }
    }

    /// Circle Using Coordinates.
    pub fn circle() -> Self {
        PointCoordinates {
            circle: Some(10.0),
            ..Self::new()
        }
    }

    /// The point the values define.
    fn target(&self) -> DVec2 {
        self.base
            + match self.system {
                POLAR => DVec2::from_angle(self.angle) * self.radius,
                _ => DVec2::new(self.h, self.v),
            }
    }

    fn take(&mut self, cx: &Cx, at: Ref) {
        let Some(sketch) = cx.active_sketch.and_then(|s| cx.doc.sketch(s)) else {
            return;
        };
        let Some(p) = sketch.point(&at) else {
            return;
        };
        self.reference = (at.geom != Geom::Origin).then_some(at);
        self.base = p;
        self.active = false;
    }
}

impl Command for PointCoordinates {
    fn id(&self) -> &'static str {
        if self.circle.is_some() {
            "circle_coordinates"
        } else {
            "point_coordinates"
        }
    }

    fn prompt(&self) -> &'static str {
        if self.circle.is_some() {
            "prompt_circle_coordinates"
        } else {
            "prompt_point_coordinates"
        }
    }

    fn formula_row(&self, key: &str) -> Option<bool> {
        // Only a point placed from the origin has H and V as coordinates.
        matches!(key, H | V).then(|| self.circle.is_none() && self.reference.is_none())
    }

    fn param_target(&self, key: &str) -> Option<crate::params::ParamRef> {
        if self.formula_row(key) != Some(true) {
            return None;
        }
        let (sketch, id) = self.made?;
        let path = crate::params::fields::point_path(id, key == V);
        Some(crate::params::ParamRef::feature(sketch, path))
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::SketchGeometry),
            point: false,
            dialog: true,
        }
    }

    fn fields(&self) -> Vec<Field> {
        let length = |key, v| Field {
            key,
            value: FieldValue::Length(v),
        };
        let mut out = vec![
            Field {
                key: REFERENCE,
                value: FieldValue::Slot {
                    filled: self.reference.map(Pick::Sketch),
                    active: self.active,
                },
            },
            Field {
                key: NOTE,
                value: FieldValue::Text,
            },
            Field {
                key: SYSTEM,
                value: FieldValue::Choice {
                    options: &SYSTEMS,
                    selected: self.system,
                },
            },
        ];
        if self.system == POLAR {
            out.push(length(RADIUS, self.radius));
            out.push(Field {
                key: ANGLE,
                value: FieldValue::Angle(self.angle),
            });
            out.push(Field {
                key: KEEP,
                value: FieldValue::Bool(self.keep),
            });
        } else {
            out.push(length(H, self.h));
            out.push(length(V, self.v));
        }
        if let Some(r) = self.circle {
            out.push(length(CIRCLE_RADIUS, r));
        }
        out
    }

    fn text(&self, key: &str, lang: Lang) -> String {
        if key != NOTE {
            return String::new();
        }
        match self.reference {
            None => tr(lang, "pc_note_origin").to_owned(),
            Some(_) => tr(lang, "pc_note_point")
                .replacen("{}", &number_text(self.base.x, FIELD_DECIMALS), 1)
                .replacen("{}", &number_text(self.base.y, FIELD_DECIMALS), 1),
        }
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (REFERENCE, FieldValue::Slot { filled, .. }) => {
                self.active = true;
                if filled.is_none() {
                    self.reference = None;
                    self.base = DVec2::ZERO;
                }
            }
            (SYSTEM, FieldValue::Choice { selected, .. }) if selected < SYSTEMS.len() => {
                self.system = selected;
            }
            (H, FieldValue::Length(v)) if v.is_finite() => self.h = v,
            (V, FieldValue::Length(v)) if v.is_finite() => self.v = v,
            (RADIUS, FieldValue::Length(v)) if v.is_finite() => self.radius = v.max(0.0),
            (ANGLE, FieldValue::Angle(v)) if v.is_finite() => self.angle = v,
            (KEEP, FieldValue::Bool(on)) => self.keep = on,
            // A circle has a size: zero or less is not taken.
            (CIRCLE_RADIUS, FieldValue::Length(v)) if v.is_finite() && v > 0.0 => {
                if self.circle.is_some() {
                    self.circle = Some(v);
                }
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let at = match item {
            SelItem::Point { at, .. } => Some(*at),
            // A point element is picked as itself.
            SelItem::Element { sketch, id } if Some(*sketch) == cx.active_sketch => cx
                .doc
                .sketch(*sketch)
                .and_then(|s| s.element(*id))
                .filter(|e| matches!(e.curve, SketchEntity::Point { .. }))
                .map(|_| Ref::start(*id)),
            _ => None,
        };
        if let Some(at) = at {
            self.take(cx, at);
        }
        Flow::Continue
    }

    fn rubber(&self) -> Vec<SketchEntity> {
        let p = self.target();
        match self.circle {
            Some(radius) => vec![
                SketchEntity::Point { p },
                SketchEntity::Circle { center: p, radius },
            ],
            None => vec![SketchEntity::Point { p }],
        }
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let Some(sketch_id) = cx.active_sketch else {
            return Ok(Flow::Finish);
        };
        // The reference may have moved since it was picked.
        if let Some(r) = self.reference {
            match cx.doc.sketch(sketch_id).and_then(|s| s.point(&r)) {
                Some(p) => self.base = p,
                None => {
                    self.reference = None;
                    self.base = DVec2::ZERO;
                }
            }
        }
        let p = self.target();
        let role = match cx.element_mode {
            ElementRole::Axis => ElementRole::Standard,
            role => role,
        };
        cx.doc.checkpoint();
        if let Some(s) = cx.doc.sketch_mut(sketch_id) {
            let (id, at) = match self.circle {
                Some(radius) => {
                    let id = s.add(SketchEntity::Circle { center: p, radius });
                    s.constrain(ConstraintKind::Radius {
                        circle: Ref::curve(id),
                        value: radius,
                    });
                    (id, Ref::center(id))
                }
                None => {
                    let id = s.add(SketchEntity::Point { p });
                    (id, Ref::start(id))
                }
            };
            s.set_role(id, role);
            if self.circle.is_none() {
                self.made = Some((sketch_id, id));
            }
            if self.system == POLAR && self.keep && self.radius > 1.0e-9 {
                keep_polar(s, self.reference, self.base, at, p);
            }
            // H and V dimensions: the distances to the axes, signed by the
            // side the point is on. A value of zero has no dimension (the
            // point lies on the axis).
            if let (Some(reference), CARTESIAN) = (self.reference, self.system) {
                let d = p - self.base;
                for (dir, value) in [
                    (Measure::Horizontal, d.x.abs()),
                    (Measure::Vertical, d.y.abs()),
                ] {
                    if value > 1.0e-9 {
                        let kind = ConstraintKind::DirectedDistance {
                            a: at,
                            b: reference,
                            value,
                            side: 1,
                            dir,
                        };
                        let kind = on_current_branch(s, kind);
                        s.constrain(kind);
                    }
                }
            }
            if self.reference.is_none() && self.system == CARTESIAN {
                for (axis, value) in [(Geom::VAxis, p.x.abs()), (Geom::HAxis, p.y.abs())] {
                    if value > 1.0e-9 {
                        let kind = ConstraintKind::Distance {
                            a: at,
                            b: Ref {
                                geom: axis,
                                part: Part::Curve,
                            },
                            value,
                            side: 1,
                        };
                        let kind = on_current_branch(s, kind);
                        s.constrain(kind);
                    }
                }
            }
        }
        cx.selection.clear();
        Ok(Flow::Finish)
    }
}

/// Holds the point `at` (at `p`) by its distance and direction from `base`:
/// a construction line between them with its length and its angle from H.
fn keep_polar(s: &mut Sketch, reference: Option<Ref>, base: DVec2, at: Ref, p: DVec2) {
    let ray = s.add(SketchEntity::Line { a: base, b: p });
    s.set_role(ray, ElementRole::Construction);
    for (a, b) in [
        (Ref::start(ray), reference.unwrap_or(Ref::ORIGIN)),
        (Ref::end(ray), at),
    ] {
        s.constrain(ConstraintKind::Coincident { a, b });
    }
    let line = Ref::curve(ray);
    let value = base.distance(p);
    s.constrain(ConstraintKind::Length { line, value });
    let mut angle = ConstraintKind::Angle {
        a: Ref::H_AXIS,
        b: line,
        value: 0.0,
    };
    angle.set_value((p - base).to_angle());
    s.constrain(angle);
}

/// Point Definition of an existing point element (double-click it in the
/// Sketcher, as the hole's positioning point): its H and V from the sketch
/// origin, typed. OK moves the point there; the dimensions that already
/// hold it to the axes take the new values, any other constraint that holds
/// it keeps it where it forces it.
pub struct PointEdit {
    sketch: crate::doc::FeatureId,
    id: crate::sketch::ElementId,
    h: f64,
    v: f64,
}

impl PointEdit {
    pub fn new(cx: &Cx, sketch: crate::doc::FeatureId, at: Ref) -> Option<Self> {
        let Geom::Element(id) = at.geom else {
            return None;
        };
        match cx.doc.sketch(sketch)?.element(id)?.curve {
            SketchEntity::Point { p } => Some(PointEdit {
                sketch,
                id,
                h: p.x,
                v: p.y,
            }),
            _ => None,
        }
    }
}

impl Command for PointEdit {
    fn id(&self) -> &'static str {
        "point_edit"
    }

    fn param_target(&self, key: &str) -> Option<crate::params::ParamRef> {
        let v = match key {
            H => false,
            V => true,
            _ => return None,
        };
        let path = crate::params::fields::point_path(self.id, v);
        Some(crate::params::ParamRef::feature(self.sketch, path))
    }

    fn prompt(&self) -> &'static str {
        "prompt_point_edit"
    }

    fn request(&self) -> Request {
        Request {
            dialog: true,
            ..Default::default()
        }
    }

    fn fields(&self) -> Vec<Field> {
        vec![
            Field {
                key: H,
                value: FieldValue::Length(self.h),
            },
            Field {
                key: V,
                value: FieldValue::Length(self.v),
            },
        ]
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (H, FieldValue::Length(v)) if v.is_finite() => self.h = v,
            (V, FieldValue::Length(v)) if v.is_finite() => self.v = v,
            _ => {}
        }
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let p = DVec2::new(self.h, self.v);
        cx.doc.checkpoint();
        let Some(s) = cx.doc.sketch_mut(self.sketch) else {
            return Ok(Flow::Finish);
        };
        let Some(e) = s.elements.iter_mut().find(|e| e.id == self.id) else {
            return Ok(Flow::Finish);
        };
        e.curve = SketchEntity::Point { p };
        // The dimensions to the axes follow the typed position.
        let at = Ref::start(self.id);
        let held: Vec<_> = s
            .constraints
            .iter()
            .filter_map(|c| match &c.kind {
                ConstraintKind::Distance { a, b, .. } if *a == at => {
                    let value = match b.geom {
                        Geom::VAxis => p.x.abs(),
                        Geom::HAxis => p.y.abs(),
                        _ => return None,
                    };
                    Some((c.id, value))
                }
                _ => None,
            })
            .collect();
        for (id, value) in held {
            if let Some(c) = s.constraints.iter_mut().find(|c| c.id == id) {
                c.kind.set_value(value);
            }
        }
        // `side` of those dimensions is read again from where the point is.
        let ids: Vec<_> = s.constraints.iter().map(|c| c.id).collect();
        for id in ids {
            let Some(i) = s.constraints.iter().position(|c| c.id == id) else {
                continue;
            };
            if matches!(s.constraints[i].kind, ConstraintKind::Distance { a, .. } if a == at) {
                let kind = s.constraints[i].kind.clone();
                let kind = on_current_branch(s, kind);
                s.constraints[i].kind = kind;
            }
        }
        cx.selection.clear();
        Ok(Flow::Finish)
    }
}

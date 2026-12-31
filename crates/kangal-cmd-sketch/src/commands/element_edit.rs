// SPDX-License-Identifier: AGPL-3.0-or-later
//! The definition of a drawn line, circle, arc or ellipse (double-click it
//! in the Sketcher): its coordinates and sizes, typed, and whether it is a
//! construction element (docs/design/sketch-options.md).
//!
//! OK puts the element where the values say. The dimensions of the element
//! alone, or between it and the origin or axes, take the new values; any
//! other constraint keeps what it holds, so the solve may move the element
//! on.

use crate::command::{Command, Cx, Field, FieldValue, Flow, Request};
use crate::constrain::{measure, on_current_branch};
use crate::doc::FeatureId;
use crate::sketch::{ElementId, ElementRole, Ref, Sketch, SketchEntity};
use glam::DVec2;

const START_H: &str = "ee_start_h";
const START_V: &str = "ee_start_v";
const END_H: &str = "ee_end_h";
const END_V: &str = "ee_end_v";
const CENTRE_H: &str = "ee_centre_h";
const CENTRE_V: &str = "ee_centre_v";
const LENGTH: &str = "ee_length";
const ANGLE: &str = "ee_angle";
const RADIUS: &str = "ee_radius";
const START_ANGLE: &str = "ee_start_angle";
const END_ANGLE: &str = "ee_end_angle";
const MAJOR: &str = "ee_major";
const MINOR: &str = "ee_minor";
const CONSTRUCTION: &str = "ee_construction";

pub struct ElementEdit {
    sketch: FeatureId,
    id: ElementId,
    curve: SketchEntity,
    infinite: bool,
    role: ElementRole,
}

impl ElementEdit {
    /// The dialog of the element `at` names; `None` for a point, a spline
    /// and an element that follows the 3D geometry.
    pub fn new(cx: &Cx, sketch: FeatureId, at: Ref) -> Option<Self> {
        let s = cx.doc.sketch(sketch)?;
        let e = s.element(at.element()?)?;
        if s.is_linked(e.id)
            || matches!(
                e.curve,
                SketchEntity::Point { .. } | SketchEntity::Spline { .. }
            )
        {
            return None;
        }
        Some(ElementEdit {
            sketch,
            id: e.id,
            curve: e.curve.clone(),
            infinite: e.infinite,
            role: e.role,
        })
    }

    /// The curve with row `key` set to `v`.
    fn with(&self, key: &str, v: f64) -> Option<SketchEntity> {
        let turned = |c: DVec2, p: DVec2, angle: f64| c + DVec2::from_angle(angle) * p.distance(c);
        let mut curve = self.curve.clone();
        match (&mut curve, key) {
            (SketchEntity::Line { a, .. }, START_H) => a.x = v,
            (SketchEntity::Line { a, .. }, START_V) => a.y = v,
            (SketchEntity::Line { b, .. }, END_H) => b.x = v,
            (SketchEntity::Line { b, .. }, END_V) => b.y = v,
            (SketchEntity::Line { a, b }, LENGTH) if v > 0.0 => {
                *b = *a + (*b - *a).normalize_or(DVec2::X) * v;
            }
            (SketchEntity::Line { a, b }, ANGLE) => *b = turned(*a, *b, v),
            (SketchEntity::Circle { center, .. }, CENTRE_H) => center.x = v,
            (SketchEntity::Circle { center, .. }, CENTRE_V) => center.y = v,
            (SketchEntity::Circle { radius, .. }, RADIUS) if v > 0.0 => *radius = v,
            (SketchEntity::Arc { center, start, end }, CENTRE_H | CENTRE_V) => {
                let d = if key == CENTRE_H {
                    DVec2::new(v - center.x, 0.0)
                } else {
                    DVec2::new(0.0, v - center.y)
                };
                for p in [center, start, end] {
                    *p += d;
                }
            }
            (SketchEntity::Arc { center, start, end }, RADIUS) if v > 0.0 => {
                for p in [start, end] {
                    *p = *center + (*p - *center).normalize_or(DVec2::X) * v;
                }
            }
            (SketchEntity::Arc { center, start, .. }, START_ANGLE) => {
                *start = turned(*center, *start, v)
            }
            (SketchEntity::Arc { center, end, .. }, END_ANGLE) => *end = turned(*center, *end, v),
            (
                SketchEntity::Ellipse {
                    center,
                    major,
                    minor,
                    arc,
                },
                _,
            ) => {
                // The ends of an elliptic arc keep their place on it.
                let frame = |c: DVec2, major: DVec2, minor: f64, p: DVec2| {
                    c + major * p.x + major.perp().normalize_or_zero() * minor * p.y
                };
                let own = arc.map(|ends| {
                    ends.map(|p| {
                        let d = p - *center;
                        let l = major.length_squared().max(1.0e-300);
                        DVec2::new(d.dot(*major) / l, d.dot(major.perp()) / l.sqrt() / *minor)
                    })
                });
                match key {
                    CENTRE_H => center.x = v,
                    CENTRE_V => center.y = v,
                    MAJOR if v > 0.0 => *major = major.normalize_or(DVec2::X) * v,
                    MINOR if v > 0.0 => *minor = v,
                    ANGLE => *major = DVec2::from_angle(v) * major.length(),
                    _ => return None,
                }
                *arc = own.map(|ends| ends.map(|p| frame(*center, *major, *minor, p)));
            }
            _ => return None,
        }
        (!crate::constrain::is_degenerate(&curve)).then_some(curve)
    }
}

/// The dimensions that measure element `id` alone, or from the origin and
/// the axes, take the value it has now.
pub(super) fn dimensions_follow(s: &mut Sketch, id: ElementId) {
    for i in 0..s.constraints.len() {
        let c = &s.constraints[i];
        let own = |r: &Ref| r.element().is_none_or(|e| e == id);
        if c.kind.value().is_none() || !c.kind.refs().iter().all(own) {
            continue;
        }
        let mut kind = on_current_branch(s, c.kind.clone());
        if let Some(v) = measure(s, &kind) {
            // An angle keeps its value within a turn, its sense by its lines.
            kind.set_value(v);
            s.constraints[i].kind = kind;
        }
    }
}

impl Command for ElementEdit {
    fn id(&self) -> &'static str {
        "element_edit"
    }

    fn prompt(&self) -> &'static str {
        "prompt_element_edit"
    }

    fn request(&self) -> Request {
        Request {
            dialog: true,
            ..Default::default()
        }
    }

    fn fields(&self) -> Vec<Field> {
        let length = |key, v| Field {
            key,
            value: FieldValue::Length(v),
        };
        let angle = |key, d: DVec2| Field {
            key,
            value: FieldValue::Angle(d.y.atan2(d.x)),
        };
        let mut rows = match &self.curve {
            SketchEntity::Line { a, b } => {
                let mut rows = vec![
                    length(START_H, a.x),
                    length(START_V, a.y),
                    length(END_H, b.x),
                    length(END_V, b.y),
                    length(LENGTH, a.distance(*b)),
                    angle(ANGLE, *b - *a),
                ];
                if self.infinite {
                    // It has a place and a direction, no ends.
                    rows.retain(|r| matches!(r.key, START_H | START_V | ANGLE));
                }
                rows
            }
            SketchEntity::Circle { center, radius } => vec![
                length(CENTRE_H, center.x),
                length(CENTRE_V, center.y),
                length(RADIUS, *radius),
            ],
            SketchEntity::Arc { center, start, end } => vec![
                length(CENTRE_H, center.x),
                length(CENTRE_V, center.y),
                length(RADIUS, start.distance(*center)),
                angle(START_ANGLE, *start - *center),
                angle(END_ANGLE, *end - *center),
            ],
            SketchEntity::Ellipse {
                center,
                major,
                minor,
                ..
            } => vec![
                length(CENTRE_H, center.x),
                length(CENTRE_V, center.y),
                length(MAJOR, major.length()),
                length(MINOR, *minor),
                angle(ANGLE, *major),
            ],
            _ => Vec::new(),
        };
        // The sketch's axis keeps its role.
        if self.role != ElementRole::Axis {
            rows.push(Field {
                key: CONSTRUCTION,
                value: FieldValue::Bool(self.role == ElementRole::Construction),
            });
        }
        rows
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match value {
            FieldValue::Bool(on) if key == CONSTRUCTION && self.role != ElementRole::Axis => {
                self.role = if on {
                    ElementRole::Construction
                } else {
                    ElementRole::Standard
                };
            }
            FieldValue::Length(v) | FieldValue::Angle(v) if v.is_finite() => {
                if let Some(curve) = self.with(key, v) {
                    self.curve = curve;
                }
            }
            _ => {}
        }
    }

    fn rubber(&self) -> Vec<SketchEntity> {
        vec![self.curve.clone()]
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.checkpoint();
        let Some(s) = cx.doc.sketch_mut(self.sketch) else {
            return Ok(Flow::Finish);
        };
        let Some(e) = s.elements.iter_mut().find(|e| e.id == self.id) else {
            return Ok(Flow::Finish);
        };
        let moved = e.curve != self.curve;
        e.curve = self.curve.clone();
        e.role = self.role;
        if moved {
            dimensions_follow(s, self.id);
            crate::constrain::settle_holding(s, self.id);
        }
        cx.selection.clear();
        Ok(Flow::Finish)
    }
}

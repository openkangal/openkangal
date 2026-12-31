// SPDX-License-Identifier: AGPL-3.0-or-later
//! New Part at a Place (`asm_new_part_at`, docs/design/component-state.md):
//! an empty part whose origin is where the user clicks, on a flat face with
//! its z out of the face. New Part stays the short way, at the origin.

use super::asm_pick::{choose, slot, Chosen};
use crate::asm_constraint::Element;
use crate::asm_place::frame_on;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Overlay, Request, SelFilter, SelItem};
use crate::naming::SubRef;
use glam::{DMat3, DVec3};
use kangal_kernel::transform::Transform;

const AXES: [&str; 3] = ["f_asm_at_x", "f_asm_at_y", "f_asm_at_z"];
/// How long the axes are drawn, mm.
const AXIS: f64 = 20.0;

#[derive(Default)]
pub struct NewPartAt {
    element: Option<Chosen>,
    at: DVec3,
    /// The axes of the face, as columns.
    axes: DMat3,
    /// About its own z.
    turn: f64,
    refused: Option<&'static str>,
}

impl NewPartAt {
    pub fn new() -> Self {
        NewPartAt {
            axes: DMat3::IDENTITY,
            ..Self::default()
        }
    }

    fn take(&mut self, cx: &Cx, item: &SelItem) -> Result<(), &'static str> {
        let (chosen, _) = choose(cx, item)?;
        self.axes = DMat3::IDENTITY;
        self.at = match chosen.element.ok_or("err_asm_pick_element")? {
            Element::Point(p) => p,
            Element::Line { origin, .. }
            | Element::Cylinder { origin, .. }
            | Element::Cone { tip: origin, .. } => origin,
            Element::Frame { origin, x, z } => {
                self.axes = DMat3::from_cols(x, z.cross(x), z);
                origin
            }
            Element::Sphere { center, .. } => center,
            Element::Plane { origin, normal } => match face_frame(cx, item) {
                Some(t) => {
                    self.axes = t.rot;
                    t.translation
                }
                None => {
                    let z = normal.normalize_or(DVec3::Z);
                    let x = z.any_orthonormal_vector();
                    self.axes = DMat3::from_cols(x, z.cross(x), z);
                    origin
                }
            },
        };
        self.element = Some(chosen);
        Ok(())
    }

    fn frame(&self) -> Option<Transform> {
        let turned = self.axes * DMat3::from_rotation_z(self.turn);
        Transform::from_parts(turned, self.at)
    }
}

/// The frame of the flat face `item` is, where it was clicked.
fn face_frame(cx: &Cx, item: &SelItem) -> Option<Transform> {
    let SelItem::Sub { feature, name } = item else {
        return None;
    };
    let shape = cx.build.shapes.iter().find(|s| s.feature == *feature)?;
    let Ok(SubRef::Face(face)) = shape.resolve(name) else {
        return None;
    };
    frame_on(&shape.solid, face, cx.pick_at)
}

impl Command for NewPartAt {
    fn id(&self) -> &'static str {
        "asm_new_part_at"
    }

    fn prompt(&self) -> &'static str {
        "prompt_asm_new_part_at"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::AsmElement),
            point: false,
            dialog: true,
        }
    }

    fn held(&self) -> Vec<SelItem> {
        self.element.iter().map(|e| e.item.clone()).collect()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.product().ok_or("err_asm_not_product")?;
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let mut out = vec![row("f_asm_at_element", slot(self.element.as_ref(), true))];
        let place = AXES.into_iter().zip(self.at.to_array());
        out.extend(place.map(|(key, v)| row(key, FieldValue::Length(v))));
        out.push(row("f_asm_at_turn", FieldValue::Angle(self.turn)));
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_asm_at_element", FieldValue::Slot { filled: None, .. }) => {
                self.element = None;
                self.axes = DMat3::IDENTITY;
            }
            ("f_asm_at_turn", FieldValue::Angle(a)) if a.is_finite() => self.turn = a,
            (_, FieldValue::Length(v)) if v.is_finite() => {
                // Typed beside a face: its axes stay.
                if let Some(k) = AXES.iter().position(|a| *a == key) {
                    self.at[k] = v;
                }
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        self.refused = self.take(cx, item).err();
        Flow::Continue
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn overlay(&self) -> Overlay {
        let axis = |v: DVec3| [self.at, self.at + v * AXIS];
        Overlay {
            points: vec![self.at],
            curves: match self.frame() {
                Some(t) => [DVec3::X, DVec3::Y, DVec3::Z]
                    .map(|v| axis(t.vector(v)))
                    .into(),
                None => Vec::new(),
            },
            ..Overlay::default()
        }
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.constraints.new_part = Some(self.frame().ok_or("err_asm_pick_element")?);
        Ok(Flow::Finish)
    }
}

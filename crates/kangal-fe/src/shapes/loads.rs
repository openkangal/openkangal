// SPDX-License-Identifier: AGPL-3.0-or-later
//! The forces at the nodes of an element from a load on one of its faces.

use crate::element::FaceValue;
use kangal_field::solid::Solid;
use kangal_field::vec3::{add, norm, V3};

/// The force at each node of the element, in their order, from `value` on face
/// `face` (numbered as in [`kangal_field::ElementType::faces`]). `None` when
/// there is no such face.
pub fn face_forces(solid: &Solid, face: usize, value: FaceValue) -> Option<Vec<V3>> {
    if face >= solid.ty.faces().len() {
        return None;
    }
    let mut out = vec![[0.0; 3]; solid.count()];
    for p in solid.face_points(face) {
        let force = match value {
            FaceValue::Traction(t) => t.map(|t| t * norm(p.area)),
            FaceValue::Pressure(q) => p.area.map(|a| -q * a),
        };
        for (out, n) in out.iter_mut().zip(p.n) {
            add(out, n, force);
        }
    }
    Some(out)
}

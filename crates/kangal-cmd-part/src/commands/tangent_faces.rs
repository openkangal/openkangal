// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Add tangent faces button of the dialogs that take faces (Shell,
//! Thickness, Remove Face, Replace Face): the faces that run smoothly on
//! from those in the box come into it too, so that a rounded wall or a hole
//! of two halves takes one click. Remove Face also spreads its faces over
//! their neighbours, up to the faces to keep.

use crate::body::Body;
use crate::command::{Field, FieldValue};
use crate::naming::{FaceName, SubName, SubRef};
use kangal_kernel::draft::tangent_closure;

/// The key of the button's row.
pub const KEY: &str = "f_tangent_faces";

/// The button, while there is a face to go on from.
pub fn row(faces: usize) -> Option<Field> {
    (faces > 0).then_some(Field {
        key: KEY,
        value: FieldValue::Button { enabled: true },
    })
}

/// The name of face `f`, to be kept: with what it is now.
fn name(body: &Body, f: usize) -> Option<FaceName> {
    match body.named().name_of(SubRef::Face(f)) {
        SubName::Face(name) => Some(name),
        _ => None,
    }
}

/// The faces of `body` joined to `faces` across smooth edges, on past each
/// other, without those in `taken` (what the dialog's other boxes hold).
pub fn more(body: Option<&Body>, faces: &[FaceName], taken: &[FaceName]) -> Vec<FaceName> {
    let Some(body) = body else {
        return Vec::new();
    };
    let ids = |names: &[FaceName]| {
        let found = names.iter().filter_map(|n| body.resolve_face(n).ok());
        found.collect::<Vec<_>>()
    };
    let (seeds, stop) = (ids(faces), ids(taken));
    tangent_closure(&body.solid, &seeds, &stop)
        .into_iter()
        .filter(|f| !seeds.contains(f))
        .filter_map(|f| name(body, f))
        .collect()
}

/// The faces of `body` reached from `faces` over any edge without entering
/// `keep`: a whole boss from its top, when the face it stands on is kept.
/// `None` where `keep` does not close them in (everything else is reached).
pub fn up_to(body: &Body, faces: &[FaceName], keep: &[FaceName]) -> Option<Vec<FaceName>> {
    let ids = |names: &[FaceName]| -> Vec<usize> {
        let found = names.iter().filter_map(|n| body.resolve_face(n).ok());
        found.collect()
    };
    let (mut reached, keep) = (ids(faces), ids(keep));
    let picked = reached.clone();
    let mut at = 0;
    while at < reached.len() {
        let f = reached[at];
        at += 1;
        for ce in body.solid.faces[f].loops.iter().flatten() {
            for g in body.solid.edge_faces(ce.edge) {
                if !reached.contains(&g) && !keep.contains(&g) {
                    reached.push(g);
                }
            }
        }
    }
    let others = (0..body.solid.faces.len()).filter(|f| !keep.contains(f));
    if reached.len() >= others.count() {
        return None;
    }
    let new = reached.into_iter().filter(|f| !picked.contains(f));
    Some(new.filter_map(|f| name(body, f)).collect())
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which faces of a body the colours of single faces belong to
//! (docs/design/graphic-properties.md, "The faces a colour belongs to"). A
//! face that only a number tells apart is found by what it was when it was
//! painted, as every pick is (docs/design/naming.md).

use crate::body::{resolve_named, Named};
use crate::doc::FeatureId;
use crate::graphics::{FaceGraphics, FaceLook, Graphics, GraphicsTable};
use crate::naming::{FaceName, SubName, SubRef};
use std::collections::HashMap;

impl GraphicsTable {
    /// The own graphics of every face of `named`; empty for one without.
    pub fn painted(&self, named: &Named) -> Vec<Graphics> {
        let mut out = vec![None; named.faces.len()];
        if self.faces.is_empty() {
            return vec![Graphics::default(); out.len()];
        }
        let mut whole: HashMap<FaceName, Graphics> = HashMap::new();
        let numbers: HashMap<FaceName, usize> =
            (named.faces.iter().enumerate().map(|(f, n)| (*n, f))).collect();
        for e in &self.faces {
            if let Some(f) = found(named, &numbers, &e.face) {
                out[f].get_or_insert(e.graphics);
            }
            if is_whole(&e.face) {
                whole.insert(e.face, e.graphics);
            }
        }
        // A face painted whole keeps its colour on all pieces of it.
        let of_whole = |n: &FaceName| whole.get(&n.whole()).copied();
        let faces = named.faces.iter().zip(out);
        faces
            .map(|(n, own)| own.or_else(|| of_whole(n)).unwrap_or_default())
            .collect()
    }

    /// The look of every face of the body `body`, which `named` is.
    pub fn looks(&self, body: FeatureId, named: &Named) -> Vec<FaceLook> {
        let own = self.painted(named);
        let faces = named.faces.iter().zip(own);
        faces
            .map(|(n, own)| self.look_over(own, body, n.feature))
            .collect()
    }

    /// The table with the faces of `shapes` under the names they have now. A
    /// colour whose face is lost stays as it is, unless another face has its
    /// number.
    pub fn renewed<'a>(&self, shapes: impl Iterator<Item = Named<'a>> + Clone) -> GraphicsTable {
        let mut out = GraphicsTable {
            features: self.features.clone(),
            faces: Vec::new(),
        };
        for e in &self.faces {
            let now = shapes.clone().map(|named| names_now(&named, &e.face));
            let mut now = now.filter(|n| !n.is_empty());
            let is_taken = || shapes.clone().any(|n| n.faces.contains(&e.face));
            let names = match now.next() {
                Some(names) => names,
                None if e.face.seen.is_none() || !is_taken() => vec![e.face],
                None => continue,
            };
            for face in names {
                if !out.faces.iter().any(|o| o.face == face) {
                    let graphics = e.graphics;
                    out.faces.push(FaceGraphics { face, graphics });
                }
            }
        }
        out.faces.sort_by_key(|e| e.face);
        out
    }
}

/// The names of what was painted as `face`: of all pieces of a whole one.
fn names_now(named: &Named, face: &FaceName) -> Vec<FaceName> {
    let faces: Vec<usize> = match is_whole(face) {
        true => (0..named.faces.len())
            .filter(|&f| named.faces[f].whole() == face.whole())
            .collect(),
        false => numbered(named, face).into_iter().collect(),
    };
    let names = faces.into_iter().map(|f| named.name_of(SubRef::Face(f)));
    names
        .filter_map(|n| match n {
            SubName::Face(face) => Some(face),
            _ => None,
        })
        .collect()
}

/// Was `face` painted as a whole one? One that does not say was.
fn is_whole(face: &FaceName) -> bool {
    let whole = face.seen.is_none_or(|s| s.of == 1);
    whole && face.piece == 0 && !face.is_only_numbered()
}

fn found(named: &Named, numbers: &HashMap<FaceName, usize>, face: &FaceName) -> Option<usize> {
    match face.seen {
        Some(_) => numbered(named, face),
        None => numbers.get(face).copied(),
    }
}

/// The face that `face` says it was; not one it was merged into.
fn numbered(named: &Named, face: &FaceName) -> Option<usize> {
    let is_here = named.faces.iter().any(|n| n.is_kin(face));
    let sub = is_here.then(|| resolve_named(named, &SubName::Face(*face), None));
    match sub {
        Some(Ok(SubRef::Face(f))) if named.faces[f].is_kin(face) => Some(f),
        _ => None,
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! The faces a group takes besides the picked ones
//! (docs/design/analysis-bodies.md, "Groups"): of the same size, of the
//! same radius, or the copies a pattern made, on the bodies of the picked
//! faces.

use crate::analysis::{FillRule, Support};
use crate::analysis_bodies::face_of_source;
use crate::analysis_source::Source;
use crate::build::Shape;
use crate::i18n::Lang;
use kangal_kernel::surface::Surface;

/// Lengths and areas that differ by less than this part are the same.
const SAME: f64 = 1e-4;

fn close(a: f64, b: f64) -> bool {
    (a - b).abs() <= SAME * a.abs().max(b.abs())
}

/// The faces `rule` finds for `picked`, without these.
pub fn fill(source: &Source, lang: Lang, picked: &[Support], rule: FillRule) -> Vec<Support> {
    let mut out: Vec<Support> = Vec::new();
    for s in picked {
        let Some((solid, face)) = face_of_source(source, s) else {
            continue;
        };
        let alike = (0..solid.solid.faces.len()).filter(|&f| {
            f != face
                && match rule {
                    // What a rule finds: analysis_rules/.
                    FillRule::Picked | FillRule::Asked => false,
                    FillRule::SameSize => same_size(solid, face, f),
                    FillRule::SameRadius => same_radius(solid, face, f),
                    FillRule::Pattern => same_origin(solid, face, f),
                }
        });
        for found in alike.filter_map(|f| source.support_on(lang, solid, f)) {
            if !picked.iter().chain(&out).any(|o| o.is_same(&found)) {
                out.push(found);
            }
        }
    }
    out
}

pub(crate) fn area(solid: &Shape, face: usize) -> f64 {
    let own = solid.mesh.tris.iter().filter(|t| t.face as usize == face);
    own.map(|t| (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).length() / 2.0)
        .sum()
}

fn same_size(solid: &Shape, a: usize, b: usize) -> bool {
    let faces = &solid.solid.faces;
    let kinds = [&faces[a].surface, &faces[b].surface].map(std::mem::discriminant);
    let round = radius(solid, a).is_none() || same_radius(solid, a, b);
    kinds[0] == kinds[1] && round && close(area(solid, a), area(solid, b))
}

/// The radius of a cylinder, below zero for a hole.
pub(crate) fn radius(solid: &Shape, face: usize) -> Option<f64> {
    let Surface::Cylinder(c) = &solid.solid.faces[face].surface else {
        return None;
    };
    let t = solid.mesh.tris.iter().find(|t| t.face as usize == face)?;
    let out = t.p[0] - c.frame.origin;
    let out = out - c.frame.z * out.dot(c.frame.z);
    Some(c.radius * out.dot(t.normal).signum())
}

fn same_radius(solid: &Shape, a: usize, b: usize) -> bool {
    match (radius(solid, a), radius(solid, b)) {
        (Some(a), Some(b)) => close(a, b),
        _ => false,
    }
}

/// Are they the same face of copies of one feature?
fn same_origin(solid: &Shape, a: usize, b: usize) -> bool {
    let origin = |f: usize| {
        let name = &solid.faces[f];
        let of = name.instance.map_or(name.feature, |i| i.of);
        (of, name.role, name.element)
    };
    origin(a) == origin(b)
}

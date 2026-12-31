// SPDX-License-Identifier: AGPL-3.0-or-later
//! One element size for all designs (docs/design/parameter-study.md, "One
//! mesh for all designs"). Where the analysis leaves the size to the program,
//! it follows the longest side of the part: a longer design would have a
//! coarser mesh, and its results would differ by that too. The sizes of the
//! design the bench was made for are kept for every other one.

use crate::analysis::{Analysis, DesignSize, MeshPart, Study};
use crate::analysis_bodies::{is_structure, mesh_of_body};
use crate::analysis_case::size_of;
use crate::analysis_source::Source;

/// The sizes the program proposes for the meshes of `a`, an analysis of
/// `source`, that have none of their own.
pub(crate) fn proposed(a: &Analysis, source: &Source) -> Vec<DesignSize> {
    if !is_structure(a) {
        let open = a.meshes.iter().filter(|m| m.size.is_none());
        let size = |m: &MeshPart| {
            let size = size_of(m, source.solid(m.body)?);
            Some(DesignSize { of: m.id, size })
        };
        return open.filter_map(size).collect();
    }
    let mut out = Vec::new();
    for b in a.bodies.iter().filter(|b| b.on) {
        let Some(solid) = source.solid(Some(b.shown())) else {
            continue;
        };
        let meshes = a.studies.iter().map(|s| mesh_of_body(a, s, b));
        let sizes: Vec<Option<f64>> = meshes
            .map(|m| m.size.is_none().then(|| size_of(&m, solid)))
            .collect();
        // One size stands for the body in all studies. Where their meshes ask
        // for different ones the program goes on choosing.
        if let Some(Some(size)) = sizes.first().copied() {
            if sizes.iter().all(|s| *s == Some(size)) {
                out.push(DesignSize { of: b.id, size });
            }
        }
    }
    out
}

/// Gives the meshes and bodies of `a` those of `sizes` that still have none.
pub(crate) fn hold(a: &mut Analysis, sizes: &[DesignSize]) {
    for s in sizes {
        if let Some(m) = a.meshes.iter_mut().find(|m| m.id == s.of) {
            m.size = m.size.or(Some(s.size));
            continue;
        }
        // A size given to its mesh meanwhile, as a value that is varied,
        // counts for the body too.
        let Some(b) = a.body(s.of) else { continue };
        let is_open = |study: &Study| mesh_of_body(a, study, b).size.is_none();
        if a.studies.iter().all(is_open) {
            if let Some(b) = a.body_mut(s.of) {
                b.size = Some(s.size);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn only_what_has_no_size_gets_one() {
        let mut a = Analysis::with_static_case();
        let of = a.meshes[0].id;
        hold(&mut a, &[DesignSize { of, size: 3.0 }]);
        assert_eq!(a.meshes[0].size, Some(3.0));
        hold(&mut a, &[DesignSize { of, size: 5.0 }]);
        assert_eq!(a.meshes[0].size, Some(3.0));
    }

    #[test]
    fn a_body_has_the_size_until_its_mesh_has_one() {
        let mut a = Analysis::with_static_case();
        let body = crate::doc::FeatureId(3);
        let of = a.add_body("Body.1".into(), Vec::new(), body);
        let size = [DesignSize { of, size: 3.0 }];
        let mut own = a.clone();
        hold(&mut own, &size);
        assert_eq!(own.bodies[0].size, Some(3.0));
        a.meshes[0].size = Some(7.0);
        hold(&mut a, &size);
        assert_eq!(a.bodies[0].size, None);
    }
}

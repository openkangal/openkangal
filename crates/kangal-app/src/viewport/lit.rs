// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the shown solids are drawn and lit with.

use super::*;
use kangal_core::kernel::shading::{crease_normals, shading_normals};
use std::collections::HashMap;

/// How many triangles are lit anew in one picture; the first body always is.
///
/// Decision: a change of what is shown (stripes, curves on faces, another
/// accuracy) goes from body to body over some pictures, each short. For a jet
/// engine all of it at once stopped the window for twenty seconds.
pub(super) const AT_ONCE: usize = 50_000;
/// To put a mesh that is lit already in its place is this many times less
/// work than to light it.
const PLACED: usize = 4;

/// What the shown `solids` are drawn and lit with, in their order: that of
/// `kept` where shape and mesh are still the same, the others made afresh, of
/// about `most` triangles (`None`: of all). What is left over keeps the look
/// it had, or stands as a block; whether all is done.
pub(super) fn vertex_normals(
    session: &Session,
    solids: &[&Built],
    kept: &[LitShape],
    finers: &finer::Finers,
    most: Option<usize>,
) -> (Vec<LitShape>, bool) {
    let exact = session.cx.display.zebra;
    let count = session.cx.render_style().isos;
    let outlined = outlines_round_faces(session);
    let same = |a: &Option<Arc<finer::Finer>>, b: &Option<Arc<finer::Finer>>| match (a, b) {
        (Some(a), Some(b)) => Arc::ptr_eq(a, b),
        (None, None) => true,
        _ => false,
    };
    let kept: HashMap<FeatureId, &LitShape> = kept.iter().map(|k| (k.shape.feature, k)).collect();
    let (mut spent, mut done) = (0usize, true);
    let lit = (solids.iter())
        .map(|&shape| {
            let finer = finers.of_shape(shape);
            let boxed = finers.awaits(shape);
            let before = kept.get(&shape.feature).copied();
            let before = before.filter(|k| Built::ptr_eq(&k.shape, shape));
            let old = before.filter(|k| k.boxed == boxed && same(&k.finer, &finer));
            let ready = old.is_some_and(|k| {
                k.exact == exact && k.isos.0 == count && (k.bends.is_some() || !outlined)
            });
            // The normals of a mesh for the screen were made with it.
            let lit_with_it =
                finer.is_some() && (!exact || shape.is_mesh()) && count == 0 && !outlined;
            if !(ready || boxed) {
                let work = finer
                    .as_ref()
                    .map_or(shape.mesh.count(), |f| f.mesh.tris.len());
                let work = if lit_with_it { work / PLACED } else { work };
                if spent > 0 && most.is_some_and(|most| spent + work > most) {
                    done = false;
                    return before.map_or_else(|| LitShape::a_block(shape), LitShape::clone);
                }
                spent += work.max(1);
            }
            let placed = match (old, &finer) {
                (Some(old), _) => old.placed.clone(),
                (None, Some(finer)) => {
                    let (_, at) = shape.base();
                    Some(Arc::new(finer::Placement::new(finer, at)))
                }
                (None, None) if boxed => Some(Arc::new(block::block(shape))),
                (None, None) => None,
            };
            let mesh: &Mesh = match &placed {
                Some(placed) => placed.mesh(),
                None => &shape.mesh,
            };
            let normals = (old.filter(|k| k.exact == exact)).map(|k| k.normals.clone());
            let normals = normals.unwrap_or_else(|| match &placed {
                Some(placed) if boxed || shape.is_mesh() => placed.normals().clone(),
                _ if shape.is_mesh() => {
                    let tris: Vec<[DVec3; 3]> = mesh.tris.iter().map(|t| t.p).collect();
                    Arc::new(crease_normals(&tris))
                }
                _ if exact => Arc::new(kangal_core::kernel::tess::exact_vertex_normals(
                    &shape.solid,
                    mesh,
                )),
                Some(placed) => placed.normals().clone(),
                None => Arc::new(shading_normals(&shape.solid, mesh)),
            });
            let isos = (old.filter(|k| k.isos.0 == count)).map(|k| k.isos.clone());
            let isos = isos.unwrap_or_else(|| {
                let lines = match count {
                    _ if boxed => Vec::new(),
                    0 => Vec::new(),
                    n => isos::isos(shape, mesh, n),
                };
                (count, Arc::new(lines))
            });
            let bends = old.and_then(|k| k.bends.clone());
            let bends = bends.or_else(|| {
                let none = || Arc::new(Vec::new());
                let found = || Arc::new(contour::bends(mesh));
                outlined.then(|| if boxed { none() } else { found() })
            });
            LitShape {
                bends,
                shape: shape.clone(),
                boxed,
                exact,
                isos,
                normals,
                finer,
                placed,
            }
        })
        .collect();
    (lit, done)
}

impl LitShape {
    /// `shape` as a block, until it is its turn.
    fn a_block(shape: &Built) -> LitShape {
        let block = block::block(shape);
        LitShape {
            shape: shape.clone(),
            exact: false,
            finer: None,
            normals: block.normals().clone(),
            placed: Some(Arc::new(block)),
            boxed: true,
            isos: (0, Arc::default()),
            bends: None,
        }
    }

    /// The triangles it is drawn with.
    pub(super) fn mesh(&self) -> &Mesh {
        match &self.placed {
            Some(placed) => placed.mesh(),
            None => &self.shape.mesh,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::finer::tests::{copies, ring};
    use super::*;

    /// Stripes over fifty rings: in no picture more is lit anew than said,
    /// each picture takes some, and in the end all are.
    #[test]
    fn a_change_goes_from_body_to_body() {
        let mut s = ring();
        copies(&mut s, 50);
        let finers = finer::Finers::default();
        let one = s.cx.build.shapes[0].mesh.count();
        let shapes = s.cx.build.shapes.clone();
        let solids: Vec<&Built> = shapes.iter().collect();
        let (all, done) = vertex_normals(&s, &solids, &[], &finers, None);
        assert!(done && all.iter().all(|k| !k.boxed && !k.exact));
        s.cx.display.zebra = true;
        let (mut kept, mut pictures) = (all, 0);
        loop {
            let before = kept.iter().filter(|k| k.exact).count();
            let (now, done) = vertex_normals(&s, &solids, &kept, &finers, Some(10 * one));
            let after = now.iter().filter(|k| k.exact).count();
            assert!((1..=10).contains(&(after - before)));
            assert!(now.iter().all(|k| !k.boxed), "nothing goes from sight");
            kept = now;
            pictures += 1;
            if done {
                break;
            }
        }
        assert_eq!(pictures, 5);
        assert!(kept.iter().all(|k| k.exact));
        // What was never shown comes as blocks first.
        let (first, done) = vertex_normals(&s, &solids, &[], &finers, Some(1));
        assert!(!done && !first[0].boxed && first[1].boxed);
        assert!(!first[1].mesh().tris.is_empty());
    }
}

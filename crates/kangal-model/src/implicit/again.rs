// SPDX-License-Identifier: AGPL-3.0-or-later
//! The expression of a texture result whose mesh is known already
//! (docs/design/kept-geometry.md, "Textures").

use super::*;

/// The expression of the feature `f`, its leaves bound to the part as it is
/// built so far. `None` when it has none, or it cannot be made any more.
pub fn again(
    doc: &Document,
    out: &Build,
    f: &crate::doc::Feature,
    body: &dyn Fn(FeatureId) -> Option<Arc<Body>>,
) -> Option<(Graph, NodeId, Vec<LeafSource>)> {
    match &f.kind {
        FeatureKind::Implicit(x) => {
            let (graph, root, _, sources) = expression_sourced(doc, out, x, body).ok()?;
            Some((graph, root, sources))
        }
        FeatureKind::MeshConversion(x) => {
            let of = made_of(out, x.source?).filter(|m| !m.unbound)?;
            Some((of.graph.clone(), of.root, of.sources.clone()))
        }
        FeatureKind::Artisan(a) => {
            let ready = crate::artisan::ready_in(doc, out, body, a);
            let results = ready.run(doc, f.id, a);
            let e = crate::artisan_texture::expression(f.id, &results).ok()?;
            Some((e.graph, e.root, e.sources))
        }
        kind => crate::texture_ops::expression(doc, out, kind, f.id),
    }
}

/// What a reader of the expression is told that is not there yet; the update
/// makes it and asks again (build/bound.rs).
pub(crate) const UNBOUND: &str = "the expression of this texture is not made yet";

impl Made {
    /// Refuses a result whose expression was left out of the file.
    pub(crate) fn whole(&self) -> Result<(), Failure> {
        match self.unbound {
            true => Err("err_gt_unbound".into()),
            false => Ok(()),
        }
    }
}

/// A result without its expression; a box stands for it.
pub(crate) fn stand_in(bounds: (DVec3, DVec3)) -> Option<(Graph, NodeId)> {
    let mut graph = Graph::new();
    let far = bounds.1.max(bounds.0 + DVec3::splat(1e-6));
    let root = graph.cuboid_between(bounds.0, far).ok()?;
    Some((graph, root))
}

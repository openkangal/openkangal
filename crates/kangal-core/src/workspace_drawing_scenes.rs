// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the views of a drawing need of a product beyond its solids
//! (docs/design/drawing-parts.md): where its components stand in its named
//! views, and the ribs of its parts.

use super::Workspace;
use crate::asm_constraint::Member;
use crate::doc::FeatureKind;
use crate::named_views::{Arrangement, NamedView};
use crate::product::{self, component_of, ComponentId, Placement, Product};
use crate::session::Session;
use crate::view_cast::{KeptScene, RibPlate};
use glam::DVec3;
use kangal_kernel::brep::Solid;
use kangal_kernel::measure::face_area_if_exact;
use kangal_kernel::surface::Surface;
use kangal_kernel::transform::Transform;

/// The component of `p` itself that `id` is or is in, and those above it.
fn chain(p: &Product, id: ComponentId) -> Vec<ComponentId> {
    let mut own = id;
    while let Some((holder, _)) = crate::asm_flexible::inner_of(own) {
        own = holder;
    }
    let mut out = vec![own];
    while let Some(parent) = p.parent_of(out[out.len() - 1]) {
        out.push(parent);
    }
    out
}

/// Where the innermost component of `chain` stands, each at its `place`.
fn world(
    chain: &[ComponentId],
    place: impl Fn(ComponentId) -> Option<Placement>,
) -> Option<Transform> {
    let mut t = Transform::identity();
    for id in chain {
        t = t.then(&place(*id)?.transform()?);
    }
    Some(t)
}

fn scene_of(s: &Session, p: &Product, name: &str, kept: &Arrangement) -> KeptScene {
    let now = |id| p.component(id).map(|c| c.placement);
    let then = |id| {
        let at = kept.places.iter().find(|m| m.component == id);
        at.map(|m| m.at).or_else(|| now(id))
    };
    let shapes = s.cx.build.shapes.iter();
    let of = shapes.map(|shape| {
        let chain = chain(p, component_of(shape.feature));
        let (a, b) = (world(&chain, now), world(&chain, then));
        let still = chain.iter().all(|id| now(*id) == then(*id));
        let moved = match (still, a, b) {
            (false, Some(a), Some(b)) => a.inverse().then(&b),
            _ => Transform::identity(),
        };
        (moved, chain.iter().any(|id| kept.hidden.contains(id)))
    });
    let (moves, hidden) = of.unzip();
    KeptScene {
        name: name.to_owned(),
        moves,
        hidden,
        print: crate::drawing::fingerprint(&format!("{kept:?}")),
    }
}

/// The direction across the largest pair of faces of `tool` that lie opposite
/// each other.
fn across(tool: &Solid) -> Option<DVec3> {
    let flat: Vec<(DVec3, f64)> = (tool.faces.iter().enumerate())
        .filter_map(|(k, f)| match &f.surface {
            Surface::Plane(pl) => Some((pl.normal(), face_area_if_exact(tool, k)?.area.abs())),
            _ => None,
        })
        .collect();
    let mut best: Option<(f64, DVec3)> = None;
    for (i, (n, a)) in flat.iter().enumerate() {
        for (m, b) in &flat[i + 1..] {
            let both = a.min(*b);
            if n.dot(*m).abs() > 1.0 - 1e-9 && best.is_none_or(|x| both > x.0) {
                best = Some((both, *n));
            }
        }
    }
    best.map(|b| b.1)
}

/// The stiffeners of a part, as this program made them now: a part shown as
/// it was saved has none.
fn ribs_of(s: &Session) -> Vec<RibPlate> {
    let is_rib = |id| {
        let kind = s.cx.doc.feature(id).map(|f| &f.kind);
        matches!(kind, Some(FeatureKind::Stiffener(_)))
    };
    let tools = s.cx.build.tools.iter().filter(|(id, _)| is_rib(*id));
    let plate = |tool: &Solid| {
        Some(RibPlate {
            across: across(tool)?,
            tool: tool.clone(),
        })
    };
    tools.filter_map(|(_, body)| plate(&body.solid)).collect()
}

impl Workspace {
    /// The named views of document `j` that keep where its components are.
    pub(super) fn scenes_of(&self, j: usize) -> Vec<KeptScene> {
        let s = &self.docs[j].session;
        let Some(p) = s.cx.doc.product() else {
            return Vec::new();
        };
        let of = |v: &NamedView| Some(scene_of(s, p, &v.name, v.arrangement.as_ref()?));
        s.cx.doc.state.views.iter().filter_map(of).collect()
    }

    /// The ribs of document `j` placed by `at`: a part's own, a product's of
    /// every part instance below it.
    pub(super) fn ribs_of_document(&self, j: usize, at: &Transform, depth: usize) -> Vec<RibPlate> {
        let s = &self.docs[j].session;
        match s.cx.doc.product() {
            None => (ribs_of(s).into_iter())
                .map(|r| RibPlate {
                    tool: r.tool.transformed(at),
                    across: at.rot * r.across,
                })
                .collect(),
            Some(p) if depth < 16 => self.ribs_of_components(&p.components, &[], at, depth),
            Some(_) => Vec::new(),
        }
    }

    fn ribs_of_components(
        &self,
        list: &[product::Component],
        inner: &[Member],
        at: &Transform,
        depth: usize,
    ) -> Vec<RibPlate> {
        let mut out = Vec::new();
        for c in list.iter().filter(|c| !c.off) {
            let t = crate::asm_flexible::local_of(c, inner).then(at);
            match &c.source {
                product::Source::Component { components, .. } => {
                    out.extend(self.ribs_of_components(components, inner, &t, depth + 1));
                }
                product::Source::Document(id) => {
                    let Some(k) = self.index_permanent(id) else {
                        continue;
                    };
                    out.extend(match self.docs[k].session.cx.doc.product() {
                        Some(sub) if c.flexible && depth < 16 => {
                            self.ribs_of_components(&sub.components, &c.inner, &t, depth + 1)
                        }
                        _ => self.ribs_of_document(k, &t, depth + 1),
                    });
                }
            }
        }
        out
    }
}

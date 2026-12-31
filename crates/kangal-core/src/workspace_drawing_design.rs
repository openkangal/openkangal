// SPDX-License-Identifier: AGPL-3.0-or-later
//! The 3D dimensions Generate Dimensions takes from a document (docs/
//! design/drafting.md section 12): a part's own, or those of a product and
//! of the parts in it.

use super::Workspace;
use crate::asm_flexible::AsBuilt;
use crate::drawing_generate::{design_dims, holes_of, product_dims, DesignDim};
use crate::drawing_hole::HoleSource;
use crate::product;
use kangal_kernel::transform::Transform;

/// The parts of a product met so far: each document gives its dimensions
/// once, at its first instance.
struct Walk {
    seen: Vec<String>,
    out: Vec<DesignDim>,
}

impl Workspace {
    /// The holes of open document `j`: a part's own, or those of every part
    /// instance of a product, each where it is.
    pub(super) fn holes_of_document(&self, j: usize) -> Vec<HoleSource> {
        let s = &self.docs[j].session;
        let Some(p) = s.cx.doc.product() else {
            return holes_of(&s.cx.doc, &s.cx.build);
        };
        let mut out = Vec::new();
        self.walk_holes(&p.components, &[], &Transform::identity(), 0, &mut out);
        out
    }

    fn walk_holes(
        &self,
        list: &[product::Component],
        inner: &[crate::asm_constraint::Member],
        at: &Transform,
        depth: usize,
        out: &mut Vec<HoleSource>,
    ) {
        if depth >= 16 {
            return;
        }
        for c in list.iter().filter(|c| !c.off) {
            let t = crate::asm_flexible::local_of(c, inner).then(at);
            let id = match &c.source {
                product::Source::Component { components, .. } => {
                    self.walk_holes(components, inner, &t, depth + 1, out);
                    continue;
                }
                product::Source::Document(id) => id,
            };
            let Some(k) = self.index_permanent(id) else {
                continue;
            };
            let s = &self.docs[k].session;
            if let Some(sub) = s.cx.doc.product() {
                // A flexible instance has its components elsewhere.
                let inner: &[_] = if c.flexible { &c.inner } else { &[] };
                self.walk_holes(&sub.components, inner, &t, depth + 1, out);
                continue;
            }
            let name = &s.cx.doc.state.name;
            for mut h in holes_of(&s.cx.doc, &s.cx.build) {
                h.spec.feature = format!("{name}\\{}", h.spec.feature);
                for [p, d] in &mut h.places {
                    (*p, *d) = (t.point(*p), t.direction(*d));
                }
                out.push(h);
            }
        }
    }

    /// The design dimensions of open document `j`, in its space.
    pub(super) fn design_of(&self, j: usize) -> Vec<DesignDim> {
        let s = &self.docs[j].session;
        let Some(p) = s.cx.doc.product() else {
            return design_dims(&s.cx.doc, &s.cx.build);
        };
        let own = AsBuilt::of(&s.cx).map(|built| product_dims(p, &built));
        let mut walk = Walk {
            seen: Vec::new(),
            out: own.unwrap_or_default(),
        };
        self.walk_design(&p.components, &[], &Transform::identity(), 0, &mut walk);
        walk.out
    }

    fn walk_design(
        &self,
        list: &[product::Component],
        inner: &[crate::asm_constraint::Member],
        at: &Transform,
        depth: usize,
        walk: &mut Walk,
    ) {
        if depth >= 16 {
            return;
        }
        for c in list.iter().filter(|c| !c.off) {
            let t = crate::asm_flexible::local_of(c, inner).then(at);
            let id = match &c.source {
                product::Source::Component { components, .. } => {
                    self.walk_design(components, inner, &t, depth + 1, walk);
                    continue;
                }
                product::Source::Document(_) => c.shown_id().unwrap_or_default().into_owned(),
            };
            let Some(k) = self.index_shown(c) else {
                continue;
            };
            let s = &self.docs[k].session;
            if let Some(sub) = s.cx.doc.product() {
                // A flexible instance has its components elsewhere.
                let inner: &[_] = if c.flexible { &c.inner } else { &[] };
                self.walk_design(&sub.components, inner, &t, depth + 1, walk);
            } else if !walk.seen.contains(&id) {
                walk.seen.push(id);
                let name = &s.cx.doc.state.name;
                let dims = design_dims(&s.cx.doc, &s.cx.build);
                let placed = dims.into_iter().map(|d| d.in_product(name, &t));
                walk.out.extend(placed);
            }
        }
    }
}

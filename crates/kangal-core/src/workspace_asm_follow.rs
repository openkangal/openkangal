// SPDX-License-Identifier: AGPL-3.0-or-later
//! What rows and mirrored components of a product follow in the documents of
//! its parts (docs/design/product-features.md): the patterns, read again at
//! every sync, and the plane a part is its own mirror image about.

use super::Workspace;
use crate::asm_follow::settle::settle;
use crate::asm_follow::{Followed, OnPattern, PatternPlaces, ProductFeature};
use crate::asm_follow::{Row, RowMotion, TwinWay};
use crate::asm_mirror::own_plane;
use crate::asm_requests::ReuseRequest;
use crate::doc::FeatureId;
use crate::naming::FaceName;
use crate::product::{part_id, ComponentId, Product};
use crate::session::Session;
use glam::DVec3;
use kangal_kernel::transform::Transform;

/// The pattern the face `face` of `part` belongs to, and which copy of it:
/// 1 for what is patterned.
pub(super) fn pattern_with(
    part: &Session,
    face: FaceName,
) -> Result<(FeatureId, u32), &'static str> {
    if let Some(i) = face.instance {
        return Ok((face.feature, i.number));
    }
    // The pattern that copies the feature of the face.
    let features = &part.cx.doc.state.features;
    features
        .iter()
        .find(|f| f.kind.pattern_objects().contains(&face.feature))
        .map(|f| (f.id, 1))
        .ok_or("err_asm_reuse_no_pattern")
}

/// Every instance of `pattern` in `part` with its motion from the original,
/// which is 1. A mirror is no placement.
pub(super) fn places_of(
    part: &Session,
    pattern: FeatureId,
) -> Result<Vec<(u32, Transform)>, &'static str> {
    let none = "err_asm_reuse_no_pattern";
    let (doc, build) = (&part.cx.doc, &part.cx.build);
    let feature = doc.feature(pattern).filter(|f| !f.deactivated);
    let kind = &feature.ok_or(none)?.kind;
    let input = build.input(doc, Some(pattern)).ok_or(none)?;
    let object = crate::pattern::object(doc, build, Some(pattern), kind.pattern_objects());
    let object = object.map_err(|_| none)?;
    let centre = crate::pattern::position_of(&input, &object, kind);
    let copies = crate::pattern::copies(doc, build, Some(&*input), Some(pattern), kind, centre);
    let copies = copies.map_err(|_| none)?;
    let there = copies.iter().filter(|c| !c.transform.is_mirror());
    Ok(std::iter::once((1, Transform::identity()))
        .chain(there.map(|c| (c.number, c.transform)))
        .collect())
}

impl Workspace {
    /// The part that `path` leads to below component `c` of `p`: its
    /// document, and from its frame to that of `c`.
    fn part_below(
        &self,
        p: &Product,
        c: ComponentId,
        path: &[ComponentId],
    ) -> Option<(usize, Transform)> {
        let top = p.component(c)?;
        let mut k = self.index_permanent(top.document()?)?;
        let mut inside = Transform::identity();
        for (i, step) in path.iter().enumerate() {
            let below = self.docs[k].session.cx.doc.product()?.component(*step)?;
            // A flexible instance has its own places for these.
            let own = top.inner.iter().find(|m| i == 0 && m.component == *step);
            let at = own
                .filter(|_| top.flexible)
                .map_or(below.placement, |m| m.at);
            inside = at.transform()?.then(&inside);
            if let Some(d) = below.document() {
                k = self.index_permanent(d)?;
            }
        }
        (!self.docs[k].session.cx.doc.is_product()).then_some((k, inside))
    }

    fn pattern_now(&self, p: &Product, on: &OnPattern) -> Result<PatternPlaces, &'static str> {
        let part = self.part_below(p, on.component, &on.path);
        let (k, inside) = part.ok_or("err_row_part_gone")?;
        let places = places_of(&self.docs[k].session, on.pattern)?;
        Ok(PatternPlaces { inside, places })
    }

    /// The plane about which the part of component `c` is its own image.
    fn own_plane_of(&self, p: &Product, c: ComponentId) -> Option<(DVec3, DVec3)> {
        let k = self.index_permanent(p.component(c)?.document()?)?;
        let shapes = self.docs[k].session.cx.build.shapes.iter();
        let solids: Vec<_> = shapes.map(|s| &s.solid).collect();
        let plane = own_plane(&solids)?;
        Some((plane.origin, plane.x.cross(plane.y)))
    }

    /// What the rows and twins of product document `i` follow, as it is now.
    pub(super) fn followed(&self, i: usize) -> Followed {
        let mut out = Followed::default();
        let Some(p) = self.docs[i].session.cx.doc.product() else {
            return out;
        };
        for f in &p.features {
            match f {
                ProductFeature::Row(r) => {
                    if let RowMotion::Pattern(on) = &r.motion {
                        out.patterns.push((r.id, self.pattern_now(p, on)));
                    }
                }
                ProductFeature::Twin(t) if t.way == TwinWay::Turned => {
                    out.own_planes.push((t.id, self.own_plane_of(p, t.of)));
                }
                ProductFeature::Twin(_) => {}
            }
        }
        out
    }

    /// Reuse Pattern as a row of product document `j`: its components go to
    /// every copy of the pattern and follow it. One undo step. How many came.
    pub(super) fn follow_pattern(
        &mut self,
        j: usize,
        r: &ReuseRequest,
    ) -> Result<usize, &'static str> {
        let cx = &self.docs[j].session.cx;
        let p = cx.doc.product().ok_or("err_asm_reuse_pick")?;
        let path = cx.constraints.paths.path(part_id(r.part, r.leaf)).to_vec();
        let part = self.part_below(p, r.part, &path);
        let (k, _) = part.ok_or("err_asm_reuse_part")?;
        let (pattern, base) = pattern_with(&self.docs[k].session, r.face)?;
        let holds = |c: &ComponentId| p.child_in(Some(*c), r.part).is_some() || *c == r.part;
        if r.components.is_empty() || r.components.iter().any(holds) {
            return Err("err_asm_reuse_pick");
        }
        let copied = |c: &ComponentId| p.copied_in(*c).is_some() || p.is_image(*c);
        if r.components.iter().any(copied) {
            return Err("err_row_of_copy");
        }
        let on = OnPattern {
            component: r.part,
            path,
            pattern,
            base,
        };
        let known = self.pattern_now(p, &on)?;
        let mut trial = p.clone();
        let id = trial.add_feature("Pattern", |id, name| {
            ProductFeature::Row(Row {
                id,
                name,
                of: r.components.clone(),
                motion: RowMotion::Pattern(on),
                copies: Vec::new(),
                left_out: Vec::new(),
            })
        });
        let mut followed = cx.constraints.followed.clone();
        followed.patterns.push((id, Ok(known)));
        let built = crate::asm_flexible::AsBuilt::of(cx).ok_or("err_asm_reuse_pick")?;
        settle(&mut trial, &followed, &built);
        let row = trial.row(id).ok_or("err_asm_reuse_no_pattern")?;
        let made = row.copies.len() * row.of.len();
        if made == 0 {
            return Err("err_asm_reuse_no_pattern");
        }
        let s = &mut self.docs[j].session;
        s.cx.constraints.followed = followed;
        s.cx.doc.checkpoint();
        if let Some(p) = s.cx.doc.product_mut() {
            *p = trial;
        }
        s.product_edited(r.components.first().copied());
        Ok(made)
    }
}

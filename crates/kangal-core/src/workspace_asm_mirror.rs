// SPDX-License-Identifier: AGPL-3.0-or-later
//! Symmetry of components, once its dialog is done (docs/design/assembly.md,
//! "Symmetry"): the mirrored parts are made as documents of their own and
//! the images are inserted as one step.

use super::assembly::link_of;
use super::Workspace;
use crate::asm_follow::{Twin, TwinWay};
use crate::asm_journal::ProductStep;
use crate::asm_mirror::{mirrored_name, own_plane, placed, Image, MirrorRequest};
use crate::doc::{FeatureId, FeatureKind, Reference, Symmetry};
use crate::import::stored::ResultLink;
use crate::import::{DatumSolid, StoredSolid};
use crate::material::Target;
use crate::product::{ComponentId, Link, LinkKind, Placement};
use crate::session::Session;
use kangal_kernel::geom::Plane;
use kangal_kernel::transform::Transform;
use std::collections::HashMap;

/// What the image of a part is made of: its document, and the mirror of the
/// part in its own frame that belongs to it.
type Made = (Link, Transform);

impl Workspace {
    /// Symmetry asked for in a product session: done here, before the views
    /// are made again (`sync_products`).
    pub(super) fn apply_mirror(&mut self) {
        for j in 0..self.docs.len() {
            let Some(request) = self.docs[j].session.cx.constraints.mirror.take() else {
                continue;
            };
            let done = self.mirror(j, &request);
            let s = &mut self.docs[j].session;
            match done {
                Ok(n) => {
                    s.cx.note = Some(("note_asm_mirrored", n.to_string()));
                    s.take_note();
                }
                Err(key) => s.error = Some(key),
            }
        }
    }

    /// The images of the components of `r` in product document `j`, one
    /// undo step for each product component they go into. Nothing is done
    /// when one of them cannot be mirrored. Returns how many came.
    fn mirror(&mut self, j: usize, r: &MirrorRequest) -> Result<usize, &'static str> {
        let mirror = Transform::mirror(&r.plane);
        // What there is to mirror, before anything is made.
        let mut parts: Vec<(ComponentId, usize, Option<Plane>)> = Vec::new();
        for &c in &r.components {
            let p = self.docs[j].session.cx.doc.product();
            let k = p.and_then(|p| p.component(c)?.document());
            let k = k.and_then(|id| self.index_permanent(id));
            let k = k.ok_or("err_asm_sym_part")?;
            let part = &self.docs[k].session.cx;
            if part.doc.product().is_some() {
                return Err("err_asm_sym_part");
            }
            let solids: Vec<_> = part.build.shapes.iter().map(|s| &s.solid).collect();
            let own = match r.image {
                Image::NewPart => None,
                Image::Moved => Some(Plane::XY),
                _ => own_plane(&solids),
            };
            if r.image == Image::SamePart && own.is_none() {
                return Err("err_asm_sym_not_own");
            }
            parts.push((c, k, own));
        }
        let copied = |c: &ComponentId| {
            let p = self.docs[j].session.cx.doc.product();
            p.is_some_and(|p| p.is_image(*c))
        };
        // The image of an image over any plane is one more part or place;
        // over the same plane it is the original.
        if r.follow && r.components.iter().any(copied) {
            return Err("err_twin_of_twin");
        }
        let mut made: HashMap<usize, Made> = HashMap::new();
        let mut ways: Vec<TwinWay> = Vec::new();
        let mut inserts: Vec<(Option<ComponentId>, Vec<Link>, Vec<Placement>)> = Vec::new();
        for &(c, k, own) in &parts {
            let own_kind = own;
            let (link, own) = match (made.get(&k), own) {
                (Some(known), _) => known.clone(),
                (None, Some(plane)) => {
                    let link = link_of(&self.docs[k].session, LinkKind::Part);
                    (link, Transform::mirror(&plane))
                }
                (None, None) => self.mirrored_part(j, k, r)?,
            };
            ways.push(match (own_kind, r.image) {
                (_, Image::Moved) => TwinWay::Moved,
                (Some(_), _) => TwinWay::Turned,
                (None, _) => TwinWay::Mirrored,
            });
            made.insert(k, (link.clone(), own));
            let p = self.docs[j].session.cx.doc.product();
            let p = p.ok_or("err_asm_not_product")?;
            let world = p.world(c).ok_or("err_asm_sym_part")?;
            let parent = p.parent_of(c);
            let to = placed(&world, &mirror, &own);
            let from = parent.and_then(|c| p.world(c)).unwrap_or_default();
            let at = Placement::from_transform(&to.then(&from.inverse()));
            match inserts.iter_mut().find(|i| i.0 == parent) {
                Some((_, links, places)) => {
                    links.push(link);
                    places.push(at);
                }
                None => inserts.push((parent, vec![link], vec![at])),
            }
        }
        // Which ids the images get: they come in the order of `inserts`.
        let mut images: Vec<(Option<ComponentId>, Vec<ComponentId>)> = Vec::new();
        for (parent, links, at) in inserts {
            let first = self.docs[j]
                .session
                .cx
                .doc
                .product()
                .map_or(1, |p| p.next_id);
            let n = links.len() as u64;
            images.push((parent, (first..first + n).collect()));
            self.docs[j].session.insert_links(ProductStep::Insert {
                parent,
                links,
                at,
                fix: false,
            });
        }
        if r.follow {
            let s = &mut self.docs[j].session;
            let normal = r.plane.x.cross(r.plane.y);
            let mut twins = Vec::new();
            for (&(c, ..), way) in parts.iter().zip(ways) {
                let parent = s.cx.doc.product().and_then(|p| p.parent_of(c));
                let Some((_, ids)) = images.iter_mut().find(|i| i.0 == parent) else {
                    continue;
                };
                twins.push(Twin {
                    id: 0,
                    name: String::new(),
                    of: c,
                    image: ids.remove(0),
                    way,
                    origin: r.plane.origin,
                    normal,
                    on: r.on.clone(),
                });
            }
            s.add_twins(twins);
        }
        Ok(parts.len())
    }

    /// A new part document for product `j`: the mirror image of document
    /// `k`. One that follows holds the solids of the original with a link
    /// (docs/design/paste-special.md) and mirrors them, so that what is added
    /// to it later stays when the original changes; a loose one is the
    /// original with its features.
    fn mirrored_part(
        &mut self,
        j: usize,
        k: usize,
        r: &MirrorRequest,
    ) -> Result<Made, &'static str> {
        let source = &self.docs[k].session;
        let name = mirrored_name(crate::part_number::of(&source.cx.doc), &r.names);
        // The bodies that show a solid; one united with another is mirrored
        // with it.
        let shapes = source.cx.build.shapes.iter();
        let solids: Vec<(FeatureId, StoredSolid)> = shapes
            .filter(|x| source.cx.doc.is_body(x.feature))
            .filter_map(|x| Some((x.feature, StoredSolid::of(&x.solid)?)))
            .collect();
        if solids.is_empty() {
            return Err("err_asm_sym_part");
        }
        let mut s: Session = self.fresh_session();
        let mut bodies: Vec<FeatureId> = Vec::new();
        let source = &self.docs[k].session;
        if r.follow {
            let document = source.cx.doc.meta.id.clone();
            let original = &source.cx.doc;
            for (i, (feature, solid)) in solids.into_iter().enumerate() {
                let first = s.cx.doc.main_body().filter(|_| i == 0);
                let body = first.unwrap_or_else(|| s.cx.doc.add_body());
                let kind = FeatureKind::DatumSolid(DatumSolid {
                    source: original.state.name.clone(),
                    solid: solid.into(),
                    link: Some(ResultLink {
                        document: document.clone(),
                        feature,
                    }),
                });
                s.cx.doc.add_to(Some(body), "Solid", kind);
                let material = original.state.materials.own(Target::Body(feature));
                let table = &mut s.cx.doc.state.materials;
                table.set(Target::Body(body), material.cloned());
                let look = original.state.graphics.of(feature);
                s.cx.doc.state.graphics.set(body, look);
                bodies.push(body);
            }
            s.cx.doc.state.materials.part = original.state.materials.part.clone();
            s.cx.doc.state.properties.material = original.state.properties.material.clone();
            s.cx.doc.state.units = original.state.units;
        } else {
            if !s.opened(&source.document_text(), None) {
                return Err("err_asm_sym_part");
            }
            s.cx.doc.meta = s.cx.doc.meta.as_copy();
            s.cx.doc.state.properties.part_number = None;
            s.cx.doc.state.in_work = None;
            bodies.extend(solids.iter().map(|x| x.0));
        }
        s.cx.doc.state.name = name;
        let is_yz = |k: &FeatureKind| matches!(k, FeatureKind::Plane(p) if *p == Plane::YZ);
        let yz = s.cx.doc.state.features.iter().find(|f| is_yz(&f.kind));
        let yz = yz.ok_or("err_asm_sym_part")?.id;
        for body in bodies {
            let reference = Reference::Plane(yz);
            let kind = FeatureKind::Symmetry(Symmetry { reference });
            s.cx.doc.add_to(Some(body), "Symmetry", kind);
        }
        s.refresh();
        self.untaken(j, &mut s, false);
        let link = link_of(&s, LinkKind::Part);
        self.insert_inactive(s);
        Ok((link, Transform::mirror(&Plane::YZ)))
    }
}

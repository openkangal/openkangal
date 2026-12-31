// SPDX-License-Identifier: AGPL-3.0-or-later
//! Design in context, on the workspace's side (in-context.md): entering
//! and leaving the edit of a part inside its product, the scene of the
//! other components the part is shown with, and the external references
//! that follow their sources.
//!
//! A double-click on an instance of a part or product document in a
//! product's tree makes that one the active document with the product around it: the
//! part's own tree and Part Design, the other components dimmed. A
//! double-click on the product's row at the top of the part's tree goes
//! back to the product. Between events the workspace keeps the scene
//! current and moves every external reference of an open part to where
//! its source is now, or reports the source gone.

use super::{DocumentId, Workspace};
use crate::analysis_placed::names_of;
use crate::asm_constraint::Member;
use crate::asm_flexible::world_in;
use crate::doc::FeatureId;
use crate::graphics::FaceLook;
use crate::in_context::{
    self, Copied, CopyAs, Link, LinkState, Scene, SceneElement, SceneKey, SceneSketch, SceneSource,
};
use crate::product::{is_context_item, ComponentId, Product};
use crate::reference::Resolved;
use crate::variant::document_of;
use kangal_kernel::transform::Transform;

impl Workspace {
    /// Edit in place: document `part` (a part or a product), of which there
    /// is an instance at `instance` below product document `product`,
    /// becomes the active document, edited in the product's context. False
    /// when it is not open.
    pub(super) fn edit_in_context(
        &mut self,
        product: DocumentId,
        instance: Vec<ComponentId>,
        part: DocumentId,
    ) -> bool {
        let Some(p) = self.document(product) else {
            return false;
        };
        let (product_id, product_name) = (
            p.cx.doc.meta.id.clone(),
            crate::part_number::of(&p.cx.doc).to_owned(),
        );
        let mut scene = Scene {
            product: product_id,
            product_doc: u64::from(product),
            product_name,
            instance,
            ..Default::default()
        };
        let Some(i) = self.index(part) else {
            return false;
        };
        self.fill_scene(&mut scene, &self.docs[i].session.cx.doc.meta.id.clone());
        self.docs[i].session.set_context(Some(scene));
        self.activate_document(part)
    }

    /// Back to the product: the active part leaves its context (a
    /// double-click on the product's row at the top of its tree). False
    /// when it is not edited in context.
    pub fn leave_context(&mut self) -> bool {
        let Some(i) = self.active else { return false };
        let Some(scene) = self.docs[i].session.context.as_ref() else {
            return false;
        };
        let product = scene.product.clone();
        self.docs[i].session.set_context(None);
        match self.find_permanent(&product) {
            Some(d) => self.activate_document(d),
            None => true,
        }
    }

    /// Between events: the scene of every part edited in context follows
    /// the product, and every external reference its source.
    pub(super) fn sync_in_context(&mut self) {
        for i in 0..self.docs.len() {
            let Some(scene) = self.docs[i].session.context.as_ref() else {
                continue;
            };
            let product = scene.product.clone();
            // The product closed: the part is no longer in its context.
            if self.find_permanent(&product).is_none() {
                self.docs[i].session.set_context(None);
                continue;
            }
            let part = self.docs[i].session.cx.doc.meta.id.clone();
            let key = self.scene_key(&part);
            if self.docs[i].session.context.as_ref().map(|s| &s.key) == Some(&key) {
                continue;
            }
            let mut scene = self.docs[i].session.context.clone().unwrap_or_default();
            self.fill_scene(&mut scene, &part);
            self.docs[i].session.replace_context(scene);
        }
        self.sync_externals();
    }

    /// What the scene of `part` is made from: every part
    /// document with the serial and generation of its session (the edited
    /// part: its update count, so that the scene's own change of the
    /// part's view is not a change of the scene), and the products as
    /// they stand (not their views, which follow the edited part).
    pub(super) fn scene_key(&self, part: &str) -> SceneKey {
        let mut key = SceneKey::default();
        for e in &self.docs {
            let s = &e.session;
            let id = &s.cx.doc.meta.id;
            match s.cx.doc.product() {
                Some(p) => key.products.push(p.clone()),
                None if id == part => key.parts.push((id.clone(), s.serial, s.update_count())),
                None => key.parts.push((id.clone(), s.serial, s.generation)),
            }
        }
        key
    }

    /// Makes `scene` again: every part instance of the product but the
    /// edited one, its solids moved into the edited part's frame.
    fn fill_scene(&self, scene: &mut Scene, part: &str) {
        scene.key = self.scene_key(part);
        scene.clear();
        let Some(p) = self.product_of(&scene.product) else {
            return;
        };
        let Some((edited, _)) = self.path_transform(p, &scene.instance) else {
            return;
        };
        let into_part = edited.inverse();
        let mut leaves = Vec::new();
        let top = (&[][..], Transform::identity());
        self.leaves(p, &mut Vec::new(), top, &mut leaves, 0);
        for (path, document, t) in leaves {
            if path.starts_with(&scene.instance) {
                continue;
            }
            let Some(s) = self.shown_session(&document) else {
                continue;
            };
            let t = t.then(&into_part);
            let (component, names) = (self.instance_name(p, &path), names_of(s));
            let offers = std::sync::Arc::new(s.cx.doc.state.offers.clone());
            let v = s.visible_unresolved();
            for (shape, looks) in v.solids.iter().zip(v.solid_looks) {
                if is_context_item(shape.feature) {
                    continue;
                }
                let id = scene.add_source(SceneSource {
                    path: path.clone(),
                    document: document_of(&document).to_owned(),
                    feature: shape.feature,
                    same_part: document_of(&document) == part,
                    name: None,
                    offers: offers.clone(),
                    component: component.clone(),
                    names: names.clone(),
                });
                scene.shapes.push(super::placed::moved(shape, &t, id));
                scene.looks.push(
                    looks
                        .into_iter()
                        .map(|l| FaceLook {
                            opacity: l.opacity.min(in_context::CONTEXT_OPACITY),
                            ..l
                        })
                        .collect(),
                );
            }
            // Its planes, lines, points and sketches, as its own window
            // shows them.
            let named = |scene: &mut Scene, feature: FeatureId| {
                let name = s.cx.doc.feature(feature)?.name.clone();
                Some(scene.add_source(SceneSource {
                    path: path.clone(),
                    document: document_of(&document).to_owned(),
                    feature,
                    same_part: document_of(&document) == part,
                    name: Some(name),
                    offers: offers.clone(),
                    component: component.clone(),
                    names: names.clone(),
                }))
            };
            for e in &v.elements {
                if matches!(e.geometry, Resolved::Frame { .. }) {
                    continue;
                }
                let Some(id) = named(scene, e.id) else {
                    continue;
                };
                scene.elements.push(SceneElement {
                    id,
                    geometry: in_context::moved(e.geometry, &t),
                    corners: e.corners.map(|c| c.map(|p| t.point(p))),
                    look: e.look,
                });
            }
            for k in v.sketches.iter().filter(|k| !k.active) {
                let Some(id) = named(scene, k.id) else {
                    continue;
                };
                scene.sketches.push(SceneSketch {
                    id,
                    sketch: k.sketch.clone(),
                    plane: k.plane.transformed(&t),
                    look: k.look,
                });
            }
        }
    }

    /// The open document of the instance at `path` below open product
    /// document `product`.
    pub(super) fn document_at(
        &self,
        product: DocumentId,
        path: &[ComponentId],
    ) -> Option<DocumentId> {
        let p = self.document(product)?.cx.doc.product()?;
        let (_, id) = self.path_transform(p, path)?;
        self.find_permanent(&id)
    }

    /// The open product whose permanent id is `id`, also a version of one.
    fn product_of(&self, id: &str) -> Option<&Product> {
        self.shown_session(id).and_then(|s| s.cx.doc.product())
    }

    /// The open document of permanent id `id`, or the row or version of one
    /// that a component shows (variant.rs).
    fn shown_session(&self, id: &str) -> Option<&crate::session::Session> {
        let i = self.index_permanent(id)?;
        Some(&self.docs[i].session)
    }

    /// Every instance of a part document below product `p` (through the
    /// product documents it holds): its path, its document and where it is.
    fn leaves(
        &self,
        p: &Product,
        path: &mut Vec<ComponentId>,
        (inner, at): (&[Member], Transform),
        out: &mut Vec<(Vec<ComponentId>, String, Transform)>,
        depth: usize,
    ) {
        // A product that holds itself is not walked again (and not
        // forever).
        if depth > 32 {
            return;
        }
        for c in p.all() {
            let Some(id) = c.shown_id() else {
                continue;
            };
            let Some(t) = world_in(p, inner, c.id).map(|w| w.then(&at)) else {
                continue;
            };
            path.push(c.id);
            match self.product_of(&id) {
                Some(sub) => self.leaves(sub, path, (&c.inner, t), out, depth + 1),
                None => out.push((path.clone(), id.into_owned(), t)),
            }
            path.pop();
        }
    }

    /// The names of the instances down `path` below product `p`,
    /// `Pump.1\Flange.2`.
    fn instance_name(&self, p: &Product, path: &[ComponentId]) -> String {
        let mut names: Vec<&str> = Vec::new();
        let mut below = Some(p);
        for c in path {
            let Some(comp) = below.and_then(|p| p.component(*c)) else {
                break;
            };
            names.push(&comp.instance);
            below = comp.shown_id().and_then(|id| self.product_of(&id));
        }
        names.join("\\")
    }

    /// Where the instance at `path` below product `p` is, and what it shows:
    /// its document, or the row or version of it (`variant.rs`).
    pub(super) fn path_transform(
        &self,
        p: &Product,
        path: &[ComponentId],
    ) -> Option<(Transform, String)> {
        let mut t = Transform::identity();
        let mut p = p;
        let mut inner: &[Member] = &[];
        for (k, c) in path.iter().enumerate() {
            t = world_in(p, inner, *c)?.then(&t);
            let comp = p.component(*c)?;
            inner = &comp.inner;
            let id = comp.shown_id()?;
            if k + 1 == path.len() {
                return Some((t, id.into_owned()));
            }
            p = self.product_of(&id)?;
        }
        None
    }

    /// The source of `link` as it is now, in the frame of the part it was
    /// copied into, copied as `way`: `Ok(None)` when that cannot be told (the
    /// product or the source's document is not open), an error when the source
    /// is gone. An offered element is found by its number and its name, also in
    /// another part put in the source's place; any other only in the very
    /// document it was taken from.
    fn link_copy(&self, link: &Link, way: CopyAs) -> Result<Option<Copied>, &'static str> {
        let Some(p) = self.product_of(&link.product) else {
            return Ok(None);
        };
        let lost = "err_ref_external_lost";
        let (edited, _) = self.path_transform(p, &link.instance).ok_or(lost)?;
        let (at, document) = self.path_transform(p, &link.source).ok_or(lost)?;
        let same_part = document_of(&document) == link.document;
        if !same_part && link.offer.is_none() {
            return Err(lost);
        }
        let Some(s) = self.shown_session(&document) else {
            return Ok(None);
        };
        let (feature, element) = match &link.offer {
            Some(taken) => {
                let offer = s.cx.doc.state.offers.find(taken, same_part);
                let offer = offer.ok_or("err_ref_external_offer")?;
                (offer.feature, offer.element.as_ref())
            }
            None => (link.feature, link.element.as_ref()),
        };
        let copy = match element {
            Some(name) => {
                let shape = s.cx.build.shape(feature).ok_or(lost)?;
                let sub = shape.resolve(name).map_err(|_| lost)?;
                let copy = Copied::of(&shape.solid, sub, way);
                copy.map_err(|_| "err_ref_external_other_kind")?
            }
            None => {
                let plane = || s.cx.sketch_plane(feature).map(Resolved::Plane);
                let whole = s.cx.build.resolved(feature);
                Copied::Element(whole.or_else(plane).ok_or(lost)?)
            }
        };
        Ok(Some(copy.moved(&at.then(&edited.inverse()))))
    }

    /// Every external reference of an open part follows its source, or is
    /// reported lost (it then fails until found again or isolated). One that
    /// is frozen stays as it is. How each stands to its source is told.
    fn sync_externals(&mut self) {
        let has_links = |e: &super::Entry| {
            let doc = &e.session.cx.doc;
            let linked = |f: &crate::doc::Feature| in_context::link_of(&f.kind).is_some();
            doc.state.features.iter().any(linked) || !doc.link_states.is_empty()
        };
        if !self.docs.iter().any(has_links) {
            return;
        }
        let rings = self.link_rings();
        for i in 0..self.docs.len() {
            if !has_links(&self.docs[i]) {
                continue;
            }
            let document = self.docs[i].id;
            let (mut moved, mut lost, mut states) = (Vec::new(), Vec::new(), Vec::new());
            for f in &self.docs[i].session.cx.doc.state.features {
                let Some(link) = in_context::link_of(&f.kind) else {
                    continue;
                };
                let ring = rings.iter().find(|r| (r.0, r.1) == (document, f.id));
                let state = match self.link_copy(link, CopyAs::of(&f.kind)) {
                    _ if ring.is_some() => {
                        lost.push((f.id, "err_ref_external_ring"));
                        LinkState::Ring(ring.map(|r| r.2.clone()).unwrap_or_default())
                    }
                    Ok(None) => LinkState::Closed,
                    Ok(Some(copy)) => match (copy.is_held(&f.kind), link.frozen) {
                        (Some(true), _) => LinkState::Current,
                        (Some(false), true) => LinkState::Newer,
                        (Some(false), false) => {
                            moved.push((f.id, copy));
                            LinkState::Current
                        }
                        (None, frozen) => {
                            let why = "err_ref_external_other_kind";
                            lost.extend((!frozen).then_some((f.id, why)));
                            LinkState::Lost(why)
                        }
                    },
                    Err(why) => {
                        // A frozen copy needs no source.
                        lost.extend((!link.frozen).then_some((f.id, why)));
                        LinkState::Lost(why)
                    }
                };
                states.push((f.id, state));
            }
            let s = &mut self.docs[i].session;
            s.cx.doc.link_states = states;
            s.follow_links(moved);
            s.set_lost_links(lost);
        }
    }
}

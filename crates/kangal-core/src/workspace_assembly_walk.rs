// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a product shows, found by going through its components and the
//! documents they are instances of (docs/design/assembly.md).

use super::*;

impl<'a> Walk<'a> {
    pub(super) fn new(ws: &'a Workspace, root: &str, build: bool) -> Walk<'a> {
        Walk {
            ws,
            by_id: ws
                .docs
                .every()
                .map(|(i, e)| (e.session.cx.doc.meta.id.as_str(), i))
                .collect(),
            build,
            key: Vec::new(),
            wanted: Vec::new(),
            looks: Vec::new(),
            counts: HashMap::new(),
            leaves: HashMap::new(),
            part_names: Vec::new(),
            materials: Vec::new(),
            trail: Vec::new(),
            instances: Vec::new(),
            origins: Vec::new(),
            boxes: Vec::new(),
            names: HashMap::new(),
            paths: Paths::default(),
            inner: Inner::new(),
            hidden: BTreeSet::new(),
            parts: Vec::new(),
            weights: Weights::default(),
            data: Data::new(),
            abouts: Abouts::default(),
            inside: Vec::new(),
            cutters: cuts::Cutters::default(),
            states: Vec::new(),
            missing: Vec::new(),
            absent: Vec::new(),
            looked_at: HashMap::new(),
            visiting: vec![root.to_owned()],
        }
    }

    /// Walks `list` of `product` held by `held`. `owner`: the component of
    /// the root document the shapes are shown under (`None` at the root,
    /// where each component is its own).
    pub(super) fn walk(
        &mut self,
        product: &'a Product,
        list: &'a [product::Component],
        held: Held<'a>,
        owner: Option<ComponentId>,
    ) {
        let root = owner.is_none();
        for c in list {
            let below = Held {
                at: local_of(c, held.inner).then(&held.at),
                inner: &c.inner,
                state: held.state.below(c),
                typed: held.typed || c.typed_mass().is_some(),
                color: held.color.or(c.color),
                left: held.left * f64::from(c.opacity.unwrap_or(100).min(100)) / 100.0,
            };
            if !below.state.on {
                if root {
                    self.rests(c);
                }
                continue;
            }
            let parts = self.parts.len();
            let shown = owner.unwrap_or(c.id);
            let depth = self.trail.len();
            let above = self.abouts.above.len();
            if root {
                self.abouts.above.push(c.id);
            } else {
                self.trail.push(c.id);
            }
            self.instances.push(&c.instance);
            let status = match &c.source {
                Source::Component { components, .. } => {
                    self.walk(product, components, below, owner);
                    Status::Loaded
                }
                Source::Document(id) => {
                    self.cutters.into_document(c.id);
                    let status = self.document(product, id, below, shown, root, c);
                    self.cutters.out_of_document();
                    status
                }
            };
            self.trail.truncate(depth);
            self.abouts.above.truncate(above);
            self.instances.pop();
            // The mass typed for the outermost one counts.
            if let Some(mass) = c.typed_mass().filter(|_| !held.typed && below.state.weighs) {
                let parts = self.parts[parts..].to_vec();
                self.weights.typed.push((parts, mass));
            }
            if root {
                self.states.push((c.id, status));
            }
        }
    }

    fn document(
        &mut self,
        product: &'a Product,
        id: &str,
        held: Held<'a>,
        shown: ComponentId,
        root: bool,
        c: &product::Component,
    ) -> Status {
        if c.unloaded {
            let drawn = held.state.drawn;
            let known = crate::workspace::unloaded::box_of(product, c, &held.at, shown);
            self.boxes.extend(known.filter(|_| drawn));
            let kind = product.link(id).map(|l| l.kind);
            self.not_here(shown, Why::Unloaded(kind == Some(LinkKind::Product)));
            return Status::Unloaded;
        }
        let shown_id = c.which.as_ref().map(|w| w.id_of(id));
        if let Some((which, shown_id)) = c.which.as_ref().zip(shown_id.as_deref()) {
            if self.by_id.contains_key(id) && !self.by_id.contains_key(shown_id) {
                self.key.push((shown_id.to_owned(), None));
                let why = self.ws.lost_variant(shown_id).unwrap_or(Lost::Gone);
                self.not_here(shown, Why::Variant(why, which.name().to_owned()));
                return Status::Lost(why, which.name().to_owned());
            }
        }
        let read = shown_id.as_deref().filter(|s| self.by_id.contains_key(*s));
        let read = read.unwrap_or(id);
        let Some(&i) = self.by_id.get(read) else {
            self.key.push((id.to_owned(), None));
            if root {
                if let Some(link) = product.link(id) {
                    self.missing.push(link.clone());
                }
            }
            self.not_open(shown, id);
            return match self.ws.assembly.not_found.get(id) {
                Some(looked) => Status::Missing(looked.clone()),
                None => Status::Searching,
            };
        };
        let s = &self.ws.docs[i].session;
        self.key
            .push((read.to_owned(), Some((s.serial, s.generation))));
        if let Some(sub) = s.cx.doc.product() {
            if self.visiting.iter().any(|v| v == id) {
                self.holds_itself(shown);
                return Status::Cycle;
            }
            self.visiting.push(id.to_owned());
            if root {
                self.inner.insert(c.id, sub.clone());
            }
            if self.build && held.state.weighs && !held.typed {
                self.inside.push((read.to_owned(), held.at, shown));
            }
            self.cutters.into_product(sub, held.at);
            self.walk(sub, &sub.components, held, Some(shown));
            self.cutters.out_of_product();
            self.visiting.pop();
            return Status::Loaded;
        }
        self.look_at_part(shown, i);
        if self.build {
            let leaf = self.leaves.entry(shown).or_insert(0);
            let part = part_id(shown, *leaf);
            *leaf += 1;
            // Below a component of the root, the parts of a sub-product
            // document are its leaves, told apart for Check Clash.
            if !root {
                self.part_names.push((part, c.instance.clone()));
                self.paths.push(part, self.trail.clone());
            }
            if !held.state.drawn {
                self.hidden.insert(part);
            }
            if !held.state.weighs {
                self.weights.none.insert(part);
            }
            self.parts.push(part);
            crate::asm_datum::collect(&s.cx.doc, &s.cx.build, part, &held.at, &mut self.data);
            let path = std::iter::once(shown).chain(self.trail.clone()).collect();
            let material = self.ws.material_of(i);
            (self.abouts).add((part, path), (i, s), &held.at, &self.instances, material);
            let names = self.names.entry(i).or_insert_with(|| names_of(s)).clone();
            let v = s.visible_unresolved();
            // A part edited in context shows the other components too: they
            // are not its own (in-context.md).
            let own = v.solids.iter().zip(v.solid_looks);
            let own = own.filter(|(shape, _)| !product::is_context_item(shape.feature));
            let (own, own_looks): (Vec<Shape>, Vec<_>) = own
                .map(|(shape, looks)| (Shape::clone(shape), looks))
                .unzip();
            let here = cuts::Part {
                part,
                name: self.instances.join("\\"),
                doc: &s.cx.doc,
                at: held.at,
                hidden: !held.state.drawn,
                weighs: held.state.weighs && !held.typed,
            };
            let whole = own.clone();
            let own = self.cutters.part(&here, own, self.wanted.len());
            for ((shape, base), looks) in own.iter().zip(&whole).zip(own_looks) {
                let looks = cuts::looks_after(base, shape, looks);
                let k = self.counts.entry(part).or_insert(0);
                let id = view_id(part, *k);
                if let Some(m) = s.cx.doc.state.materials.of_body(shape.feature) {
                    self.materials.push((id, m.clone()));
                }
                self.origins.push(Origin {
                    path: std::iter::once(shown).chain(self.trail.clone()).collect(),
                    name: self.instances.join("\\"),
                    part: s.cx.doc.meta.id.clone(),
                    body: shape.feature,
                    at: held.at,
                    hidden: !held.state.drawn,
                    names: names.clone(),
                });
                self.wanted.push(Wanted {
                    shape: Shape::clone(shape),
                    at: held.at,
                    id,
                });
                let own = |mut look: FaceLook| {
                    look.color = held.color.or(look.color);
                    look.opacity = (f64::from(look.opacity) * held.left).round() as u8;
                    look
                };
                self.looks.push(looks.into_iter().map(own).collect());
                *k += 1;
            }
        }
        Status::Loaded
    }
}

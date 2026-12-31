// SPDX-License-Identifier: AGPL-3.0-or-later
//! Components that are not loaded, on the workspace's side (docs/design/
//! large-products.md): the cards a product keeps of its documents, and
//! Loaded Components, which opens and closes them. What a rule means is in
//! `kangal-model/src/unloaded.rs`.

use super::{DocumentId, Workspace};
use crate::product::{is_context_item, Component, ComponentId, Product};
use crate::unloaded::{corners, joined, Bounds, Card, CardBox, Loading};
use glam::DVec3;
use kangal_kernel::transform::Transform;
use std::collections::BTreeMap;

/// Components named in one line; the others are counted.
const NAMED: usize = 4;

/// The box of the points.
fn around(points: impl IntoIterator<Item = DVec3>) -> Option<Bounds> {
    let one = |p: DVec3| [p.to_array(); 2];
    points.into_iter().map(one).reduce(joined)
}

/// The box of what component `c` of `p` shows, placed by `at`; `shown`: the
/// component of the product at the top it is drawn under.
pub(super) fn box_of(
    p: &Product,
    c: &Component,
    at: &Transform,
    shown: ComponentId,
) -> Option<CardBox> {
    let bounds = p.card(c)?.bounds?;
    Some(CardBox {
        component: shown,
        corners: corners(&bounds, at),
    })
}

impl Workspace {
    /// The card of the open document at place `j`; none while its geometry
    /// is still computed.
    fn card_of(&self, j: usize) -> Option<Card> {
        let s = &self.docs[j].session;
        if s.waits_for_geometry() {
            return None;
        }
        let doc = &s.cx.doc;
        let shapes = match doc.is_product() {
            true => &s.assembly.shapes,
            false => &s.cx.build.shapes,
        };
        let own = shapes.iter().filter(|k| !is_context_item(k.feature));
        let own = own.filter_map(|k| k.extents()).flat_map(|b| [b.0, b.1]);
        let below = s.assembly.boxes.iter().flat_map(|b| b.corners);
        let of = &doc.state.properties;
        let text = |t: &Option<String>| t.clone().unwrap_or_default();
        Some(Card {
            bounds: around(own.chain(below)),
            mass: self.weigh(j, 0).whole(),
            description: text(&of.description),
            nomenclature: text(&of.nomenclature),
            revision: text(&of.revision),
            material: self
                .material_of(j)
                .or_else(|| of.material.clone())
                .unwrap_or_default(),
            custom: of.custom.clone(),
        })
    }

    /// The cards of what product `p` shows: new ones of the documents that
    /// are open, the others as they were kept.
    fn cards_of(&self, p: &Product) -> BTreeMap<String, Card> {
        let mut out = BTreeMap::new();
        for c in p.all() {
            let Some(id) = c.shown_id() else { continue };
            if out.contains_key(&*id) {
                continue;
            }
            let open = self.index_shown(c).and_then(|k| self.card_of(k));
            if let Some(card) = open.or_else(|| p.card(c).cloned()) {
                out.insert(id.into_owned(), card);
            }
        }
        out
    }

    /// Before product `i` is stored: its cards are those of now. True when
    /// one changed.
    pub(super) fn write_cards(&mut self, i: usize) -> bool {
        let Some(p) = self.docs[i].session.cx.doc.product() else {
            return false;
        };
        let cards = self.cards_of(p);
        if cards == p.cards {
            return false;
        }
        if let Some(p) = self.docs[i].session.cx.doc.product_mut() {
            p.cards = cards;
        }
        true
    }

    /// What is known of what component `c` shows, when it is not loaded.
    pub(super) fn card_shown(&self, c: &Component) -> Option<&Card> {
        let id = c.shown_id().filter(|_| c.unloaded)?;
        let products = self.docs.iter().filter_map(|e| e.session.cx.doc.product());
        products.into_iter().find_map(|p| p.cards.get(&*id))
    }

    /// Why component `c` of `p` has to stay loaded: its document is not as
    /// its file is, a person has it in front, its parts move, or nothing is
    /// known of it.
    fn stays_loaded(&self, p: &Product, c: &Component) -> bool {
        let open = self.index_shown(c).map(|k| (k, &self.docs[k].session));
        let held = open.is_some_and(|(k, s)| {
            s.location.is_none() || s.cx.doc.is_modified() || self.active == Some(k)
        });
        held || c.flexible || p.card(c).is_none()
    }

    /// Loaded Components asked for in a product session: done here, before
    /// the views are made again (`sync_products`).
    pub(super) fn apply_loading(&mut self) {
        let ids: Vec<DocumentId> = self.docs.iter().map(|e| e.id).collect();
        for id in ids {
            let Some(i) = self.index(id) else { continue };
            if let Some(asked) = self.docs[i].session.cx.constraints.loading.take() {
                self.load_and_unload(i, &asked);
            }
        }
    }

    fn load_and_unload(&mut self, i: usize, asked: &Loading) {
        let Some(p) = self.docs[i].session.cx.doc.product() else {
            return;
        };
        let mut trial = p.clone();
        trial.cards = self.cards_of(p);
        if let Loading::Rule(rule) = asked {
            trial.load_rule = Some(rule.clone());
        }
        let changes = match trial.loading(asked) {
            Ok(changes) => changes,
            Err(key) => {
                self.docs[i].session.error = Some(key);
                return;
            }
        };
        let (mut stay, mut done) = (Vec::new(), 0);
        for (c, unload) in changes {
            let Some(k) = trial.component(c) else {
                continue;
            };
            if unload && self.stays_loaded(&trial, k) {
                stay.push(k.instance.clone());
                continue;
            }
            if let Some(k) = trial.component_mut(c) {
                k.unloaded = unload;
                done += 1;
            }
        }
        if done > 0 || trial.load_rule != p.load_rule {
            let s = &mut self.docs[i].session;
            s.cx.doc.checkpoint();
            if let Some(p) = s.cx.doc.product_mut() {
                *p = trial;
            }
            s.product_edited(None);
        }
        let s = &mut self.docs[i].session;
        s.cx.note = Some(match stay.is_empty() {
            true => ("note_asm_loading", done.to_string()),
            false => {
                let mut names = stay[..stay.len().min(NAMED)].join(", ");
                if stay.len() > NAMED {
                    names += &format!(" +{}", stay.len() - NAMED);
                }
                ("note_asm_loading_stay", names)
            }
        });
        s.take_note();
        self.unload_unreferenced();
    }

    /// A double-click on component `c` of the active product, whose document
    /// is not open: one that is not loaded is. False when that is not why.
    pub(super) fn load_component(&mut self, c: ComponentId) -> bool {
        let Some(i) = self.active else { return false };
        let p = self.docs[i].session.cx.doc.product();
        let unloaded = |p: &Product| p.component(c).is_some_and(|c| c.unloaded);
        if !p.is_some_and(unloaded) || self.docs[i].session.cx.read_only.is_some() {
            return false;
        }
        self.load_and_unload(i, &Loading::Load(vec![c]));
        self.sync_products();
        true
    }
}

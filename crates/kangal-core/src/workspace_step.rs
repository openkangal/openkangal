// SPDX-License-Identifier: AGPL-3.0-or-later
//! A product as one STEP assembly file (docs/design/step-export.md): every
//! part document once, with its bodies and colours; every product document
//! and every component of a product's own as an assembly of placed
//! instances (`NEXT_ASSEMBLY_USAGE_OCCURRENCE`), the usual way. The
//! same model gives the light copy (docs/design/light-copy.md).

use super::{DocumentId, Workspace};
use crate::absent::{self, Missed, Why};
use crate::asm_constraint::Member;
use crate::asm_flexible::local_of;
use crate::build::Shape;
use crate::export::{skipped_note, step, step_body};
use crate::i18n::{tr, Lang};
use crate::product::{Component, ComponentId, Source};
use crate::session::Session;
use std::borrow::Cow;
use std::collections::HashMap;

struct Builder<'a> {
    ws: &'a Workspace,
    by_id: HashMap<&'a str, usize>,
    products: Vec<step::Product>,
    /// The product written for each document (by permanent id).
    of_doc: HashMap<String, usize>,
    /// The documents being walked through (a cycle is cut there).
    visiting: Vec<String>,
    /// The document whose components are walked through, and the instances
    /// from it down: where a product has drilled a part, that instance is a
    /// product of its own (product-cuts.md).
    drilling: Option<(usize, Vec<ComponentId>)>,
    /// Hidden components and bodies too.
    hidden: bool,
    /// Those that are left out, by name.
    left: Vec<String>,
}

/// A document as a model to write, and what hidden things it is without.
pub struct Modelled {
    pub model: step::Model,
    pub hidden: Vec<String>,
}

impl<'a> Builder<'a> {
    /// The product of the document at index `i` of the workspace, written
    /// once.
    fn document(&mut self, i: usize) -> Option<usize> {
        let s = &self.ws.docs[i].session;
        let doc = &s.cx.doc;
        let id = doc.meta.id.clone();
        if let Some(&k) = self.of_doc.get(&id) {
            return Some(k);
        }
        if self.visiting.contains(&id) {
            return None;
        }
        let part_number = match crate::part_number::of(doc) {
            "" => doc.state.name.clone(),
            pn => pn.to_owned(),
        };
        let description = doc.state.properties.description.clone().unwrap_or_default();
        let k = self.products.len();
        self.products.push(step::Product {
            part_number,
            description,
            ..step::Product::default()
        });
        if let Some(p) = doc.product() {
            self.visiting.push(id.clone());
            let above = self.drilling.replace((i, Vec::new()));
            let children = self.components(&p.components, &[]);
            self.drilling = above;
            self.visiting.pop();
            self.products[k].children = children;
        } else {
            let name = |shape: &Shape| {
                let feature = doc.feature(shape.feature);
                feature.map_or("", |f| f.name.as_str())
            };
            let own = |shape: &&Shape| !crate::product::is_context_item(shape.feature);
            let all: Vec<&Shape> = s.cx.build.shapes.iter().filter(own).collect();
            let kept: Vec<&Shape> = match self.hidden {
                true => all,
                false => {
                    let away = all.iter().filter(|x| doc.hidden_in_set(x.feature));
                    let title = &doc.state.name;
                    self.left
                        .extend(away.map(|x| format!("{title}\\{}", name(x))));
                    s.visible().solids.into_iter().filter(own).collect()
                }
            };
            let order: Vec<_> = kept.iter().map(|s| s.feature).collect();
            self.products[k].notes = crate::part_notes::for_step(doc, &s.cx.build, &order);
            self.products[k].bodies = kept
                .into_iter()
                .map(|shape| step_body(doc, shape, name(shape)))
                .collect();
        }
        self.of_doc.insert(id, k);
        Some(k)
    }

    /// The product of the instance of document `i` the walk is at, when a hole
    /// was drilled in it or below it, a copy of product `k` with the holes.
    fn drilled(&mut self, i: usize, k: usize, c: &Component) -> Option<usize> {
        let ws = self.ws;
        let (at, path) = self.drilling.as_ref()?;
        let view = &ws.docs[*at].session.assembly;
        let doc = &ws.docs[i].session.cx.doc;
        let (bodies, sub) = match (view.cut_part(path), doc.product()) {
            (Some(shapes), None) => {
                let body = |shape: &&Shape| {
                    let feature = doc.feature(shape.feature);
                    step_body(doc, shape, feature.map_or("", |f| f.name.as_str()))
                };
                (shapes.iter().map(body).collect(), None)
            }
            (_, Some(sub)) if view.cuts_below(path) => (Vec::new(), Some(sub)),
            _ => return None,
        };
        let own = self.products.len();
        let (part_number, description) = {
            let of = &self.products[k];
            (of.part_number.clone(), of.description.clone())
        };
        self.products.push(step::Product {
            part_number,
            description,
            bodies,
            ..step::Product::default()
        });
        if let Some(sub) = sub {
            let inner: &[Member] = if c.flexible { &c.inner } else { &[] };
            let children = self.components(&sub.components, inner);
            self.products[own].children = children;
        }
        Some(own)
    }

    /// The placed instances of `list`; a component of the product's own
    /// becomes a product of its own name.
    fn components(&mut self, list: &[Component], inner: &[Member]) -> Vec<step::Occurrence> {
        let mut out = Vec::new();
        // What is switched off is not in the product.
        for c in list.iter().filter(|c| !c.off) {
            if c.hidden && !self.hidden {
                self.left.push(c.instance.clone());
                continue;
            }
            let product = match &c.source {
                Source::Document(id) => {
                    let id = c.shown_id().unwrap_or(Cow::Borrowed(id.as_str()));
                    let Some(&i) = self.by_id.get(id.as_ref()) else {
                        continue;
                    };
                    let Some(k) = self.document(i) else {
                        continue;
                    };
                    if let Some((_, path)) = &mut self.drilling {
                        path.push(c.id);
                    }
                    let own = self.drilled(i, k, c);
                    let of = match self.ws.docs[i].session.cx.doc.product() {
                        _ if own.is_some() => own.unwrap_or(k),
                        // A flexible instance is a product of its own: its
                        // components are not where its document has them.
                        Some(sub) if c.flexible => {
                            let own = self.products.len();
                            let (part_number, description) = {
                                let of = &self.products[k];
                                (of.part_number.clone(), of.description.clone())
                            };
                            self.products.push(step::Product {
                                part_number,
                                description,
                                ..step::Product::default()
                            });
                            let children = self.components(&sub.components, &c.inner);
                            self.products[own].children = children;
                            own
                        }
                        _ => k,
                    };
                    if let Some((_, path)) = &mut self.drilling {
                        path.pop();
                    }
                    of
                }
                Source::Component { name, components } => {
                    let k = self.products.len();
                    self.products.push(step::Product {
                        part_number: name.clone(),
                        ..step::Product::default()
                    });
                    let children = self.components(components, inner);
                    self.products[k].children = children;
                    k
                }
            };
            out.push(step::Occurrence {
                name: c.instance.clone(),
                product,
                placement: local_of(c, inner),
            });
        }
        out
    }
}

/// What the STEP file of the product `s` holds is without, for the status
/// bar: the components that are not here, and the meshes `skipped`.
pub(super) fn left_out_note(
    s: &Session,
    skipped: &[String],
    hidden: &[String],
) -> Option<(&'static str, String)> {
    // Surfaces and curves are written too.
    let away = (s.cx.constraints.absent.iter()).filter(|a| a.why != Why::NoSolid);
    let mut away: Vec<Missed> = away.map(|a| a.missed(Lang::En)).collect();
    away.extend(not_shown(hidden));
    if away.is_empty() {
        return skipped_note(skipped);
    }
    away.extend(skipped.iter().map(|name| Missed {
        component: name.clone(),
        reason: tr(Lang::En, "absent_mesh").to_owned(),
    }));
    Some(("note_absent", absent::line(&away)))
}

/// The hidden ones as an export names them.
fn not_shown(hidden: &[String]) -> impl Iterator<Item = Missed> + '_ {
    hidden.iter().map(|name| Missed {
        component: name.clone(),
        reason: tr(Lang::En, "export_left_hidden").to_owned(),
    })
}

/// What a light copy or a mesh file of the product `s` is without: the
/// components that are not here or hidden, the bodies without faces; else
/// those meshed coarser.
pub(super) fn light_note(
    s: &Session,
    hidden: &[String],
    curves: &[String],
    coarser: &[(String, f64)],
) -> Option<(&'static str, String)> {
    let away = s.cx.constraints.absent.iter();
    let mut away: Vec<Missed> = away
        .filter(|a| a.why != Why::NoSolid)
        .map(|a| a.missed(Lang::En))
        .collect();
    away.extend(curves.iter().map(|name| Missed {
        component: name.clone(),
        reason: tr(Lang::En, "export_left_curves").to_owned(),
    }));
    away.extend(not_shown(hidden));
    let of = |(name, off): &(String, f64)| format!("{name} (about {off:.2} mm off)");
    let names: Vec<String> = coarser.iter().map(of).collect();
    let names = names.join(", ");
    match (away.is_empty(), names.is_empty()) {
        (true, true) => None,
        (true, false) => Some(("note_export_coarser", names)),
        (false, true) => Some(("note_absent", absent::line(&away))),
        (false, false) => {
            let coarser = tr(Lang::En, "note_export_coarser").replacen("{}", &names, 1);
            Some(("note_absent", format!("{}. {coarser}", absent::line(&away))))
        }
    }
}

impl Workspace {
    /// The model of document `doc` that files are written from (a part, or a
    /// product with every open document below it; documents not open are left
    /// out, and [`left_out_note`] names them). What is hidden goes in only
    /// when `hidden` says so.
    pub fn modelled(&self, doc: DocumentId, hidden: bool) -> Option<Modelled> {
        let i = self.index(doc)?;
        let mut b = Builder {
            ws: self,
            by_id: self
                .docs
                .every()
                .map(|(i, e)| (e.session.cx.doc.meta.id.as_str(), i))
                .collect(),
            products: Vec::new(),
            of_doc: HashMap::new(),
            drilling: None,
            visiting: Vec::new(),
            hidden,
            left: Vec::new(),
        };
        b.document(i)?;
        Some(Modelled {
            model: step::Model {
                products: b.products,
            },
            hidden: b.left,
        })
    }
}

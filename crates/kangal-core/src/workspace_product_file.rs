// SPDX-License-Identifier: AGPL-3.0-or-later
//! The workspace side of the dialogs that work on a STEP file of a product
//! (product_file.rs): Open Parts of a File and New Version from File.
//!
//! A new version keeps the documents of the product. A part that changed gets
//! the solids of the file in the place of its own, and what stands on their
//! faces goes along where the face is still there (`Document::replace_solid`).
//! The instances get the places the file gives. Parts and instances that did
//! not come from a file are the user's and stay as they are.

use super::assembly::link_of;
use super::import_files::{fill_product, fill_under, post_order};
use super::Workspace;
use crate::asm_constraint::unsatisfied;
use crate::doc::{FeatureId, FeatureKind};
use crate::i18n::tr;
use crate::import::{step, FileKind};
use crate::product::{Component, ComponentId, Link, LinkKind, Placement, Product, Source};
use crate::product_file::{Bridge, Compared, Fate, Order, PartRow, Read, RENEW};
use crate::product_version::{looks_same, partners, Kind, Size};
use crate::session_import::{datum_of, file_name, paint, read_brep};
use kangal_kernel::brep::Solid;
use std::collections::HashSet;
use std::sync::Arc;

/// The components of a product below one parent against an assembly of the
/// file.
struct Level {
    /// The product document, and the component of its own the level is below.
    product: usize,
    parent: Option<ComponentId>,
    assembly: usize,
    /// For every child of the assembly the component it is.
    pairs: Vec<Option<ComponentId>>,
    /// The components the file has no instance of any more.
    gone: Vec<ComponentId>,
}

impl Workspace {
    /// The front end read file `name` for the dialog that waits for it.
    pub(super) fn product_file(&mut self, name: &str, bytes: &[u8]) -> bool {
        let renew = self.holder().active_id() == Some(RENEW);
        let mut bridge = Bridge {
            file: Some(Arc::new(Read {
                name: name.to_owned(),
                bytes: bytes.to_vec(),
            })),
            ..Bridge::default()
        };
        let is_step = FileKind::of_name(name) == Some(FileKind::Step);
        if !is_step {
            let why = self.say("err_pf_kind").replace("{}", &file_name(name));
            match renew {
                true => bridge.compared = Some(Err(why)),
                false => bridge.listed = Some(Err(why)),
            }
        } else if renew {
            bridge.compared = Some(self.compare_version(name, bytes).map(Arc::new));
        } else {
            let listed = step::outline(bytes).map_err(|e| self.words(e.key, &e.detail));
            bridge.listed = Some(listed.map(Arc::new));
        }
        let read = !matches!(
            (&bridge.listed, &bridge.compared),
            (Some(Err(_)), _) | (_, Some(Err(_)))
        );
        let h = self.holder_mut();
        h.cx.product_file = bridge;
        h.sync_active();
        h.generation += 1;
        read
    }

    fn words(&self, key: &'static str, detail: &str) -> String {
        tr(self.holder().lang, key).replace("{}", detail)
    }

    /// Carries out what a dialog asked for.
    pub(super) fn apply_product_file(&mut self) {
        let sessions = self.docs.iter_mut().map(|e| &mut e.session);
        let mut sessions = sessions.chain(std::iter::once(&mut self.blank));
        let Some((order, bridge)) = sessions.find_map(|s| {
            let bridge = &mut s.cx.product_file;
            Some((bridge.order.take()?, bridge.clone()))
        }) else {
            return;
        };
        match order {
            Order::Open(leave) => {
                let Some(file) = bridge.file else {
                    return;
                };
                self.open_without(&file, &leave);
            }
            Order::Renew(rows) => {
                let Some(Ok(compared)) = bridge.compared else {
                    return;
                };
                let mut done = match self.renew(&compared, &rows) {
                    Ok(done) => done,
                    Err(why) => vec![why],
                };
                self.sync_products();
                done.extend(self.no_longer_hold());
                let h = self.holder_mut();
                h.cx.product_file.done = Some(done);
                h.sync_active();
                h.generation += 1;
            }
        }
    }

    /// Opens `file` without the shapes of the products `leave`.
    fn open_without(&mut self, file: &Read, leave: &HashSet<u64>) {
        let read = crate::session_import::read_without(
            &file.bytes,
            &file.name,
            &self.holder().cx.options,
            leave,
        );
        self.holder_mut().cancel();
        self.holder_mut().cx.product_file = Bridge::default();
        let start = self.untouched_start();
        let opened = read.and_then(|(model, note)| self.open_model(&file.name, model, note));
        match opened {
            Ok(_) => self.retire_start(start),
            Err(e) => {
                let (key, p) = crate::session_import::problem(e);
                self.holder_mut().give_notice(key, Some(p));
            }
        }
    }

    // ---- comparing -------------------------------------------------------------------

    /// The parts of the file against those of the product in front.
    fn compare_version(&self, name: &str, bytes: &[u8]) -> Result<Compared, String> {
        let root = (self.active)
            .filter(|&i| self.docs[i].session.cx.doc.is_product())
            .ok_or_else(|| self.say("err_pnv_product"))?;
        let missing = self.missing_of(root);
        if !missing.is_empty() {
            return Err(self.words("err_pnv_missing", &missing.join(", ")));
        }
        let read = read_brep(FileKind::Step, bytes, name, &self.holder().cx.options);
        let (model, _) = read.map_err(|e| self.words(e.key, &e.detail))?;
        if model.assemblies.is_empty() {
            return Err(self.words("err_pnv_part", &file_name(name)));
        }
        let old: Vec<usize> = self.parts_from_files(root);
        let shapes: Vec<Vec<Solid>> = old.iter().map(|&i| self.solids_of(i)).collect();
        let olds: Vec<Kind> = (old.iter().zip(&shapes))
            .map(|(&i, solids)| Kind {
                name: self.docs[i].session.cx.doc.state.name.clone(),
                size: Size::of(solids),
            })
            .collect();
        let news: Vec<Kind> = (model.parts.iter())
            .map(|p| Kind {
                name: p.name.clone(),
                size: Size::of(p.bodies().map(|b| b.1)),
            })
            .collect();
        let to = partners(&olds, &news);
        let mut rows = Vec::new();
        for (k, partner) in to.iter().enumerate() {
            let part = partner.map(|(j, _)| &model.parts[j]);
            let fate = match partner {
                None => Fate::Gone,
                Some((j, _)) => {
                    let new: Vec<&Solid> = model.parts[*j].bodies().map(|b| b.1).collect();
                    let same = looks_same(&olds[k], &news[*j]) && same_solids(&shapes[k], &new);
                    let named = olds[k].name == news[*j].name;
                    // Of skins and curves nothing is known but that they
                    // are there.
                    let same = same || (olds[k].size.is_none() && news[*j].size.is_none());
                    match (same, named) {
                        (true, true) => Fate::Same,
                        (true, false) => Fate::Renamed,
                        _ if shapes[k].len() != new.len() => Fate::Refused,
                        _ => Fate::Changed,
                    }
                }
            };
            rows.push(PartRow {
                old: Some(self.docs[old[k]].session.cx.doc.meta.id.clone()),
                new: partner.map(|(j, _)| j),
                old_name: olds[k].name.clone(),
                new_name: part.map_or(String::new(), |p| p.name.clone()),
                fate,
            });
        }
        for (j, part) in model.parts.iter().enumerate() {
            if !rows.iter().any(|r| r.new == Some(j)) {
                rows.push(PartRow {
                    old: None,
                    new: Some(j),
                    old_name: String::new(),
                    new_name: part.name.clone(),
                    fate: Fate::New,
                });
            }
        }
        Ok(Compared {
            file: file_name(name),
            model,
            rows,
        })
    }

    /// The parts product `root` and those below it are made of that came from
    /// a file, each once.
    fn parts_from_files(&self, root: usize) -> Vec<usize> {
        let (mut seen, mut todo, mut out) = (vec![root], vec![root], Vec::new());
        while let Some(k) = todo.pop() {
            let doc = &self.docs[k].session.cx.doc;
            let Some(p) = doc.product() else {
                if !imported(&self.docs[k].session).is_empty() || has_skins(&self.docs[k].session) {
                    out.push(k);
                }
                continue;
            };
            let ids = p.document_ids().into_iter();
            for below in ids.filter_map(|id| self.index_permanent(id)) {
                if !seen.contains(&below) {
                    seen.push(below);
                    todo.push(below);
                }
            }
        }
        out.sort_unstable();
        out
    }

    /// The solids part `i` was given by its file.
    fn solids_of(&self, i: usize) -> Vec<Solid> {
        let doc = &self.docs[i].session.cx.doc;
        let ids = imported(&self.docs[i].session).into_iter();
        let solids = ids.filter_map(|id| match &doc.feature(id)?.kind {
            FeatureKind::DatumSolid(x) => x.solid.solid().ok(),
            _ => None,
        });
        solids.collect()
    }

    // ---- taking over -----------------------------------------------------------------

    /// Takes over the rows `taken` of `c`, and the places of all instances.
    fn renew(&mut self, c: &Compared, taken: &[usize]) -> Result<Vec<String>, String> {
        let root = (self.active)
            .filter(|&i| self.docs[i].session.cx.doc.is_product())
            .ok_or_else(|| self.say("err_pnv_product"))?;
        let is_taken = |k: usize| taken.contains(&k);
        // The document of every part of the file, as far as it has one here.
        let mut links: Vec<Option<Link>> = vec![None; c.model.parts.len()];
        for r in &c.rows {
            if let (Some(id), Some(j)) = (&r.old, r.new) {
                let i = self.index_permanent(id);
                let i = i.ok_or_else(|| self.words("err_pnv_missing", &r.old_name))?;
                links[j] = Some(link_of(&self.docs[i].session, LinkKind::Part));
            }
        }
        let gone: HashSet<&str> = (c.rows.iter().enumerate())
            .filter(|(k, r)| r.fate == Fate::Gone && is_taken(*k))
            .filter_map(|(_, r)| r.old.as_deref())
            .collect();
        let levels = self.levels(root, &c.model, &links);
        for level in &levels {
            if self.docs[level.product].session.read_only().is_some() {
                let name = &self.docs[level.product].session.cx.doc.state.name;
                return Err(self.words("err_pnv_read_only", name));
            }
        }
        let mut done = Vec::new();
        // New parts first: one that cannot be stored changes nothing.
        let mut made = Vec::new();
        for (k, r) in c.rows.iter().enumerate() {
            let (Fate::New, Some(j)) = (r.fate, r.new) else {
                continue;
            };
            if is_taken(k) {
                let part = &c.model.parts[j];
                let s = self.part_from(&c.file, part);
                made.push((j, s.map_err(|e| self.words(e.key, &e.detail))?));
            }
        }
        for (j, s) in made {
            links[j] = Some(link_of(&s, LinkKind::Part));
            self.insert_inactive(s);
            done.push(self.words("pnv_done_new", &c.model.parts[j].name));
        }
        let assemblies = self.product_links(&c.model, &levels, &links);
        let moved = self.place_all(root, &c.model, &levels, (&links, &assemblies), &gone);
        done.push(self.words("pnv_done_places", &moved.to_string()));
        for r in c.rows.iter().filter(|r| r.fate == Fate::Gone) {
            if r.old.as_deref().is_some_and(|id| gone.contains(id)) {
                done.push(self.words("pnv_done_gone", &r.old_name));
            }
        }
        for (k, r) in c.rows.iter().enumerate() {
            let (Fate::Changed, Some(id), Some(j)) = (r.fate, &r.old, r.new) else {
                continue;
            };
            if is_taken(k) {
                done.push(self.renew_part(root, id, &c.file, &c.model.parts[j]));
            }
        }
        Ok(done)
    }

    /// Puts the solids of `part` in the place of those of document `id`, a step
    /// of its own there; says in words what came of it.
    fn renew_part(&mut self, root: usize, id: &str, file: &str, part: &step::Part) -> String {
        let Some(i) = self.index_permanent(id) else {
            return self.words("err_pnv_missing", &part.name);
        };
        let s = &mut self.docs[i].session;
        let name = s.cx.doc.state.name.clone();
        if s.read_only().is_some() {
            return self.words("err_pnv_read_only", &name);
        }
        s.cx.exit_sketch();
        let ids = imported(s);
        let mut trial = s.cx.doc.without_history();
        let mut lost = 0;
        let tried = in_order(&s.cx.doc, &ids, part)
            .into_iter()
            .try_for_each(|(id, solid)| {
                let kind = datum_of(file, solid).map_err(|e| (e.key, e.detail))?;
                lost += (trial.replace_solid(id, kind)).map_err(|e| (e.key, String::new()))?;
                Ok(())
            });
        if let Err((key, detail)) = tried {
            let why: String = self.words(key, &detail);
            return format!("{name}: {why}");
        }
        let looks: Vec<_> = (in_order(&s.cx.doc, &ids, part).iter())
            .filter_map(|(id, solid)| {
                let mut bodies = part.bodies();
                let of = bodies.find(|b| std::ptr::eq(b.1, *solid))?;
                Some((*id, of.2.clone()))
            })
            .collect();
        s.cx.doc.checkpoint();
        s.cx.doc.state = trial.state;
        for (id, look) in &looks {
            paint(&mut s.cx.doc, *id, look);
        }
        s.refresh();
        let after = self.depth_of(i);
        self.link_steps(root, i, after - 1);
        let faults = self.docs[i].session.cx.build.failures();
        let mut out = self.words("pnv_done_changed", &name);
        out = out.replace("{lost}", &lost.to_string());
        if faults > 0 {
            out.push(' ');
            out.push_str(&self.words("pnv_done_faults", &faults.to_string()));
        }
        out
    }

    /// The products of the file against those here, from the top down, as far
    /// as they are the same: a part by its document, a product by its name, or
    /// because only one is left on both sides.
    fn levels(&self, root: usize, model: &step::Model, links: &[Option<Link>]) -> Vec<Level> {
        let mut out: Vec<Level> = Vec::new();
        let mut todo = vec![(root, None::<ComponentId>, 0usize)];
        while let Some((k, parent, a)) = todo.pop() {
            if out.iter().any(|l| (l.product, l.parent) == (k, parent)) {
                continue;
            }
            let Some(p) = self.docs[k].session.cx.doc.product() else {
                continue;
            };
            let here = p.children(parent).unwrap_or(&[]);
            let assembly = &model.assemblies[a];
            let pairs = self.level_pairs(p, here, assembly, model, links);
            for (child, c) in assembly.children.iter().zip(&pairs) {
                let (step::Of::Assembly(b), Some(c)) = (child.of, c) else {
                    continue;
                };
                let source = here.iter().find(|x| x.id == *c).map(|x| &x.source);
                match source {
                    Some(Source::Component { .. }) => todo.push((k, Some(*c), b)),
                    Some(Source::Document(id)) => {
                        todo.extend(self.index_permanent(id).map(|below| (below, None, b)));
                    }
                    None => {}
                }
            }
            let gone = here.iter().map(|c| c.id);
            out.push(Level {
                product: k,
                parent,
                assembly: a,
                gone: gone.filter(|c| !pairs.contains(&Some(*c))).collect(),
                pairs,
            });
        }
        out
    }

    fn level_pairs(
        &self,
        p: &Product,
        here: &[Component],
        assembly: &step::Assembly,
        model: &step::Model,
        links: &[Option<Link>],
    ) -> Vec<Option<ComponentId>> {
        let is_product = |c: &Component| match c.document() {
            None => true,
            Some(id) => p.link(id).is_some_and(|l| l.kind == LinkKind::Product),
        };
        let fits = |child: &step::Child, c: &Component| match child.of {
            step::Of::Part(j) => {
                let id = links[j].as_ref().map(|l| l.id.as_str());
                id.is_some() && c.document() == id
            }
            step::Of::Assembly(b) => {
                is_product(c) && p.reference_name(c) == model.assemblies[b].name
            }
        };
        let mut pairs: Vec<Option<ComponentId>> = vec![None; assembly.children.len()];
        let mut free: Vec<&Component> = here.iter().collect();
        // By their names first, then the nearest one of the same kind.
        for (child, pair) in assembly.children.iter().zip(&mut pairs) {
            let named = |c: &&Component| c.instance == child.name.trim() && fits(child, c);
            if let Some(at) = free.iter().position(named) {
                *pair = Some(free.remove(at).id);
            }
        }
        for (child, pair) in assembly.children.iter().zip(&mut pairs) {
            if pair.is_some() {
                continue;
            }
            let away = |c: &Component| {
                let at = glam::DVec3::from_array(c.placement.translation);
                at.distance(child.placement.translation)
            };
            let alike = (free.iter().enumerate()).filter(|(_, c)| fits(child, c));
            let nearest = alike.min_by(|a, b| away(a.1).total_cmp(&away(b.1)));
            if let Some(at) = nearest.map(|(at, _)| at) {
                *pair = Some(free.remove(at).id);
            }
        }
        // One product left on both sides was given another name.
        let left: Vec<usize> = (assembly.children.iter().enumerate())
            .filter(|(k, c)| pairs[*k].is_none() && matches!(c.of, step::Of::Assembly(_)))
            .map(|(k, _)| k)
            .collect();
        let others: Vec<&&Component> = free.iter().filter(|c| is_product(c)).collect();
        if let ([one], [other]) = (&left[..], &others[..]) {
            pairs[*one] = Some(other.id);
        }
        pairs
    }

    /// The document of every assembly of the file: the one it is here, or a new
    /// one when something of it is wanted.
    fn product_links(
        &mut self,
        model: &step::Model,
        levels: &[Level],
        links: &[Option<Link>],
    ) -> Vec<Option<Link>> {
        let mut out: Vec<Option<Link>> = vec![None; model.assemblies.len()];
        for l in levels.iter().filter(|l| l.parent.is_none()) {
            out[l.assembly] = Some(link_of(&self.docs[l.product].session, LinkKind::Product));
        }
        // Those a component of its own here is have no document, and need none.
        let known: HashSet<usize> = levels.iter().map(|l| l.assembly).collect();
        // New ones only below what is here: what nothing new uses is not made.
        let mut wanted: HashSet<usize> = HashSet::new();
        let mut todo: Vec<usize> = known.iter().copied().collect();
        while let Some(a) = todo.pop() {
            for c in &model.assemblies[a].children {
                if let step::Of::Assembly(b) = c.of {
                    if !known.contains(&b) && wanted.insert(b) {
                        todo.push(b);
                    }
                }
            }
        }
        for a in post_order(&model.assemblies) {
            let children = &model.assemblies[a].children;
            let holds = children.iter().any(|c| match c.of {
                step::Of::Part(j) => links[j].is_some(),
                step::Of::Assembly(b) => out[b].is_some(),
            });
            if !wanted.contains(&a) || !holds {
                continue;
            }
            let mut s = self.fresh_product();
            s.cx.doc.state.name = model.assemblies[a].name.clone();
            if let Some(p) = s.cx.doc.product_mut() {
                fill_product(p, children, links, &out);
            }
            s.cx.doc.mark_saved();
            out[a] = Some(link_of(&s, LinkKind::Product));
            self.insert_inactive(s);
        }
        out
    }

    /// Gives the instances of every level the places of the file, puts in what
    /// is new and takes out what is `gone`; how many were moved. The step of the
    /// product `root` is the first, those of the others are linked to it.
    fn place_all(
        &mut self,
        root: usize,
        model: &step::Model,
        levels: &[Level],
        (links, assemblies): (&[Option<Link>], &[Option<Link>]),
        gone: &HashSet<&str>,
    ) -> usize {
        let mut products: Vec<usize> = levels.iter().map(|l| l.product).collect();
        products.sort_unstable_by_key(|k| (*k != root, *k));
        products.dedup();
        let mut moved = 0;
        for k in products {
            let doc = &mut self.docs[k].session.cx.doc;
            let Some(before) = doc.product().cloned() else {
                continue;
            };
            let mut p = before.clone();
            for level in levels.iter().filter(|l| l.product == k) {
                let children = &model.assemblies[level.assembly].children;
                let mut new = Vec::new();
                for (child, pair) in children.iter().zip(&level.pairs) {
                    let place = Placement::from_transform(&child.placement);
                    let there = match pair {
                        Some(c) => p.component_mut(*c),
                        None => None,
                    };
                    match there {
                        Some(c) if near(&c.placement, &place) => {}
                        Some(c) => {
                            c.placement = place;
                            moved += 1;
                        }
                        None => new.push(child.clone()),
                    }
                }
                fill_under(&mut p, level.parent, &new, links, assemblies);
                for c in &level.gone {
                    let id = p.component(*c).and_then(Component::document);
                    if id.is_some_and(|id| gone.contains(id)) {
                        p.remove(*c);
                    }
                }
            }
            if p == before {
                continue;
            }
            doc.checkpoint();
            if let Some(now) = doc.product_mut() {
                *now = p;
            }
            self.docs[k].session.product_edited(None);
            let after = self.depth_of(k);
            self.link_steps(root, k, after - 1);
        }
        moved
    }

    /// The constraints of the product in front that do not hold any more.
    fn no_longer_hold(&self) -> Option<String> {
        let i = self.active?;
        let all = unsatisfied(&self.docs[i].session.cx);
        (!all.is_empty()).then(|| self.words("pnv_done_constraints", &all))
    }
}

/// The solids a part was given by a file, in the order of its features.
fn imported(s: &crate::session::Session) -> Vec<FeatureId> {
    let all = s.cx.doc.state.features.iter();
    let solids = all.filter(|f| matches!(&f.kind, FeatureKind::DatumSolid(x) if x.link.is_none()));
    solids.map(|f| f.id).collect()
}

fn has_skins(s: &crate::session::Session) -> bool {
    let mut all = s.cx.doc.state.features.iter();
    all.any(|f| matches!(f.kind, FeatureKind::DatumShape(_)))
}

/// Are the solids of two parts the same material, one by one, in any order?
fn same_solids(old: &[Solid], new: &[&Solid]) -> bool {
    let mut free: Vec<&Solid> = new.to_vec();
    old.len() == new.len()
        && old.iter().all(|a| {
            let at = free
                .iter()
                .position(|b| crate::shape_compare::same_material(a, b));
            at.map(|at| free.remove(at)).is_some()
        })
}

/// The solid of `part` for each of the features `ids`: by the name of its body
/// where the names tell, else in their order.
fn in_order<'a>(
    doc: &crate::doc::Document,
    ids: &[FeatureId],
    part: &'a step::Part,
) -> Vec<(FeatureId, &'a Solid)> {
    let bodies: Vec<(Option<&str>, &Solid)> = part.bodies().map(|b| (b.0, b.1)).collect();
    let name_of = |id: FeatureId| {
        let body = doc.body_of(id)?;
        doc.feature(body).map(|f| f.name.as_str())
    };
    let named: Option<Vec<_>> = (ids.iter())
        .map(|id| {
            let name = name_of(*id)?;
            let mut alike = bodies.iter().filter(|b| b.0 == Some(name));
            let one = alike.next().filter(|_| alike.next().is_none())?;
            Some((*id, one.1))
        })
        .collect();
    let in_file = || ids.iter().copied().zip(bodies.iter().map(|b| b.1));
    named.unwrap_or_else(|| in_file().collect())
}

/// Two places that are one but for the digits of the file.
fn near(a: &Placement, b: &Placement) -> bool {
    let (Some(a), Some(b)) = (a.transform(), b.transform()) else {
        return false;
    };
    let mut turned = a.rot.to_cols_array().into_iter().zip(b.rot.to_cols_array());
    a.translation.distance(b.translation) <= 1e-6 && turned.all(|(x, y)| (x - y).abs() <= 1e-9)
}

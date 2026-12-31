// SPDX-License-Identifier: AGPL-3.0-or-later
//! File > Open of a foreign file (docs/design/import.md): the front end read
//! an STL, STEP or IGES file and hands its bytes here.
//!
//! - STL, or the path file of a printer: a new part
//!   named after the file, with the Import Mesh dialog open
//!   on the mesh (its unit).
//! - STEP with one part: a new part named after the product, holding the
//!   solid as `Solid.1`; several solids are bodies side by side, with the
//!   names the file gives them. Skins, curves and points that are no solid
//!   go into geometrical sets of the part (import_loose.rs).
//! - STEP with an assembly: a new product named after the root product,
//!   with one new part document per part (each holding its `Solid.1`,
//!   with the material the file names when the library knows it), one
//!   new product document per sub-product, and one instance per
//!   occurrence named as the file names it, placed as the file places it.
//!   The new documents are unsaved: Save of the product stores them
//!   beside it.
//!
//! A file that cannot be read opens nothing and shows a notice naming why.
//! A file that opens replaces the untouched start part
//! ([`Workspace::untouched_start`]), as a native file does.

use super::assembly::link_of;
use super::{DocumentId, Workspace};
use crate::import::{step, FileKind, ImportError};
use crate::import_loose;
use crate::product::{LinkKind, Placement};
use crate::session::Session;
use crate::session_import::{add_bodies, datum_of, problem};

impl Workspace {
    /// The front end read the foreign file `name` (its location or file
    /// name) for File > Open: it opens as new documents. False, with a
    /// notice, when it could not be read.
    pub fn open_foreign(&mut self, name: &str, bytes: &[u8]) -> bool {
        let start = self.untouched_start();
        let done = match FileKind::of_name(name) {
            Some(FileKind::Mesh | FileKind::Path) => self.open_mesh(name, bytes),
            Some(kind @ (FileKind::Step | FileKind::Iges | FileKind::Idf)) => {
                self.open_step(kind, name, bytes)
            }
            None => Err(ImportError::new(
                crate::import::refusal(name),
                crate::session_import::file_name(name),
            )),
        };
        match done {
            Ok(_) => {
                self.retire_start(start);
                true
            }
            Err(e) => {
                let (key, p) = problem(e);
                let h = self.holder_mut();
                h.give_notice(key, Some(p));
                false
            }
        }
    }

    /// The front end read a foreign file for File > Import: into the part
    /// that asked for it.
    pub fn import_file(&mut self, name: &str, bytes: &[u8]) -> bool {
        if crate::product_file::waits(self.holder().active_id()) {
            return self.product_file(name, bytes);
        }
        self.file_session().import_file(name, bytes)
    }

    /// A script sends a file that no document asked for (`Session::takes_file`
    /// of the active one says that it takes it).
    pub fn import_sent(&mut self, name: &str, bytes: &[u8]) -> bool {
        // To the active document: the one that asked for a file last may be
        // another, and would take it unseen.
        let asked = self.file_doc.take();
        let done = self.import_file(name, bytes);
        self.file_doc = asked;
        done
    }

    fn open_mesh(&mut self, name: &str, bytes: &[u8]) -> Result<DocumentId, ImportError> {
        // Read first: a file that is no mesh opens nothing.
        let (data, note) = crate::session_import::mesh_of(name, bytes)?;
        let mut s = self.fresh_part();
        s.cx.doc.state.name = crate::import::stem(name);
        s.cx.doc.mark_saved();
        let id = self.insert(s);
        if let Some(s) = self.active_mut() {
            s.import_mesh(data)?;
            if let Some((key, p)) = note.map(problem) {
                s.give_notice(key, Some(p));
            }
        }
        Ok(id)
    }

    fn open_step(
        &mut self,
        kind: FileKind,
        name: &str,
        bytes: &[u8],
    ) -> Result<DocumentId, ImportError> {
        let (model, note) =
            crate::session_import::read_brep(kind, bytes, name, &self.holder().cx.options)?;
        self.open_model(name, model, note)
    }

    /// A new part of `part` of file `name`; it is not in the workspace yet.
    pub(super) fn part_from(
        &mut self,
        name: &str,
        part: &step::Part,
    ) -> Result<Session, ImportError> {
        let mut s = self.fresh_part();
        s.cx.doc.state.name = part.name.clone();
        // A material the file names and the library knows becomes the
        // part's; its colour is then not painted again as the solid's.
        let material = part
            .look
            .material
            .as_deref()
            .and_then(|n| s.cx.library.find(n));
        let mut looks: Vec<_> = part.bodies().map(|b| b.2.clone()).collect();
        if let Some(m) = &material {
            crate::material::apply(&mut s.cx.doc, &[crate::material::Target::Part], Some(m));
            let alike = looks.iter_mut().filter(|l| l.body == Some(m.color));
            alike.for_each(|l| l.body = None);
        }
        let bodies = part.bodies().zip(&looks).map(|(b, look)| (b.0, b.1, look));
        add_bodies(&mut s.cx.doc, name, bodies)?;
        let loose = import_loose::of_parts(name, std::slice::from_ref(part))?;
        import_loose::add(&mut s.cx.doc, None, loose);
        s.cx.doc.mark_saved();
        s.refresh();
        Ok(s)
    }

    /// Opens what was read from file `name` as new documents.
    pub(super) fn open_model(
        &mut self,
        name: &str,
        model: step::Model,
        note: Option<ImportError>,
    ) -> Result<DocumentId, ImportError> {
        if model.instances.is_empty() {
            let mut s = match model.parts.first() {
                Some(p) => self.part_from(name, p)?,
                None => return Err(ImportError::new("err_step_no_solid", String::new())),
            };
            if model.parts.len() > 1 {
                // Several solids with no product: all in the one part, each
                // in a body of its own.
                for (own, solid, look) in model.parts[1..].iter().flat_map(|p| p.bodies()) {
                    let kind = datum_of(name, solid)?;
                    let id = s.cx.doc.add_body_of(own, "Solid", kind);
                    crate::session_import::paint(&mut s.cx.doc, id, look);
                }
                let loose = import_loose::of_parts(name, &model.parts[1..])?;
                import_loose::add(&mut s.cx.doc, None, loose);
                s.cx.doc.mark_saved();
                s.refresh();
            }
            remark(&mut s, note);
            return Ok(self.insert(s));
        }
        // Every part first: a part that cannot be stored opens nothing.
        let mut sessions = Vec::new();
        for p in &model.parts {
            sessions.push(self.part_from(name, p)?);
        }
        let mut links = Vec::new();
        for s in sessions {
            links.push(Some(link_of(&s, LinkKind::Part)));
            self.insert_inactive(s);
        }
        // Sub-products become product documents of their own, below the
        // ones that hold them (one
        // product per sub-assembly).
        let n = model.assemblies.len();
        let mut product_links: Vec<Option<crate::product::Link>> = vec![None; n];
        let mut product = self.fresh_product();
        for a in post_order(&model.assemblies) {
            if a == 0 {
                product.cx.doc.state.name = model.assemblies[0].name.clone();
                if let Some(p) = product.cx.doc.product_mut() {
                    fill_product(p, &model.assemblies[0].children, &links, &product_links);
                }
                continue;
            }
            let mut s = self.fresh_product();
            s.cx.doc.state.name = model.assemblies[a].name.clone();
            if let Some(p) = s.cx.doc.product_mut() {
                fill_product(p, &model.assemblies[a].children, &links, &product_links);
            }
            s.cx.doc.mark_saved();
            product_links[a] = Some(link_of(&s, LinkKind::Product));
            self.insert_inactive(s);
        }
        if model.assemblies.is_empty() {
            product.cx.doc.state.name = model.name.clone();
            if let Some(p) = product.cx.doc.product_mut() {
                for i in &model.instances {
                    if let Some(link) = links[i.part].clone() {
                        p.insert_document(None, link, Placement::from_transform(&i.placement));
                    }
                }
            }
        }
        product.cx.doc.mark_saved();
        remark(&mut product, note);
        let id = self.insert(product);
        self.sync_products();
        Ok(id)
    }
}

/// Says in `s` what the import left out or healed.
fn remark(s: &mut Session, note: Option<ImportError>) {
    if let Some(note) = note {
        let (key, p) = problem(note);
        s.give_notice(key, Some(p));
    }
}

/// The assemblies in an order where every sub-product comes before the
/// products that hold it (the root, index 0, last); one shared by several
/// products once.
pub(super) fn post_order(assemblies: &[step::Assembly]) -> Vec<usize> {
    fn visit(a: usize, all: &[step::Assembly], seen: &mut Vec<bool>, out: &mut Vec<usize>) {
        if seen[a] {
            return;
        }
        seen[a] = true;
        for c in &all[a].children {
            if let step::Of::Assembly(b) = c.of {
                visit(b, all, seen, out);
            }
        }
        out.push(a);
    }
    let mut seen = vec![false; assemblies.len()];
    let mut out = Vec::new();
    if !assemblies.is_empty() {
        visit(0, assemblies, &mut seen, &mut out);
    }
    out
}

/// The instances of one assembly of the file in product `p`: each part or
/// sub-product document placed as the file places it, named as the file
/// names it when that name is free among its siblings.
pub(super) fn fill_product(
    p: &mut crate::product::Product,
    children: &[step::Child],
    parts: &[Option<crate::product::Link>],
    products: &[Option<crate::product::Link>],
) {
    fill_under(p, None, children, parts, products);
}

/// [`fill_product`] below component `parent` of the product's own. A child
/// whose document is not given is left out.
pub(super) fn fill_under(
    p: &mut crate::product::Product,
    parent: Option<crate::product::ComponentId>,
    children: &[step::Child],
    parts: &[Option<crate::product::Link>],
    products: &[Option<crate::product::Link>],
) {
    for c in children {
        let link = match c.of {
            step::Of::Part(i) => parts.get(i).cloned().flatten(),
            step::Of::Assembly(j) => products.get(j).cloned().flatten(),
        };
        let Some(link) = link else { continue };
        let Some(id) = p.insert_document(parent, link, Placement::from_transform(&c.placement))
        else {
            continue;
        };
        let name = c.name.trim();
        let taken =
            (p.children(parent).unwrap_or(&[]).iter()).any(|x| x.id != id && x.instance == name);
        if !name.is_empty() && !taken {
            if let Some(x) = p.component_mut(id) {
                x.instance = name.to_owned();
            }
        }
    }
}

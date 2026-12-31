// SPDX-License-Identifier: AGPL-3.0-or-later
//! Products in the workspace (docs/design/assembly.md): the structure
//! commands (New Component, New Product, New Part, Existing Component,
//! Delete of a component), finding the documents a product points to,
//! resolving what its components look like, the product's specification
//! tree, and Save of a product with the documents it points to.
//!
//! A product refers to documents by their permanent id
//! (`FileMeta::id`). A referenced document is a document of the
//! workspace like any other (it is listed in the Window menu and can be
//! made active to edit it); what a component shows is that document's
//! solids moved by the component's placement, taken again whenever the
//! document changes. A document that is not open is looked for by the
//! front end (`FileRequest::Find`): first where the product's path hint
//! says, then among the files next to the product, by id.

use super::about::Abouts;
use super::disk::Place;
use super::placed::{place, Wanted};
use super::{DocumentId, Workspace};
use crate::absent::{Absent, Why};
use crate::analysis_placed::{names_of, Names};
use crate::asm_constraint::ConstraintId;
use crate::asm_datum::{Data, Datum};
use crate::asm_flexible::{local_of, Inner, Paths};
use crate::build::Shape;
use crate::command::{FileRequest, SelItem};
use crate::component_state::{State as Counted, Weights};
use crate::doc::FeatureId;
use crate::graphics::FaceLook;
use crate::product::{
    self, component_of, part_id, view_id, ComponentId, Link, LinkKind, Product, Source,
};
use crate::product_lines::Names as RowNames;
use crate::session::Session;
use crate::unloaded::CardBox;
use crate::variant::{document_of, Lost};
use kangal_kernel::transform::Transform;
use std::collections::{BTreeMap, BTreeSet, HashMap, VecDeque};

#[path = "workspace_absent.rs"]
mod absent;
#[path = "workspace_assembly_commands.rs"]
mod commands;
#[path = "workspace_cuts.rs"]
mod cuts;
#[path = "workspace_assembly_find.rs"]
mod find;
#[path = "workspace_component_info.rs"]
mod info;
#[path = "workspace_assembly_insert.rs"]
mod insert;
#[path = "workspace_assembly_save.rs"]
mod save;
#[path = "workspace_assembly_session.rs"]
mod session;
#[path = "workspace_assembly_tree.rs"]
mod tree;
#[path = "workspace_assembly_walk.rs"]
mod walk;

pub use info::ComponentInfo;

/// The commands that build a product's structure; the workspace runs them
/// (they make and open documents).
pub fn is_structure_command(id: &str) -> bool {
    matches!(
        id,
        "asm_new_component"
            | "asm_new_product"
            | "asm_new_part"
            | "asm_existing_component"
            | "asm_take_found"
    )
}

/// What became of a component's document when the product was resolved.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum Status {
    /// Shown: its document is open (or it is a component of the
    /// product's own).
    Loaded,
    /// Not loaded, by choice: its document is not opened and its box is
    /// drawn (unloaded.rs).
    Unloaded,
    /// Its document is not open; the front end is looking for its file.
    Searching,
    /// Its document is not open and its file was not found: where it was
    /// looked for.
    Missing(String),
    /// It is a product that contains the product holding it: not shown.
    Cycle,
    /// The row of its table or its version it is to show is not there, and
    /// what it was called.
    Lost(Lost, String),
}

/// What a product's view shows (`Session::assembly`): the solids of its
/// components, placed, and the state of each component.
#[derive(Default)]
pub struct View {
    pub shapes: Vec<Shape>,
    /// What each of `shapes` was made from.
    wanted: Vec<Wanted>,
    pub looks: Vec<Vec<FaceLook>>,
    /// The state of each component of the document (nested ones of its
    /// own included).
    pub states: Vec<(ComponentId, Status)>,
    /// The instance names of the leaf parts of sub-product documents, by
    /// part (`product::part_id`).
    pub part_names: Vec<(u64, String)>,
    /// The material of each solid that has one, by its shown id.
    pub materials: Vec<(FeatureId, crate::material::Material)>,
    /// The parts (`product::part_id`) Hide/Show hides, here or in the
    /// document of a sub-product: neither drawn nor picked.
    pub hidden: BTreeSet<u64>,
    /// Where each of `shapes` comes from (an analysis of the product).
    pub origins: Vec<Origin>,
    /// The shapes with holes drilled in the product, the parts that have them
    /// (`Cutters::cut`) and the mass that is gone with them, kg.
    drilled: Vec<crate::product_cuts::Drilled>,
    cut: HashMap<Vec<ComponentId>, Vec<usize>>,
    pub lighter: f64,
    /// The products in it that weigh by what they hold: the document, where it
    /// is and the component that shows it.
    pub(super) inside: Vec<(String, Transform, ComponentId)>,
    /// The boxes of the components that are not loaded.
    pub boxes: Vec<CardBox>,
    /// What the view was made from: redone when it changes.
    key: Option<Key>,
}

impl View {
    /// The solids of the part at `path` in its own frame, when this product
    /// has drilled it.
    pub(super) fn cut_part(&self, path: &[ComponentId]) -> Option<Vec<&Shape>> {
        let at = self.cut.get(path)?;
        Some(at.iter().map(|&k| &self.wanted[k].shape).collect())
    }

    /// Is there a drilled part below the instance at `path`?
    pub(super) fn cuts_below(&self, path: &[ComponentId]) -> bool {
        self.cut.keys().any(|k| k.starts_with(path))
    }
}

/// Where a solid of a product's view comes from.
#[derive(Clone, Debug)]
pub struct Origin {
    /// The components from the product down to the part.
    pub path: Vec<ComponentId>,
    /// Their instance names, `Pump.1\Flange.2`.
    pub name: String,
    /// The permanent id of the part, and the body in it.
    pub part: String,
    pub body: FeatureId,
    /// The place of the part in the product.
    pub at: Transform,
    /// Hidden here or in the document of a sub-product.
    pub hidden: bool,
    /// The names of the features of the part.
    pub names: Names,
}

/// The product and every document it was resolved from, with the
/// serial and generation of each (a change of either is a change of what
/// is shown).
type Key = (Product, Vec<(String, Option<(u64, u64)>)>, Vec<Status>);

/// A document the front end is looking for.
#[derive(Clone, Debug)]
pub(super) struct Finding {
    pub(super) id: String,
    pub(super) name: String,
    pub(super) candidates: Vec<String>,
    pub(super) folder: Option<String>,
}

/// The workspace's assembly state.
#[derive(Default)]
pub(crate) struct State {
    /// Documents to look for, in order, and the one looked for now.
    pub(super) finds: VecDeque<Finding>,
    pub(super) finding: Option<Finding>,
    /// The documents of `finds` read with the one being looked for, to be
    /// opened with it (workspace_load.rs).
    pub(super) ahead: std::cell::RefCell<Vec<super::load::Read>>,
    /// The ids of `finds` and `finding`. One that was found leaves the
    /// list: when its document is closed and a product, drawing or analysis
    /// that shows it is opened again, it is looked for again.
    pub(super) asked: BTreeSet<String>,
    /// Ids looked for and not found, with where.
    pub(super) not_found: BTreeMap<String, String>,
    /// Of those, the ones in whose place another document lies: where
    /// (workspace_not_loaded.rs).
    pub(super) others: std::cell::RefCell<BTreeMap<String, String>>,
    /// Of those, the ones several files hold that differ: where
    /// (workspace_load.rs).
    pub(super) several: std::cell::RefCell<BTreeMap<String, Vec<String>>>,
    /// The components that wait for such documents (workspace_take_found.rs).
    pub(super) taking: Option<super::take_found::Taking>,
    /// Of the ids looked for, the ones whose file lies on another computer
    /// of a network, where it was not looked for: where
    /// (workspace_elsewhere.rs).
    pub(super) elsewhere: BTreeMap<String, String>,
    /// What was read while documents were looked for, for the ones that
    /// still wait.
    pub(super) read: std::cell::RefCell<super::load::Seen>,
    /// Saves to do, in order: the document and where.
    /// `true`: a document never stored, saved next to the product, where
    /// no file may be replaced (`FileRequest::SaveNew`).
    saves: VecDeque<(DocumentId, Option<String>, bool)>,
    /// The document whose queued save the front end is doing now.
    saving: Option<DocumentId>,
    /// A product saved for the first time: once it is stored, its new
    /// documents are saved next to it and it is saved again with their
    /// paths.
    first_save: Option<DocumentId>,
    /// Existing Component: the document and the component of its own the
    /// chosen files go into.
    inserting: Option<(DocumentId, Option<ComponentId>)>,
    /// New Part, New Product, New Component or Existing Component waiting
    /// for the product to go into (nothing was selected).
    awaiting: Option<&'static str>,
    /// The documents loaded or made for a product (found, inserted, New
    /// Part): closed with the last product that uses them, unless changed.
    pub(crate) loaded: BTreeSet<DocumentId>,
}

impl State {
    /// A file dialog was closed or a file could not be written: the save
    /// chain and the insertion stop.
    pub(crate) fn file_stopped(&mut self) {
        self.saves.clear();
        self.saving = None;
        self.first_save = None;
        self.inserting = None;
        self.taking = None;
        self.awaiting = None;
    }
}

/// One row of a product's specification tree (`Workspace::product_tree`).
#[derive(Clone, Debug, PartialEq)]
pub struct ProductRow {
    pub depth: usize,
    pub kind: RowKind,
    /// `Bracket (Bracket.1)`, the product's name, or a feature's name.
    pub text: String,
    /// The component of the active document the row stands for: clicking
    /// selects it, Rename and Delete act on it.
    pub component: Option<ComponentId>,
    /// The document a double-click makes active.
    pub document: Option<DocumentId>,
    /// Why the component is not shown, in words.
    pub problem: Option<String>,
    /// Fix Component: the row shows an anchor.
    pub fixed: bool,
    /// The active product (underlined): the product at the
    /// top, or the sub-product a double-click made active.
    pub active: bool,
    /// Hidden by Hide/Show, itself or with what holds it.
    pub hidden: bool,
    /// A flexible sub-assembly (asm_flexible.rs).
    pub flexible: bool,
    /// The component ids from below `component` down to the row's part,
    /// inside a sub-product document.
    pub path: Vec<ComponentId>,
    /// The plane, line, axis or point the row stands for: a command that
    /// waits for an element of a component takes a click on it.
    pub datum: Option<Datum>,
    /// The names of a component, for a row that stands for one.
    pub names: Option<RowNames>,
}

impl ProductRow {
    /// The plane, axis or point the row stands for, as an element of the
    /// product.
    pub fn element(&self) -> Option<crate::asm_constraint::ElementRef> {
        Some(crate::asm_constraint::ElementRef {
            component: self.component?,
            path: self.path.clone(),
            name: self.datum?.into(),
        })
    }
}

/// Where in the tree the rows being listed are.
#[derive(Clone, Default)]
struct Under {
    /// The documents listed through (a cycle is cut there).
    visiting: Vec<String>,
    /// The component ids below the component of the root.
    path: Vec<ComponentId>,
    state: Counted,
}

/// What a row of the product tree is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum RowKind {
    /// The product at the top, or an instance of a product document.
    Product,
    /// An instance of a part document.
    Part,
    /// A component of a product's own (New Component).
    Component,
    /// A feature of a part shown below its instance (read-only).
    Feature {
        document: DocumentId,
        feature: FeatureId,
    },
    /// The node holding the product's constraints.
    Constraints,
    /// An assembly constraint: clicking selects it
    /// (`product::constraint_item`), a double-click edits it.
    Constraint {
        id: ConstraintId,
        /// The command that makes its kind (and names its icon).
        command: &'static str,
        /// `State::key`: satisfied, not_satisfied, conflicting, broken,
        /// inactive.
        state: &'static str,
    },
    /// A mechanism, a joint below it (kinematics/) or a kept way of looking
    /// (kept_looks.rs): a click selects it
    /// (`product::constraint_item`), a double-click runs `edit`.
    Kinematic {
        id: crate::kinematics::JointId,
        icon: &'static str,
        edit: &'static str,
    },
}

/// A constraint as `list_constraints` and tests read it.
#[derive(Clone, Debug, PartialEq)]
pub struct ConstraintInfo {
    pub id: ConstraintId,
    pub name: String,
    /// coincidence, contact, offset, angle, fix.
    pub kind: &'static str,
    /// Offset (mm) or Angle (radians) value.
    pub value: Option<f64>,
    pub orientation: Option<&'static str>,
    pub mode: Option<&'static str>,
    pub active: bool,
    /// `State::key`.
    pub state: &'static str,
    /// Why it is broken, in words.
    pub problem: Option<String>,
    /// The components it involves, by instance name.
    pub components: Vec<String>,
    /// The elements, as their names in their parts (JSON).
    pub elements: Vec<serde_json::Value>,
}

/// What holds the components a walk goes through: where it is, where a
/// flexible instance has its own components, and what counts of it.
#[derive(Clone, Copy)]
struct Held<'a> {
    at: Transform,
    inner: &'a [crate::asm_constraint::Member],
    state: Counted,
    /// Its mass, or that of what holds it, is typed.
    typed: bool,
    /// The colour of the outermost instance that has one, and what the
    /// instances leave of the faces, 0 to 1.
    color: Option<[u8; 3]>,
    left: f64,
}

impl Held<'_> {
    fn root() -> Held<'static> {
        Held {
            at: Transform::identity(),
            inner: &[],
            state: Counted::TOP,
            typed: false,
            color: None,
            left: 1.0,
        }
    }
}

/// Resolves a product: what it shows and the state of its components.
struct Walk<'a> {
    ws: &'a Workspace,
    by_id: HashMap<&'a str, usize>,
    build: bool,
    key: Vec<(String, Option<(u64, u64)>)>,
    wanted: Vec<Wanted>,
    looks: Vec<Vec<FaceLook>>,
    /// The solids shown so far of each part (`product::part_id`).
    counts: HashMap<u64, u64>,
    /// The leaf parts shown so far under each component of the root.
    leaves: HashMap<ComponentId, u64>,
    part_names: Vec<(u64, String)>,
    materials: Vec<(FeatureId, crate::material::Material)>,
    /// The component ids from below the component of the root down to
    /// the one being walked, and the parts found with theirs.
    trail: Vec<ComponentId>,
    /// The instance names from the root down.
    instances: Vec<&'a str>,
    origins: Vec<Origin>,
    boxes: Vec<CardBox>,
    /// The names of the features of each part document met.
    names: HashMap<usize, Names>,
    paths: Paths,
    /// The documents of the root's flexible components.
    inner: Inner,
    hidden: BTreeSet<u64>,
    /// The parts shown so far, and how they weigh.
    parts: Vec<u64>,
    weights: Weights,
    data: Data,
    cutters: cuts::Cutters<'a>,
    abouts: Abouts,
    /// `View::inside`.
    inside: Vec<(String, Transform, ComponentId)>,
    states: Vec<(ComponentId, Status)>,
    /// Links of the product's own whose document is not open.
    missing: Vec<Link>,
    /// What is not here, and why, for each part document looked at
    /// (workspace_absent.rs).
    absent: Vec<Absent>,
    looked_at: HashMap<usize, Option<Why>>,
    /// The documents being walked through (a product that holds one of
    /// them is a cycle).
    visiting: Vec<String>,
}

impl Workspace {
    // ---- reading ------------------------------------------------------------------------

    /// The open document whose permanent id is `id`.
    pub fn find_permanent(&self, id: &str) -> Option<DocumentId> {
        self.docs
            .iter()
            .find(|e| e.session.cx.doc.meta.id == id)
            .map(|e| e.id)
    }

    /// After a product closed: the documents it had loaded that no open
    /// product uses any more and that were not changed are closed too,
    /// that is, unloaded from the session.
    pub(super) fn unload_unreferenced(&mut self) {
        loop {
            let used: BTreeSet<&str> = self
                .docs
                .iter()
                .filter_map(|e| e.session.cx.doc.product())
                .flat_map(|p| {
                    let rest = p.resting_documents();
                    let ids = p.documents.iter().map(|l| l.id.as_str());
                    ids.filter(move |id| !rest.contains(id))
                })
                // What drawings and analyses show stays as well.
                .chain(
                    self.docs
                        .iter()
                        .flat_map(|e| e.session.cx.doc.shown_links())
                        .map(|l| document_of(&l.id)),
                )
                .collect();
            let gone = self.docs.iter().position(|e| {
                self.assembly.loaded.contains(&e.id)
                    && !e.session.cx.doc.is_modified()
                    && !used.contains(e.session.cx.doc.meta.id.as_str())
            });
            let Some(i) = gone else { return };
            let id = self.docs[i].id;
            self.assembly.loaded.remove(&id);
            self.remove(i);
        }
    }

    pub(super) fn index_permanent(&self, id: &str) -> Option<usize> {
        let is_it = |e: &(usize, &super::Entry)| e.1.session.cx.doc.meta.id == id;
        self.docs.every().find(is_it).map(|(i, _)| i)
    }

    /// The component of the active product a view id or a selection
    /// stands for.
    pub fn selected_components(&self) -> Vec<ComponentId> {
        let Some(s) = self.active() else {
            return Vec::new();
        };
        let Some(p) = s.cx.doc.product() else {
            return Vec::new();
        };
        let mut out = Vec::new();
        for item in &s.cx.selection {
            let id = match item {
                SelItem::Feature(f) | SelItem::Sub { feature: f, .. } => component_of(*f),
                _ => continue,
            };
            if p.component(id).is_some() && !out.contains(&id) {
                out.push(id);
            }
        }
        out
    }

    // ---- keeping products up to date -------------------------------------------------

    /// Brings what every open product shows up to date with the documents
    /// it points to, and asks the front end to find the documents that
    /// are not open. Cheap when nothing changed. Front ends need not call
    /// it: `take_file_request` and `run` do.
    pub fn sync_products(&mut self) {
        // Parts still computed beside the window (workspace_filling.rs) are
        // shown as far as they are; what changes or measures documents by
        // the geometry of others comes once they are whole.
        if self.fills() {
            self.hold_waiting(true);
            self.sync_in_context();
            self.sync_products_only();
            self.sync_bills();
            self.hold_waiting(false);
            return;
        }
        self.apply_part_number_edits();
        // Reuse Pattern changes a product before its view is made again.
        self.apply_reuse();
        self.apply_standard();
        self.apply_mirror();
        self.apply_flexible();
        self.apply_loading();
        self.apply_new_part();
        self.apply_stand_in();
        // Parts edited in context first: what changes in them is then in
        // the products' views in the same pass (in-context.md).
        self.sync_in_context();
        // Results pasted with a link follow their bodies (paste-special.md).
        self.sync_result_links();
        self.sync_products_only();
        if self.apply_cuts_into_files() {
            self.sync_products_only();
        }
        self.settle_versions();
        self.share_part_numbers();
        self.sync_bills();
        // Drawings follow the parts and products they show.
        self.sync_drawings();
        // Values an analysis or a design graph gives to the model.
        self.apply_design_changes();
        self.add_given_features();
        self.put_chain_results();
        self.sync_analyses();
        // Graphs follow the analyses they name.
        self.sync_graphs();
    }

    pub(super) fn sync_products_only(&mut self) {
        self.sync_variants();
        for i in 0..self.docs.places() {
            if !self.docs[i].session.cx.doc.is_product() {
                continue;
            }
            self.complete_flexible(i);
            // The documents not open are looked for first, so that the
            // states below say what became of them.
            for link in self.light_walk(i).1 {
                self.look_for(i, &link);
            }
            let (key, _, absent) = self.light_walk(i);
            // What a part is short of can change without its solids.
            let s = &mut self.docs[i].session;
            if s.cx.constraints.absent != absent {
                s.cx.constraints.absent = absent;
                s.generation += 1;
            }
            if self.docs[i].session.assembly.key.as_ref() != Some(&key) {
                let (view, paths, inner, data, weights, abouts, here, cut_notes) = {
                    let s = &self.docs[i].session;
                    let p = s.cx.doc.product().expect("a product");
                    let mut walk = Walk::new(self, &s.cx.doc.meta.id, true);
                    walk.cutters = cuts::Cutters::after(&s.assembly.drilled);
                    walk.cutters.into_product(p, Transform::identity());
                    walk.walk(p, &p.components, Held::root(), None);
                    let before = &s.assembly;
                    let mut cutters = std::mem::take(&mut walk.cutters);
                    let view = View {
                        shapes: place(&walk.wanted, &before.wanted, &before.shapes),
                        wanted: walk.wanted,
                        looks: walk.looks,
                        states: walk.states,
                        part_names: walk.part_names,
                        materials: walk.materials,
                        hidden: walk.hidden,
                        origins: walk.origins,
                        drilled: cutters.made(),
                        cut: cutters.cut,
                        lighter: cutters.lighter,
                        inside: walk.inside,
                        boxes: walk.boxes,
                        key: Some(key),
                    };
                    let (here, notes) = (cutters.here, cutters.notes);
                    (
                        view,
                        walk.paths,
                        walk.inner,
                        walk.data,
                        walk.weights,
                        walk.abouts,
                        here,
                        notes,
                    )
                };
                let followed = self.followed(i);
                let s = &mut self.docs[i].session;
                s.cx.build.shapes = view.shapes.clone();
                // Edited inside another product: that one's other parts.
                if let Some(scene) = &s.context {
                    s.cx.build.shapes.extend(scene.shapes.iter().cloned());
                }
                s.cx.constraints.paths = paths;
                s.cx.constraints.inner = inner;
                s.cx.constraints.data = data;
                s.cx.constraints.threads = abouts.threads;
                s.cx.constraints.parts = abouts.parts;
                s.cx.constraints.weights = weights;
                s.cx.constraints.here = here;
                s.cx.constraints.cut_notes = cut_notes;
                s.cx.constraints.followed = followed;
                s.cx.build.part_names = view.part_names.clone();
                s.cx.build.materials = view.materials.clone();
                s.cx.constraints.placed = view.key.as_ref().map(|k| k.0.clone());
                s.assembly = view;
                s.take_seams();
                crate::asm_constraint::refresh(&mut s.cx);
                s.generation += 1;
            }
        }
        self.gather_weld_metal();
    }

    /// The names of the documents product `i` links to that are not open.
    pub(super) fn missing_of(&self, i: usize) -> Vec<String> {
        let mut names = Vec::new();
        for link in self.light_walk(i).1 {
            if !names.contains(&link.name) {
                names.push(link.name);
            }
        }
        names
    }

    /// What product `i` is resolved from (its key) and its links whose
    /// documents are not open, without making its shapes; and what of it is
    /// not here.
    pub(super) fn light_walk(&self, i: usize) -> (Key, Vec<Link>, Vec<Absent>) {
        let s = &self.docs[i].session;
        let p = s.cx.doc.product().expect("a product");
        let mut walk = Walk::new(self, &s.cx.doc.meta.id, false);
        walk.walk(p, &p.components, Held::root(), None);
        let states = walk.states.iter().map(|s| s.1.clone()).collect();
        ((p.clone(), walk.key, states), walk.missing, walk.absent)
    }

    /// Queues a save (Save Management): document `doc` at `location`
    /// (`None`: the front end asks), `new`: never over a file that exists.
    pub(super) fn assembly_queue_save(
        &mut self,
        doc: DocumentId,
        location: Option<String>,
        new: bool,
    ) {
        self.assembly.saves.push_back((doc, location, new));
    }
}

/// The link to the document of session `s`.
pub(super) fn link_of(s: &Session, kind: LinkKind) -> Link {
    let name = s.cx.doc.state.name.clone();
    let part_number = crate::part_number::of(&s.cx.doc);
    Link {
        id: s.cx.doc.meta.id.clone(),
        kind,
        part_number: (part_number != name).then(|| part_number.to_owned()),
        name,
        path: None,
        revision: None,
        extra: Default::default(),
    }
}

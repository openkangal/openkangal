// SPDX-License-Identifier: AGPL-3.0-or-later
//! The workspace: the documents open in one program, one of them active
//! (docs/design/workspace.md).
//!
//! A [`Session`] stays one document with its commands, undo history, view
//! state, Update Diagnosis and journal. The workspace holds a list of them
//! and what belongs to the user and is shared: the options, the shortcuts,
//! the ribbon preferences, the language, the clipboard and what tools
//! remember. The shared values travel with the active session (they are
//! handed over on every change of the active document), so every piece of
//! code that reads them from a `Session` keeps working unchanged.
//!
//! Front ends talk to the workspace. It dereferences to the active session
//! (or to a stand-in without a document when none is open), and it handles
//! the commands that are about documents itself: New, Open, Close, Exit and
//! the Window cycling.

use crate::command::FileRequest;
use crate::session::{Answer, Session};
use std::sync::atomic::{AtomicU64, Ordering};

#[path = "workspace_analysis.rs"]
mod analyses;
#[path = "workspace_analysis_results.rs"]
mod analysis_results;
#[path = "workspace_given_feature.rs"]
pub mod given_feature;
#[path = "workspace_graph.rs"]
mod graph;
#[path = "workspace_reader.rs"]
mod reader;
pub use analysis_results::ResultsFile;
pub(crate) use changed_file::Changed;
pub(crate) use disk::file_mark;
#[path = "workspace_about.rs"]
mod about;
#[path = "workspace_asm_follow.rs"]
mod asm_follow;
#[path = "workspace_asm_mirror.rs"]
mod asm_mirror;
#[path = "workspace_asm_tools.rs"]
mod asm_tools;
#[path = "workspace_assembly.rs"]
pub mod assembly;
#[path = "workspace_bill.rs"]
mod bill;
#[path = "workspace_chain.rs"]
mod chain;
#[path = "workspace_changed_file.rs"]
pub(crate) mod changed_file;
#[path = "workspace_checks.rs"]
mod checks;
#[path = "workspace_compare.rs"]
mod compared;
#[path = "workspace_cuts_into_files.rs"]
mod cuts_into_files;
#[path = "workspace_design_trial.rs"]
pub mod design_trial;
#[path = "workspace_disk.rs"]
mod disk;
#[path = "workspace_docs.rs"]
mod docs;
#[path = "workspace_drawing_design.rs"]
mod drawing_design;
#[path = "workspace_drawing.rs"]
mod drawings;
#[path = "workspace_drawing_bill.rs"]
mod drawings_bill;
#[path = "workspace_drawings_out.rs"]
mod drawings_out;
#[path = "workspace_drawing_scenes.rs"]
mod drawings_scenes;
#[path = "workspace_elsewhere.rs"]
mod elsewhere;
#[path = "workspace_file_management.rs"]
mod file_management;
#[path = "workspace_filling.rs"]
pub mod filling;
#[path = "workspace_flexible.rs"]
mod flexible;
#[path = "workspace_hand_over.rs"]
pub mod hand_over;
#[path = "workspace_import.rs"]
mod import_files;
#[path = "workspace_in_context.rs"]
mod in_context;
#[path = "workspace_journal.rs"]
mod journal;
#[path = "workspace_kept.rs"]
mod kept;
#[path = "workspace_leaving.rs"]
mod leaving;
#[path = "workspace_link_rings.rs"]
mod link_rings;
#[path = "workspace_linked_undo.rs"]
mod linked_undo;
#[path = "workspace_load.rs"]
mod load;
#[path = "workspace_mass.rs"]
mod mass;
#[path = "workspace_messages.rs"]
mod messages;
#[path = "workspace_middle_sizes.rs"]
mod middle_sizes;
#[path = "workspace_new_part_at.rs"]
mod new_part_at;
#[path = "workspace_not_loaded.rs"]
pub mod not_loaded;
#[path = "workspace_open_item.rs"]
mod open_item;
#[path = "workspace_own_parts.rs"]
pub(crate) mod own_parts;
#[path = "workspace_part_number.rs"]
mod part_numbers;
#[path = "workspace_paste.rs"]
mod paste;
#[path = "workspace_placed.rs"]
mod placed;
#[path = "workspace_product_file.rs"]
mod product_files;
#[path = "workspace_put_away.rs"]
pub mod put_away;
#[path = "workspace_report.rs"]
mod report;
#[path = "workspace_runs.rs"]
mod runs_ops;
#[path = "workspace_same_document.rs"]
pub(crate) mod same_document;
#[path = "workspace_save_as.rs"]
pub mod save_as;
#[path = "workspace_sheet_order.rs"]
mod sheet_order;
#[path = "workspace_stand_in.rs"]
mod stand_in;
#[path = "workspace_standard.rs"]
mod standard;
#[path = "workspace_step.rs"]
mod step_export;
#[path = "workspace_take_found.rs"]
mod take_found;
#[path = "workspace_try.rs"]
mod to_try;
#[path = "workspace_unloaded.rs"]
mod unloaded;
#[path = "workspace_variants.rs"]
mod variants;
#[path = "workspace_vault.rs"]
mod vault_ops;
#[path = "workspace_weld_metal.rs"]
mod weld_metal;

/// The id of an open document: 1, 2, 3 ... in the order they were opened,
/// stable while the workspace lives and never given out twice.
pub type DocumentId = u32;

/// What kind of document an entry is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DocumentKind {
    Part,
    /// A product (assembly) document (docs/design/assembly.md).
    Product,
    /// A drawing document (docs/design/drafting.md).
    Drawing,
    /// An analysis document (docs/design/analysis-document.md).
    Analysis,
    /// A design graph (docs/design/design-loop.md).
    Graph,
}

impl DocumentKind {
    /// The name agents and files use.
    pub fn key(self) -> &'static str {
        match self {
            DocumentKind::Part => "part",
            DocumentKind::Product => "product",
            DocumentKind::Drawing => "drawing",
            DocumentKind::Analysis => "analysis",
            DocumentKind::Graph => "graph",
        }
    }

    /// The kind named `key` (`part`, `product`).
    pub fn from_key(key: &str) -> Option<DocumentKind> {
        match key {
            "part" => Some(DocumentKind::Part),
            "product" => Some(DocumentKind::Product),
            "drawing" => Some(DocumentKind::Drawing),
            "analysis" => Some(DocumentKind::Analysis),
            "graph" => Some(DocumentKind::Graph),
            _ => None,
        }
    }

    /// The kind of `doc`.
    pub fn of(doc: &crate::doc::Document) -> DocumentKind {
        if doc.is_product() {
            DocumentKind::Product
        } else if doc.is_drawing() {
            DocumentKind::Drawing
        } else if doc.is_analysis() {
            DocumentKind::Analysis
        } else if doc.is_design_loop() {
            DocumentKind::Graph
        } else {
            DocumentKind::Part
        }
    }

    /// The file extension of documents of this kind, without the dot.
    pub fn extension(self) -> &'static str {
        match self {
            DocumentKind::Part => crate::format::EXTENSION,
            DocumentKind::Product => crate::product::EXTENSION,
            DocumentKind::Drawing => crate::drawing::EXTENSION,
            DocumentKind::Analysis => crate::analysis::EXTENSION,
            DocumentKind::Graph => crate::design_loop::EXTENSION,
        }
    }

    /// The name of the file type in dialogs.
    pub fn file_type_name(self) -> &'static str {
        match self {
            DocumentKind::Part => crate::format::FILE_TYPE_NAME,
            DocumentKind::Product => crate::product::FILE_TYPE_NAME,
            DocumentKind::Drawing => crate::drawing::FILE_TYPE_NAME,
            DocumentKind::Analysis => crate::analysis::FILE_TYPE_NAME,
            DocumentKind::Graph => crate::design_loop::FILE_TYPE_NAME,
        }
    }
}

/// One row of the Window menu (and of the MCP `list_documents`).
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct DocumentInfo {
    pub id: DocumentId,
    pub name: String,
    pub location: Option<String>,
    pub kind: DocumentKind,
    pub modified: bool,
    pub active: bool,
}

/// Why a document was not closed.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum CloseRefusal {
    /// No document has this id.
    Unknown,
    /// It has unsaved changes and closing was not told to discard them.
    Modified,
}

/// Whether command `id` runs without a document (the empty workspace): its
/// module registered it so (`registry::Cmd::without_document`).
pub fn runs_without_document(id: &str) -> bool {
    crate::workbench::command_info(id).is_some_and(|c| c.without_document)
}

static SERIAL: AtomicU64 = AtomicU64::new(1);

/// A number no other document of this process has (`Session::serial`).
pub(crate) fn next_serial() -> u64 {
    SERIAL.fetch_add(1, Ordering::Relaxed)
}

struct Entry {
    id: DocumentId,
    session: Session,
}

/// The open documents and what is shared between them.
pub struct Workspace {
    docs: docs::Docs,
    /// Rows and versions of them that something shows (workspace_variants.rs).
    variants: variants::State,
    /// Index into `docs`; `None` when no document is open.
    active: Option<usize>,
    /// Stands in for a document while none is open: it holds the shared
    /// values then, runs Options and the shortcut editor, and draws nothing.
    blank: Session,
    next_id: DocumentId,
    /// New parts made so far (Part1, Part2, ...).
    parts_made: u32,
    /// New From asked for a file: the next document read is made new.
    new_from_pending: bool,
    /// New products made so far (Product1, Product2, ...), components of
    /// a product's own included (counted together).
    products_made: u32,
    /// New drawings made so far (Drawing1, Drawing2, ...).
    drawings_made: u32,
    /// New analyses made so far (Analysis1, Analysis2, ...).
    analyses_made: u32,
    /// New design graphs made so far (Graph1, Graph2, ...).
    graphs_made: u32,
    /// Products: inserting, finding linked documents, saving with them
    /// (workspace_assembly.rs).
    assembly: assembly::State,
    /// Part number conflicts of Existing Component waiting for an answer
    /// (workspace_part_number.rs).
    part_numbers: part_numbers::State,
    /// The document a save now under way closes when it is stored.
    close_after_save: Option<DocumentId>,
    /// Exit is asking about each modified document in turn: those still to
    /// be asked.
    exiting: Option<Vec<DocumentId>>,
    /// What the person was told in this run (workspace_messages.rs).
    messages: messages::State,
    /// The document whose file request the front end is working on.
    file_doc: Option<DocumentId>,
    /// The part a fresh workspace opens with (`Workspace::new`).
    start: Option<DocumentId>,
    /// Linked results (Paste Special As Result With Link) by the document
    /// and feature that hold them: the source session's serial and
    /// generation they were last brought up to (workspace_paste.rs).
    result_links: std::collections::HashMap<(DocumentId, crate::doc::FeatureId), (u64, u64)>,
    /// The open vault and its queue of working-folder writes
    /// (workspace_vault.rs).
    vault: vault_ops::VaultState,
    /// Undo steps taken in two documents at once (workspace_linked_undo.rs).
    linked: linked_undo::State,
    /// Results files of analyses to write and read
    /// (workspace_analysis_results.rs).
    results: std::collections::VecDeque<ResultsFile>,
    /// Where the computed results of parts are kept.
    kept_geometry: Option<crate::kept_geometry::KeptGeometry>,
    /// What is computed beside the window (workspace_filling.rs).
    filling: filling::State,
    /// Other places the open documents were found in
    /// (workspace_same_document.rs).
    same: same_document::State,
    /// Links between parts that come back to themselves
    /// (workspace_link_rings.rs).
    rings: link_rings::Seen,
}

impl Default for Workspace {
    fn default() -> Self {
        Self::new()
    }
}

impl std::ops::Deref for Workspace {
    type Target = Session;
    fn deref(&self) -> &Session {
        self.holder()
    }
}

impl std::ops::DerefMut for Workspace {
    fn deref_mut(&mut self) -> &mut Session {
        self.holder_mut()
    }
}

impl From<Session> for Workspace {
    /// A workspace with `session` as its only, active document.
    fn from(session: Session) -> Self {
        // The session keeps its own preferences: they become the shared ones.
        let mut ws = Workspace::empty();
        ws.parts_made = 1;
        ws.blank.cx.runs = session.cx.runs.clone();
        ws.docs.push(Entry { id: 1, session });
        ws.next_id = 2;
        ws.active = Some(0);
        ws.count_documents();
        ws
    }
}

impl Workspace {
    /// The session of every open document, and the one that stands in.
    pub(crate) fn sessions_mut(&mut self) -> impl Iterator<Item = &mut Session> {
        self.docs
            .iter_mut()
            .map(|e| &mut e.session)
            .chain(std::iter::once(&mut self.blank))
    }

    /// The workspace the program starts with: one new part, as before.
    pub fn new() -> Self {
        let mut ws = Workspace::empty();
        ws.start = Some(ws.new_document());
        ws
    }

    /// A workspace with no document open.
    pub fn empty() -> Self {
        let mut blank = Session::new();
        blank.blank = true;
        blank.cx.without_document = true;
        blank.cx.doc.state.name = String::new();
        blank.cx.doc.mark_saved();
        Workspace {
            docs: Default::default(),
            rings: Default::default(),
            variants: Default::default(),
            active: None,
            blank,
            next_id: 1,
            parts_made: 0,
            new_from_pending: false,
            products_made: 0,
            drawings_made: 0,
            analyses_made: 0,
            graphs_made: 0,
            assembly: Default::default(),
            part_numbers: Default::default(),
            close_after_save: None,
            exiting: None,
            messages: Default::default(),
            file_doc: None,
            start: None,
            result_links: std::collections::HashMap::new(),
            vault: Default::default(),
            linked: Default::default(),
            results: Default::default(),
            kept_geometry: None,
            filling: Default::default(),
            same: Default::default(),
        }
    }

    // ---- reading ----------------------------------------------------------------

    /// The active session, or the stand-in when no document is open.
    fn holder(&self) -> &Session {
        match self.active {
            Some(i) => &self.docs[i].session,
            None => &self.blank,
        }
    }

    fn holder_mut(&mut self) -> &mut Session {
        match self.active {
            Some(i) => &mut self.docs[i].session,
            None => &mut self.blank,
        }
    }

    /// The active document's session, if a document is open.
    pub fn active(&self) -> Option<&Session> {
        self.active.map(|i| &self.docs[i].session)
    }

    pub fn active_mut(&mut self) -> Option<&mut Session> {
        self.active.map(|i| &mut self.docs[i].session)
    }

    /// The id of the active document.
    pub fn active_document(&self) -> Option<DocumentId> {
        self.active.map(|i| self.docs[i].id)
    }

    /// Is a document open?
    pub fn has_document(&self) -> bool {
        self.active.is_some()
    }

    /// The open documents in the order they were opened.
    pub fn documents(&self) -> Vec<DocumentInfo> {
        self.docs
            .iter()
            .enumerate()
            .map(|(i, e)| DocumentInfo {
                id: e.id,
                name: e.session.cx.doc.state.name.clone(),
                location: e.session.location.clone(),
                kind: DocumentKind::of(&e.session.cx.doc),
                modified: e.session.cx.doc.is_modified(),
                active: self.active == Some(i),
            })
            .collect()
    }

    fn index(&self, id: DocumentId) -> Option<usize> {
        self.docs.iter().position(|e| e.id == id)
    }

    /// The session of document `id`.
    pub fn document(&self, id: DocumentId) -> Option<&Session> {
        self.index(id).map(|i| &self.docs[i].session)
    }

    pub fn document_mut(&mut self, id: DocumentId) -> Option<&mut Session> {
        self.index(id).map(|i| &mut self.docs[i].session)
    }

    /// The document named by `text`: its id, or its name as the Window menu
    /// shows it.
    pub fn find(&self, text: &str) -> Option<DocumentId> {
        let text = text.trim();
        if let Ok(id) = text.parse::<DocumentId>() {
            return self.index(id).map(|_| id);
        }
        self.docs
            .iter()
            .find(|e| e.session.cx.doc.state.name == text)
            .map(|e| e.id)
    }

    // ---- documents --------------------------------------------------------------

    /// The units a new document keeps by the options.
    pub(crate) fn units_of_new(&self) -> Option<crate::units::UnitSystem> {
        crate::units::settings::of_new_documents(&self.holder().cx.options)
    }

    /// The units of a document made for the active one (its drawing, its
    /// analysis): the same, else by the options.
    pub(crate) fn units_beside_active(&self) -> Option<crate::units::UnitSystem> {
        let active = self.active.map(|i| &self.docs[i].session.cx.doc);
        active
            .and_then(|d| d.units())
            .or_else(|| self.units_of_new())
    }

    /// A session for a new document, with the user's options applied.
    fn fresh_session(&self) -> Session {
        let mut s = Session::new();
        s.set_options(self.holder().cx.options.clone());
        s.cx.vault.open = self.vault_open();
        s.set_kept_geometry(self.kept_geometry.clone());
        s
    }

    /// Keeps the computed results of every document in `store`, for the
    /// next time it is opened (docs/design/kept-geometry.md).
    pub fn set_kept_geometry(&mut self, store: Option<crate::kept_geometry::KeptGeometry>) {
        for s in self.sessions_mut() {
            s.set_kept_geometry(store.clone());
        }
        self.kept_geometry = store;
    }

    /// Adds `session` as a document and makes it active.
    fn insert(&mut self, mut session: Session) -> DocumentId {
        session.cx.runs = self.blank.cx.runs.clone();
        let id = self.next_id;
        self.next_id += 1;
        self.docs.push(Entry { id, session });
        self.activate_index(self.docs.len() - 1);
        self.count_documents();
        self.look_for_results(id);
        id
    }

    /// Adds a recovered document (`restore_document` in recovery.rs).
    pub(crate) fn insert_restored(
        &mut self,
        doc: crate::doc::Document,
        snapshot: Option<std::sync::Arc<String>>,
        record: &crate::recovery::Record,
    ) -> crate::recovery::Restored {
        let mut s = self.fresh_session();
        let replay = s.restore(doc, snapshot, record);
        let document = self.insert(s);
        crate::recovery::Restored { document, replay }
    }

    /// File > New: a new part (Part1, Part2, ...), made active.
    pub fn new_document(&mut self) -> DocumentId {
        let mut s = self.fresh_part();
        s.begin_in_units(self.units_of_new());
        self.insert(s)
    }

    /// File > New Product: a new product (Product1, Product2, ...), made
    /// active.
    pub fn new_product(&mut self) -> DocumentId {
        let mut s = self.fresh_product();
        s.begin_in_units(self.units_of_new());
        self.insert(s)
    }

    /// A session holding a new product document, named by the counter.
    fn fresh_product(&mut self) -> Session {
        let mut s = self.fresh_session();
        self.products_made += 1;
        let doc = crate::doc::Document::new_product(format!("Product{}", self.products_made));
        s.load_with_snapshot(doc, None);
        s
    }

    /// A session holding a new part, named by the counter.
    fn fresh_part(&mut self) -> Session {
        let mut s = self.fresh_session();
        self.parts_made += 1;
        s.cx.doc.state.name = format!("Part{}", self.parts_made);
        if s.cx.options.flag(&crate::options::table::NEW_PART_SET) {
            s.cx.doc.add_geometrical_set();
        }
        s.cx.doc.mark_saved();
        s
    }

    /// Adds `session` as a document without making it active (a document a
    /// product loads or makes for a component).
    fn insert_inactive(&mut self, mut session: Session) -> DocumentId {
        session.cx.runs = self.blank.cx.runs.clone();
        let id = self.next_id;
        self.next_id += 1;
        self.docs.push(Entry { id, session });
        self.assembly.loaded.insert(id);
        if self.active.is_none() {
            self.activate_index(self.docs.len() - 1);
        }
        self.count_documents();
        id
    }

    /// Opens a document from its text. A document already open from
    /// `location` is made active instead when it is the one in the file; when
    /// the file holds another one or another state, the file counts
    /// (workspace_disk.rs).
    /// A text that is not a valid part leaves everything as it was and the
    /// active session shows the notice.
    pub fn open_document(&mut self, text: &str, location: Option<String>) -> Option<DocumentId> {
        let place = match location.as_deref().map(|l| self.place_of(text, l)) {
            Some(Ok(place)) => place,
            None => disk::Place::Free,
            Some(Err((key, problem))) => {
                let h = self.holder_mut();
                h.give_notice(key, problem);
                return None;
            }
        };
        if let disk::Place::Open(found) | disk::Place::Reread(found) = place {
            self.activate_document(found);
            self.say_place(&place);
            return Some(found);
        }
        let start = self.untouched_start();
        let mut s = self.fresh_session();
        s.compute_beside(self.computes_beside());
        if s.opened(text, location) {
            // A product opened again looks again for what was not found.
            if s.is_product() {
                self.forget_not_found();
            }
            let id = self.insert(s);
            self.retire_start(start);
            self.say_place(&place);
            Some(id)
        } else {
            self.holder_mut().take_notice_of(&mut s);
            None
        }
    }

    /// The part the workspace started with, when it is still the only
    /// document, never saved and never changed: an open (native or
    /// foreign) replaces it: an untouched startup document is dropped
    /// when a file is opened (docs/design/import.md, "Opening into a fresh
    /// workspace").
    pub(crate) fn untouched_start(&self) -> Option<DocumentId> {
        match self.docs.as_slice() {
            [e] if Some(e.id) == self.start
                && e.session.cx.doc.is_part()
                && e.session.location.is_none()
                && !e.session.cx.doc.is_modified() =>
            {
                Some(e.id)
            }
            _ => None,
        }
    }

    /// Closes the untouched start part `start` once a file opened beside
    /// it; it is not the start any more either way.
    pub(crate) fn retire_start(&mut self, start: Option<DocumentId>) {
        if let Some(i) = start.and_then(|id| self.index(id)) {
            self.remove(i);
        }
        self.start = None;
    }

    /// The open document stored at `location`, if any.
    pub fn find_location(&self, location: &str) -> Option<DocumentId> {
        let same = |a: &str| same_location(a, location);
        self.docs
            .iter()
            .find(|e| e.session.location.as_deref().is_some_and(same))
            .map(|e| e.id)
    }

    /// Makes document `id` the active one. False when there is no such
    /// document.
    pub fn activate_document(&mut self, id: DocumentId) -> bool {
        match self.index(id) {
            Some(i) => {
                self.activate_index(i);
                true
            }
            None => false,
        }
    }

    fn activate_index(&mut self, i: usize) {
        if self.active == Some(i) {
            return;
        }
        let (from, to) = match self.active {
            Some(a) => {
                let (from, to) = pair_mut(self.docs.as_mut_slice(), a, i);
                (&mut from.session, &mut to.session)
            }
            None => (&mut self.blank, &mut self.docs[i].session),
        };
        hand_over(from, to);
        self.active = Some(i);
    }

    /// The next (or previous) document in the Window menu becomes active.
    pub fn cycle(&mut self, forward: bool) -> bool {
        let (Some(a), n) = (self.active, self.docs.len()) else {
            return false;
        };
        if n < 2 {
            return false;
        }
        let i = if forward {
            (a + 1) % n
        } else {
            (a + n - 1) % n
        };
        self.activate_index(i);
        true
    }

    /// Closes document `id`. A modified one is refused unless `discard`.
    pub fn close_document(&mut self, id: DocumentId, discard: bool) -> Result<(), CloseRefusal> {
        let i = self.index(id).ok_or(CloseRefusal::Unknown)?;
        if self.docs[i].session.cx.doc.is_modified() && !discard {
            return Err(CloseRefusal::Modified);
        }
        self.remove(i);
        Ok(())
    }

    /// Takes document `i` out; when it was active, the one before it in the
    /// list (or none) becomes active and takes the shared values.
    fn remove(&mut self, i: usize) {
        let was_active = self.active == Some(i);
        let shows_others = !self.docs[i].session.cx.doc.is_part();
        let id = self.docs[i].id;
        self.assembly.loaded.remove(&id);
        if !was_active {
            self.docs.remove(i);
            if let Some(a) = self.active {
                if a > i {
                    self.active = Some(a - 1);
                }
            }
        } else {
            let mut gone = self.docs.remove(i);
            self.active = None;
            if self.docs.is_empty() {
                hand_over(&mut gone.session, &mut self.blank);
            } else {
                let next = i.saturating_sub(1).min(self.docs.len() - 1);
                hand_over(&mut gone.session, &mut self.docs[next].session);
                self.active = Some(next);
            }
        }
        self.count_documents();
        // The documents only this product, drawing or analysis used go
        // with it.
        if shows_others {
            self.unload_unreferenced();
        }
    }

    fn count_documents(&mut self) {
        let n = self.docs.len();
        for e in &mut self.docs {
            e.session.open_documents = n;
        }
        self.blank.open_documents = n;
    }

    /// Runs `f` against document `id` as if it were active, then gives the
    /// active document back (MCP's `document` argument). `None` when there
    /// is no such document.
    pub fn with_document<R>(
        &mut self,
        id: DocumentId,
        f: impl FnOnce(&mut Workspace) -> R,
    ) -> Option<R> {
        let back = self.active_document();
        if !self.activate_document(id) {
            return None;
        }
        let result = f(self);
        if let Some(back) = back {
            self.activate_document(back);
        }
        Some(result)
    }

    // ---- events the front ends report ---------------------------------------------

    /// Starts a command. New, Open, Close, Exit and the Window commands are
    /// the workspace's; every other goes to the active document.
    pub fn run(&mut self, id: &str) -> bool {
        let id = self.holder().repeated(id);
        // A macro of the user: in a product its view follows every step.
        if let Some(text) = self.holder().macro_to_run(id) {
            return self.run_user_macro(id, &text);
        }
        // A drawing or an analysis writes where its documents are before it
        // is saved.
        self.before_shown_save(id);
        if crate::file_management::is_dialog_command(id) {
            self.feed_file_management();
        }
        if crate::vault_bridge::is_vault_command(id) {
            self.feed_vault();
        }
        if matches!(id, "vault_compare" | "compare_shapes") {
            self.feed_compare();
        }
        if id == "export_drawings" && self.enabled(id) {
            self.feed_drawings_out();
        }
        if crate::sheet_order::COMMANDS.contains(&id) && self.enabled(id) {
            self.feed_sheet_order();
        }
        self.feed_checks(id);
        if matches!(id, "undo" | "redo") {
            if let Some(done) = self.run_linked(id == "redo") {
                self.sync_products();
                return done;
            }
        }
        if id == "compute_again" {
            if let Some(done) = self.compute_product_again() {
                return done;
            }
        }
        // A product's own Save, Delete and structure commands
        // (workspace_assembly.rs).
        if let Some(done) = self.run_assembly(id) {
            self.sync_products();
            return done;
        }
        if !is_workspace_command(id) {
            let done = self.holder_mut().run(id);
            // After it: that documents wait is what lets it run.
            if done && id == "update" {
                self.look_elsewhere();
            }
            self.sync_products();
            return done;
        }
        if !self.holder().enabled(id) {
            return false;
        }
        self.holder_mut().interface.note_used(id);
        match id {
            "new" => {
                self.new_document();
            }
            "new_product" => {
                self.new_product();
            }
            "new_drawing" => {
                self.new_drawing();
            }
            "new_analysis" => {
                self.new_analysis();
            }
            "new_design_graph" => {
                self.new_design_graph();
            }
            "ana_chain" => {
                self.new_design_graph();
                return self.run("graph_chain");
            }
            // The running command of the active document stays: the file
            // opens as another document.
            "open" => self.holder_mut().cx.file_request = Some(FileRequest::Open),
            "new_from" => {
                self.new_from_pending = true;
                self.holder_mut().cx.file_request = Some(FileRequest::NewFrom);
            }
            "close" => self.close_active(),
            "save_all" => self.save_all(),
            "exit" => {
                let modified = self
                    .docs
                    .iter()
                    .filter(|e| e.session.cx.doc.is_modified())
                    .map(|e| e.id)
                    .collect();
                self.exiting = Some(modified);
                self.ask_next_on_exit();
            }
            "window_next" => return self.cycle(true),
            "window_previous" => return self.cycle(false),
            _ => return false,
        }
        true
    }

    /// Like [`Workspace::run`], repeating (`Session::run_sticky`); the
    /// document commands do not repeat.
    pub fn run_sticky(&mut self, id: &str) -> bool {
        if is_workspace_command(id) {
            self.run(id)
        } else {
            self.holder_mut().run_sticky(id)
        }
    }

    /// Close: at once when the active document has no unsaved changes, else
    /// the save question first.
    fn close_active(&mut self) {
        let Some(i) = self.active else { return };
        if self.docs[i].session.cx.doc.is_modified() {
            self.docs[i].session.confirm = Some("close");
            return;
        }
        let id = self.docs[i].id;
        if let Ok(put_away::Closed::KeptFor(product)) = self.put_away(id, false) {
            self.tell("note_asm_part_kept", &product);
        }
    }

    /// Exit asks about the next modified document, or ends the program.
    fn ask_next_on_exit(&mut self) {
        while let Some(queue) = &self.exiting {
            let Some(&id) = queue.first() else {
                self.exiting = None;
                self.holder_mut().quit = true;
                return;
            };
            let modified = self.document(id).is_some_and(|s| s.cx.doc.is_modified());
            if !modified {
                if let Some(queue) = &mut self.exiting {
                    queue.remove(0);
                }
                continue;
            }
            self.activate_document(id);
            self.holder_mut().confirm = Some("close");
            return;
        }
    }

    /// The document of the save question was dealt with (saved or not):
    /// Exit asks about the next one; Close closes it.
    fn question_done(&mut self, id: DocumentId) {
        if let Some(queue) = &mut self.exiting {
            queue.retain(|&d| d != id);
            self.ask_next_on_exit();
        } else if let Some(i) = self.index(id) {
            self.remove(i);
        }
    }

    /// Answers the save question of the active document (Close, Exit, or a
    /// question the session raised itself).
    pub fn answer(&mut self, answer: Answer) {
        if self.answer_whose(answer)
            || self.answer_changed(answer)
            || self.answer_two_states(answer)
        {
            return;
        }
        let Some(id) = self.active_document() else {
            self.blank.answer(answer);
            return;
        };
        if self.holder().confirm != Some("close") {
            self.holder_mut().answer(answer);
            return;
        }
        match answer {
            Answer::Yes => {
                // The session saves; the document closes once it is stored.
                self.holder_mut().answer(Answer::Yes);
                self.close_after_save = Some(id);
            }
            Answer::No => {
                self.holder_mut().confirm = None;
                self.question_done(id);
            }
            Answer::Cancel | Answer::OtherName | Answer::Theirs => {
                self.holder_mut().confirm = None;
                self.exiting = None;
            }
        }
    }

    /// The file request the front end should carry out now: the active
    /// document's first, then one another document made while an agent
    /// addressed it. The workspace remembers whose it is.
    pub fn take_file_request(&mut self) -> Option<FileRequest> {
        let request = self.next_file_request();
        if let Some(FileRequest::WriteFiles { files }) = &request {
            self.note_written(files);
        }
        request
    }

    fn next_file_request(&mut self) -> Option<FileRequest> {
        // Between events: products follow their documents; an insertion
        // that waited for its product runs.
        self.sync_products();
        self.run_awaited();
        self.apply_file_management();
        self.carry_out_orders();
        if let Some(request) = self.take_vault_request() {
            return Some(request);
        }
        if let Some(request) = self.take_assembly_request() {
            return Some(request);
        }
        if let Some(request) = self.take_assembly_export() {
            return Some(request);
        }
        if let Some(request) = self.holder_mut().cx.file_request.take() {
            self.file_doc = self.active_document();
            return Some(request);
        }
        for e in &mut self.docs {
            if let Some(request) = e.session.cx.file_request.take() {
                self.file_doc = Some(e.id);
                return Some(request);
            }
        }
        if let Some(request) = self.take_report().or_else(|| self.take_look_request()) {
            return Some(request);
        }
        self.take_find_request()
    }

    /// The session the last file request came from (the active one when it
    /// is gone): a save, an export or a macro goes to its document.
    pub fn file_session(&mut self) -> &mut Session {
        match self.file_doc.and_then(|id| self.index(id)) {
            Some(i) => &mut self.docs[i].session,
            None => self.holder_mut(),
        }
    }

    /// The front end read a document: it opens as another document (or
    /// activates the one already open from `location`). False, with a
    /// notice, when it is not a valid part.
    pub fn opened(&mut self, text: &str, location: Option<String>) -> bool {
        if std::mem::take(&mut self.new_from_pending) {
            return self.new_from(text);
        }
        if (location.as_deref()).is_some_and(|l| self.open_elsewhere(text, l)) {
            return true;
        }
        self.open_document(text, location).is_some()
    }

    /// The document that was just opened or made active refuses edits
    /// (`Session::set_read_only`): its file is read-only. One made from the
    /// file (New From) is a document of its own, without a place yet.
    pub fn open_read_only(&mut self) {
        if self.holder().location.is_some() {
            self.holder_mut()
                .set_read_only(Some(crate::file_management::READ_ONLY_FILE));
        }
    }

    /// The front end stored the document the save request came from.
    pub fn saved(&mut self, location: String) {
        let id = self
            .file_doc
            .filter(|&id| self.index(id).is_some())
            .or(self.active_document());
        self.file_session().saved(location.clone());
        if let Some(id) = id {
            self.saved_in_assembly(id, &location);
            self.saved_shown(id, &location);
            // Before the document may close.
            self.save_results(id, &location);
            self.saved_over(id, &location);
            self.look_at_twins(id, &location);
        }
        if let Some(id) = id.filter(|&id| self.close_after_save == Some(id)) {
            self.close_after_save = None;
            self.question_done(id);
        }
    }

    /// The user closed the file dialog without choosing: a Close or Exit
    /// waiting for that save stops.
    pub fn file_cancelled(&mut self) {
        self.file_stopped();
        self.file_session().file_cancelled();
    }

    /// The front end could not read or write the file.
    pub fn file_failed(&mut self) {
        self.file_stopped();
        self.file_session().file_failed();
    }

    /// The front end could not write the file, which is as it was: `why`, in
    /// words.
    pub fn file_not_written(&mut self, why: &str) {
        self.file_stopped();
        self.file_session().file_not_written(why);
    }

    /// Nothing waits for the file any more: no save that was to follow, no
    /// Close, no Exit.
    fn file_stopped(&mut self) {
        self.new_from_pending = false;
        self.assembly.file_stopped();
        // The product that asked need not be the active document.
        self.placed_target();
        self.close_after_save = None;
        self.exiting = None;
    }
}

/// The ids the workspace runs itself (`Workspace::run`).
pub fn is_workspace_command(id: &str) -> bool {
    matches!(
        id,
        "new"
            | "new_product"
            | "new_drawing"
            | "new_analysis"
            | "new_design_graph"
            | "ana_chain"
            | "open"
            | "new_from"
            | "close"
            | "exit"
            | "window_next"
            | "window_previous"
            | "save_all"
    ) || assembly::is_structure_command(id)
}

/// Two locations of the same file: equal, or equal but for the case and
/// the kind of slash on a file system that ignores them (Windows).
fn same_location(a: &str, b: &str) -> bool {
    if a == b {
        return true;
    }
    let windows_like = |s: &str| s.contains('\\') || s.get(1..2) == Some(":");
    if windows_like(a) || windows_like(b) {
        let norm = |s: &str| s.replace('\\', "/").to_lowercase();
        return norm(a) == norm(b);
    }
    false
}

fn pair_mut<T>(v: &mut [T], a: usize, b: usize) -> (&mut T, &mut T) {
    assert_ne!(a, b);
    if a < b {
        let (left, right) = v.split_at_mut(b);
        (&mut left[a], &mut right[0])
    } else {
        let (left, right) = v.split_at_mut(a);
        (&mut right[0], &mut left[b])
    }
}

/// Hands the shared values from the session that held them to the one that
/// becomes active (docs/design/workspace.md, "Shared").
fn hand_over(from: &mut Session, to: &mut Session) {
    from.sync_view();
    to.lang = from.lang;
    to.ribbon = std::mem::take(&mut from.ribbon);
    to.interface = std::mem::take(&mut from.interface);
    to.shortcut_bindings = std::mem::take(&mut from.shortcut_bindings);
    to.shortcut_editor = from.shortcut_editor.take();
    to.shortcuts_changed = std::mem::take(&mut from.shortcuts_changed);
    to.shortcut_wait = from.shortcut_wait.take();
    to.cx.clipboard = std::mem::take(&mut from.cx.clipboard);
    to.cx.library = std::mem::take(&mut from.cx.library);
    to.cx.memory = from.cx.memory.clone();
    // The templates of the part left are at hand in the next one.
    let templates = crate::template::TemplateSource::all_of(&from.cx.doc);
    to.cx.memory.templates.retain(|t| !templates.contains(t));
    to.cx.memory.templates.extend(templates);
    // A section is of the model it cuts.
    to.cx.view = crate::view_settings::ViewSettings {
        section: to.cx.view.section,
        ..from.cx.view.clone()
    };
    to.view_stored = from.view_stored.clone();
    to.display_note = from.display_note;
    // The About window is the program's, not a document's.
    to.about_open = std::mem::take(&mut from.about_open);
    // So is the site, with a report on its way (docs/design/site.md).
    std::mem::swap(&mut to.site, &mut from.site);
    to.options_changed |= std::mem::take(&mut from.options_changed);
    // The options: a default changed while the other document was active
    // applies to this one as well (as it did to the running one).
    if to.cx.options != from.cx.options {
        to.cx.options = from.cx.options.clone();
        to.follow_document_units();
    }
    if to.cx.options != to.options_applied {
        let previous = to.options_applied.clone();
        to.apply_options(Some(previous));
    }
    // Front ends key cached drawings on the generation: the one shown now
    // must differ from the one drawn last.
    to.generation = to.generation.max(from.generation) + 1;
}

impl Session {
    /// Is this a document (not the workspace's stand-in for none)?
    pub fn has_document(&self) -> bool {
        !self.blank
    }

    /// The serial of the document (`Clipboard::source`).
    pub fn serial(&self) -> u64 {
        self.serial
    }

    /// Whether `id` can run, for the commands about documents and for the
    /// stand-in without one; `None` leaves it to the command's own rule.
    pub(crate) fn workspace_enabled(&self, id: &str) -> Option<bool> {
        match id {
            "close" => Some(!self.blank),
            "window_next" | "window_previous" => Some(self.open_documents > 1),
            _ if self.blank => Some(runs_without_document(id)),
            _ => None,
        }
    }

    /// Why `id` is greyed out because no document is open.
    pub(crate) fn workspace_disabled_reason(&self, id: &str) -> Option<&'static str> {
        (self.blank && !runs_without_document(id)).then_some("reason_no_document")
    }
}
// A front end hands the whole workspace to a worker thread for a long
// operation: it must stay `Send` (no `Rc`, no `RefCell` shared out).
const _: fn() = || {
    fn send<T: Send>() {}
    send::<Workspace>();
};

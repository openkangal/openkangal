// SPDX-License-Identifier: AGPL-3.0-or-later
//! A session holding a drawing (docs/design/drafting.md): which commands
//! run on it, its tree (Drawing > sheets > views), the names its selection
//! boxes show, Delete of views and sheets, and Update, which projects the
//! views whose 3D changed again. The views' geometry is in
//! `drawing_view.rs`, what the sheet shows in `drawing_display.rs`.

use crate::command::{Cx, Pick, SelFilter, SelItem};
use crate::doc::FeatureId;
use crate::drawing::{self, ItemId, View};
use crate::drawing_source::{Resolved, Sources};
use crate::i18n::tr;
use crate::session::Session;
use crate::session_drawing_tables as tables;
use kangal_kernel::hlr::HlrError;

/// The commands that take a DXF file: a block, a title block.
const DXF_COMMANDS: [&str; 2] = ["drw_insert_dxf", "drw_sheet_template"];
/// The command that takes a table file.
const TABLE_COMMAND: &str = "drw_table_file";

/// The commands every document without features takes (a drawing, an
/// analysis): files, windows, the vault, undo, the camera, Properties.
pub(crate) fn is_general(id: &str) -> bool {
    crate::vault_bridge::is_vault_command(id)
        || matches!(
            id,
            "new"
                | "new_product"
                | "new_drawing"
                | "new_analysis"
                | "new_design_graph"
                | "open"
                | "save"
                | "save_as"
                | "save_all"
                | "new_from"
                | "save_as_new"
                | "save_management"
                | "send_to_directory"
                | "desk"
                | "links"
                | "close"
                | "exit"
                | "undo"
                | "redo"
                | "fit_all"
                | "zoom_area"
                | "options"
                | "view_background"
                | "shortcuts"
                | "about"
                | "open_guide"
                | "report_problem"
                | "window_next"
                | "window_previous"
                | "properties"
                | "document_units"
                | "save_bug_report"
                | "journal_save"
                | "journal_run"
        )
}

/// Does `filter` take `item` in a drawing?
pub(crate) fn accepts(cx: &Cx, filter: SelFilter, item: &SelItem) -> bool {
    let SelItem::Feature(f) = item else {
        return false;
    };
    let Some(d) = cx.doc.drawing() else {
        return false;
    };
    match filter {
        SelFilter::DrawingView => d.view(f.0).is_some(),
        SelFilter::DrawingSheet => d.sheet(f.0).is_some(),
        SelFilter::DrawingDimension => d
            .annotation_view(f.0)
            .is_some_and(|v| v.dimensions.iter().any(|x| x.id == f.0)),
        SelFilter::DrawingNote => cx.doc.drawing().is_some_and(|d| d.has_note(f.0)),
        SelFilter::DrawingReference => {
            *f == drawing::reference_item() && cx.drawing.picked.is_some()
        }
        _ => false,
    }
}

/// The sheets, and the views and other things on sheets (2D blocks), a
/// selection holds.
pub(crate) fn selected_items(cx: &Cx) -> (Vec<ItemId>, Vec<ItemId>) {
    let Some(d) = cx.doc.drawing() else {
        return Default::default();
    };
    let mut sheets = Vec::new();
    let mut views = Vec::new();
    for item in &cx.selection {
        if let SelItem::Feature(f) = item {
            if d.sheet(f.0).is_some() {
                sheets.push(f.0);
            } else if d.view(f.0).is_some()
                || d.block(f.0).is_some()
                || d.annotation_view(f.0).is_some()
                || d.is_sheet_item(f.0)
            {
                views.push(f.0);
            }
        }
    }
    (sheets, views)
}

/// Is view `v` behind its source? Only when the source is open: a drawing
/// whose 3D is not open shows what it last projected.
pub fn view_out_of_date(sources: &Sources, v: &View) -> bool {
    let Some(src) = v.source.as_deref().and_then(|id| sources.get(id)) else {
        return false;
    };
    v.cache.fingerprint.as_deref() != Some(src.print_for(&v.look).as_str())
}

/// Projects view `v` from its source again, when that is open. True when
/// its cache changed.
#[doc(hidden)]
pub fn reproject(sources: &Sources, v: &mut View) -> bool {
    try_reproject(sources, v).unwrap_or_else(|e| {
        log::warn!(target: "kangal_core::drawing", "view {} not projected: {e:?}", v.name);
        false
    })
}

/// [`reproject`] that says why the view could not be made; `v` is then as it
/// was.
pub fn try_reproject(sources: &Sources, v: &mut View) -> Result<bool, HlrError> {
    let Some(src) = v.source.as_deref().and_then(|id| sources.get(id)) else {
        return Ok(false);
    };
    if v.look.unfolded && src.flat.is_none() {
        // No sheet metal any more: the view stays as it was, out of date.
        return Ok(false);
    }
    if !src.has_scenes(&v.look) {
        // Nor when a named view it shows the product in is gone.
        return Ok(false);
    }
    let mut cache = crate::drawing_view::project_source(v, src)?;
    cache.fingerprint = Some(src.print_for(&v.look));
    let old = std::mem::replace(&mut v.cache, cache);
    crate::view_rules::follow_edges(v);
    let changed = old != v.cache;
    // Dimensions and annotations follow the edges they refer to.
    crate::drawing_dim::refresh(v);
    crate::drawing_annot::refresh(v);
    crate::drawing_annot::refresh_links(v, &src.links);
    crate::drawing_part_notes::refresh(v, &src.notes);
    crate::drawing_weld::refresh(v, &src.welds);
    let shown = src.shown(v.look.unfolded);
    let solids: Vec<_> = shown.solids.iter().collect();
    crate::drawing_hole::refresh(v, &shown.holes, &solids);
    Ok(changed)
}

/// Projects view `id` of `d` again, as [`reproject`], after it has followed
/// the view it is made from (`drawing_cut::follow`).
#[doc(hidden)]
pub fn reproject_view(sources: &Sources, d: &mut drawing::Drawing, id: ItemId) {
    let parent = d.view(id).and_then(|(_, v)| v.kind.parent());
    let parent = parent.and_then(|p| d.view(p)).map(|(_, p)| p.clone());
    if let Some(v) = d.view_mut(id) {
        if let Some(p) = &parent {
            crate::drawing_cut::follow(p, v);
        }
        reproject(sources, v);
    }
    crate::hatch_looks::settle(d, id);
}

/// Takes the rows of every bill of material of `d` again from the product
/// its view shows, when that is open.
pub(crate) fn refresh_boms(sources: &Sources, d: &mut drawing::Drawing) {
    use crate::drawing_annot::TableContent;
    let found: Vec<(ItemId, Option<String>)> =
        d.views().map(|v| (v.id, v.source.clone())).collect();
    let mut holes = hole_tables(sources, d);
    let points = |t: &crate::drawing_annot::SheetTable| match &t.content {
        TableContent::Points { view, .. } => Some(*view),
        _ => None,
    };
    let bends: Vec<_> = (d.views())
        .map(|v| (v.id, crate::bend_rows::rows(v)))
        .collect();
    let tables = d.sheets.iter().flat_map(|s| &s.tables);
    let caches: Vec<(ItemId, drawing::ViewCache)> = tables
        .filter_map(points)
        .filter_map(|id| Some((id, d.view(id)?.1.cache.clone())))
        .collect();
    for t in d.sheets.iter_mut().flat_map(|s| s.tables.iter_mut()) {
        match &mut t.content {
            TableContent::Points { view, rows, .. } => {
                if let Some((_, cache)) = caches.iter().find(|(id, _)| id == view) {
                    crate::drawing_points::refresh(rows, cache);
                }
            }
            TableContent::Bom {
                view,
                rows: r,
                recap,
                look,
                ..
            } => {
                let src = found
                    .iter()
                    .find(|(id, _)| id == view)
                    .and_then(|(_, s)| s.as_deref())
                    .and_then(|s| sources.get(s));
                if let Some(src) = src {
                    *r = src.rows(look.levels).as_ref().clone();
                    if let Some(recap) = recap {
                        *recap = src.recap.as_ref().clone();
                    }
                }
            }
            TableContent::Holes { rows, .. } => {
                if let Some(now) = holes.remove(&t.id) {
                    *rows = now;
                }
            }
            TableContent::Bends { view, rows } => {
                if let Some((_, now)) = bends.iter().find(|(id, _)| id == view) {
                    rows.clone_from(now);
                }
            }
            TableContent::Cells { .. } => {}
        }
    }
    for v in d.sheets.iter_mut().flat_map(|s| s.views.iter_mut()) {
        let source = v.source.as_deref().and_then(|s| sources.get(s));
        if let Some(src) = source {
            follow_balloons(src, &mut v.annotations);
        }
    }
}

/// The rows every hole table of `d` has now, by its id; none for one whose 3D
/// is not open.
fn hole_tables(
    sources: &Sources,
    d: &drawing::Drawing,
) -> std::collections::BTreeMap<ItemId, Vec<crate::drawing_annot::HoleRow>> {
    let rows = |t: &crate::drawing_annot::SheetTable| {
        let crate::drawing_annot::TableContent::Holes { view, look, .. } = &t.content else {
            return None;
        };
        let (_, v) = d.view(*view)?;
        // By their numbers in the document, as the lines of the view have them.
        let src = sources.get(v.source.as_deref()?)?.shown(v.look.unfolded);
        let solids: Vec<_> = src.solids.iter().collect();
        let rows = crate::drawing_hole::filled(v, &solids, &src.holes, *look);
        Some((t.id, rows))
    };
    let tables = d.sheets.iter().flat_map(|s| &s.tables);
    tables.filter_map(rows).collect()
}

/// The balloons that show the number of a part say what the product holds
/// for it now. One whose part is gone keeps what it said.
fn follow_balloons(src: &Resolved, notes: &mut [crate::drawing_annot::Annotation]) {
    use crate::drawing_annot::AnnotKind;
    let labels = crate::drawing_bom::labels(&src.bom);
    for a in notes {
        if let AnnotKind::Balloon {
            text, part, more, ..
        } = &mut a.kind
        {
            let of = |text: &mut String, part: &Option<String>| {
                let row = (part.as_ref()).and_then(|p| src.bom.iter().position(|r| r.key == *p));
                if let Some(row) = row {
                    text.clone_from(&labels[row]);
                }
            };
            of(text, part);
            more.iter_mut().for_each(|m| of(&mut m.text, &m.part));
        }
    }
}

/// What a row of the drawing tree is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DrawingRowKind {
    /// The drawing at the top.
    Drawing,
    Sheet,
    /// A view, with the key of its kind (`front`, `section`, ...:
    /// `ViewKind::key`).
    View(&'static str),
}

/// One row of the drawing's tree.
#[derive(Clone, Debug, PartialEq)]
pub struct DrawingRow {
    pub depth: usize,
    pub kind: DrawingRowKind,
    /// `Drawing1`, `Sheet.1`, `Front view`.
    pub text: String,
    /// What a click on the row selects (`Session::click`).
    pub item: FeatureId,
    /// The active sheet (underlined).
    pub active: bool,
    /// A view behind its 3D, or whose 3D was not found, in words.
    pub problem: Option<String>,
    /// The view is behind its 3D (the tree marks it to update; a missing
    /// 3D is marked failed).
    pub out_of_date: bool,
}

impl Session {
    /// Is this a drawing document?
    pub fn is_drawing(&self) -> bool {
        self.cx.doc.is_drawing()
    }

    /// The drawing's tree: the drawing, its sheets, below each its views.
    /// Empty when the document is not a drawing.
    pub fn drawing_tree(&self) -> Vec<DrawingRow> {
        let Some(d) = self.cx.doc.drawing() else {
            return Vec::new();
        };
        let mut rows = vec![DrawingRow {
            depth: 0,
            kind: DrawingRowKind::Drawing,
            text: self.cx.doc.state.name.clone(),
            item: drawing::root_item(),
            active: false,
            problem: None,
            out_of_date: false,
        }];
        for sheet in &d.sheets {
            rows.push(DrawingRow {
                depth: 1,
                kind: DrawingRowKind::Sheet,
                text: sheet.name.clone(),
                item: drawing::item(sheet.id),
                active: sheet.id == d.active_sheet,
                problem: None,
                out_of_date: false,
            });
            for v in &sheet.views {
                rows.push(DrawingRow {
                    depth: 2,
                    kind: DrawingRowKind::View(
                        if v.look.unfolded && v.kind == drawing::ViewKind::Front {
                            "unfolded"
                        } else {
                            v.kind.key()
                        },
                    ),
                    text: v.name.clone(),
                    item: drawing::item(v.id),
                    active: false,
                    problem: self.view_problem(v),
                    out_of_date: !self
                        .cx
                        .drawing
                        .missing
                        .contains_key(v.source.as_deref().unwrap_or(""))
                        && view_out_of_date(&self.cx.drawing, v),
                });
            }
        }
        rows
    }

    fn view_problem(&self, v: &View) -> Option<String> {
        let Some(id) = v.source.as_deref() else {
            let lost = crate::drawing_dim::lost_count(v);
            return (lost > 0)
                .then(|| tr(self.lang, "drw_dims_lost").replace("{}", &lost.to_string()));
        };
        let d = self.cx.doc.drawing()?;
        let name = d.link(id).map_or_else(String::new, |l| {
            l.path
                .clone()
                .unwrap_or_else(|| format!("{}.{}", l.name, l.kind.extension()))
        });
        if let Some(at) = self.cx.drawing.missing.get(id) {
            return Some(
                tr(self.lang, "drw_source_missing")
                    .replacen("{}", &name, 1)
                    .replacen("{}", at, 1),
            );
        }
        if view_out_of_date(&self.cx.drawing, v) {
            return Some(tr(self.lang, "drw_view_out_of_date").replace("{}", &name));
        }
        let source = self.cx.drawing.get(id);
        let gone = source.map_or(0, |s| crate::drawing_weld::gone_count(v, &s.welds));
        if gone > 0 {
            return Some(tr(self.lang, "drw_welds_gone").replace("{}", &gone.to_string()));
        }
        let lost = crate::drawing_dim::lost_count(v);
        if lost > 0 {
            return Some(tr(self.lang, "drw_dims_lost").replace("{}", &lost.to_string()));
        }
        let untrue = crate::drawing_true::false_count(d, v, &self.cx.drawing);
        (untrue > 0).then(|| tr(self.lang, "drw_dims_slanted").replace("{}", &untrue.to_string()))
    }

    /// Is some view of the drawing behind the 3D it shows, or a table behind
    /// its file (Update projects the one again and reads the other)?
    pub fn drawing_out_of_date(&self) -> bool {
        self.cx.doc.drawing().is_some_and(|d| {
            d.views().any(|v| view_out_of_date(&self.cx.drawing, v))
                || tables::out_of_date(&self.cx.drawing, d)
        })
    }

    /// The 3D documents the drawing's views can show (what the workspace
    /// keeps in `Cx::drawing`); a session without a workspace fills it
    /// itself (tests, agents).
    pub fn drawing_sources(&self) -> &Sources {
        &self.cx.drawing
    }

    pub fn drawing_sources_mut(&mut self) -> &mut Sources {
        &mut self.cx.drawing
    }

    /// Does the drawing's running Front View wait for a plane in a 3D
    /// window (`workspace_drawing.rs` hands one over)?
    pub fn wants_reference(&self) -> bool {
        self.active.as_ref().is_some_and(|c| {
            c.id() == "drw_front_view" && c.request().pick == Some(SelFilter::DrawingReference)
        })
    }

    /// What File > Import and Insert DXF offer to choose: the name of the
    /// filter and its extensions. A drawing takes DXF files, a part STL
    /// and STEP files.
    pub fn import_filter(&self) -> (&'static str, &'static [&'static str]) {
        if self.artisan_desk.awaits_file {
            ("Artisan blocks", &[crate::artisan_block_file::EXTENSION])
        } else if self.active_id() == Some("know_design_table") {
            ("Design table (CSV, tab text)", &["csv", "txt", "tsv"])
        } else if self.reads_recording() {
            ("Sound files (WAV)", &["wav"])
        } else if self.reads_curve_table() {
            (
                "Tables of points (CSV, text)",
                &["csv", "txt", "tsv", "dat", "asc", "xyz"],
            )
        } else if crate::product_file::waits(self.active_id()) {
            ("STEP files", &["stp", "step"])
        } else if self.active_id() == Some("gt_image_texture") {
            ("PNG images", &["png"])
        } else if self.active_id() == Some(TABLE_COMMAND) {
            ("Tables (CSV, tab text)", &["csv", "txt", "tsv"])
        } else if self.cx.doc.is_drawing() {
            ("DXF files", &["dxf"])
        } else if self.cx.active_sketch.is_some() {
            ("DXF and SVG files", crate::import::drawn::EXTENSIONS)
        } else {
            (
                "Meshes, points, STEP, IGES, IDF and printer path files",
                crate::import::EXTENSIONS,
            )
        }
    }

    /// The front end read file `name` for the drawing: a DXF file goes to
    /// the running Insert DXF, which places it. False, with a notice, when
    /// it is no DXF file or no Insert DXF waits for it.
    pub(crate) fn drawing_import(&mut self, name: &str, bytes: &[u8]) -> bool {
        let file = name.rsplit(['/', '\\']).next().unwrap_or(name).to_owned();
        if self.active_id() == Some(TABLE_COMMAND) {
            return self.drawing_import_table(name, bytes);
        }
        let waiting = self
            .active
            .as_ref()
            .is_some_and(|c| DXF_COMMANDS.contains(&c.id()));
        if !file.to_ascii_lowercase().ends_with(".dxf") {
            self.give_notice_of("err_drw_import_kind", file);
            return false;
        }
        // A file that comes unasked (a script sends it) starts Insert DXF,
        // which need not ask for one then.
        if !waiting {
            if !self.run(DXF_COMMANDS[0]) {
                return false;
            }
            self.cx.file_request = None;
        }
        match crate::export::dxf_import::read(bytes) {
            Ok(dxf) => {
                self.cx.drawing.dxf = Some((file, dxf));
                if let Some(cmd) = self.active.as_mut() {
                    cmd.sync(&mut self.cx);
                }
                self.generation += 1;
                true
            }
            Err(e) => {
                self.give_notice_of("err_drw_dxf_read", format!("{file}: {e}"));
                false
            }
        }
    }

    /// The rows of a table file go to the running Table from File.
    fn drawing_import_table(&mut self, name: &str, bytes: &[u8]) -> bool {
        let text = crate::import::legacy::text(bytes);
        match crate::params::table::read_cells(&text) {
            Ok(rows) => {
                self.cx.drawing.table = Some((name.to_owned(), rows));
                if let Some(cmd) = self.active.as_mut() {
                    cmd.sync(&mut self.cx);
                }
                self.generation += 1;
                true
            }
            Err(e) => {
                let (key, detail) = e.key();
                self.give_notice_of(key, detail);
                false
            }
        }
    }

    /// The cursor is over the sheet at `p` (sheet mm): a command that
    /// takes sheet points follows it (a dimension being placed). False when
    /// none does.
    pub fn drawing_hover(&mut self, p: glam::DVec2) -> bool {
        if !self.drawing_wants_point() || !p.is_finite() {
            return false;
        }
        let Some(cmd) = self.active.as_mut() else {
            return false;
        };
        cmd.sheet_hover(&self.cx, p);
        true
    }

    pub fn drawing_wants_point(&self) -> bool {
        self.cx.doc.is_drawing() && self.active.as_ref().is_some_and(|c| c.request().point)
    }

    /// The selected views whose 3D is open: Update projects them again also
    /// when it has not changed, so that a view made by an earlier version
    /// of the program has its lines as they are found now.
    fn views_to_renew(&self) -> Vec<ItemId> {
        let Some(d) = self.cx.doc.drawing() else {
            return Vec::new();
        };
        let open = |v: &View| {
            let source = v.source.as_deref();
            source.is_some_and(|s| self.cx.drawing.get(s).is_some())
        };
        let mut views = selected_items(&self.cx).1;
        views.retain(|id| d.view(*id).is_some_and(|(_, v)| open(v)));
        views
    }

    /// Update of a drawing: every view whose 3D changed and every one
    /// selected is projected again and every table whose file changed gets
    /// its rows, as one undo step.
    pub(crate) fn update_drawing(&mut self) {
        let renew = self.views_to_renew();
        let Some(d) = self.cx.doc.drawing() else {
            return;
        };
        let stale: Vec<ItemId> = d
            .views()
            .filter(|v| renew.contains(&v.id) || view_out_of_date(&self.cx.drawing, v))
            .map(|v| v.id)
            .collect();
        if stale.is_empty() && !tables::out_of_date(&self.cx.drawing, d) {
            return;
        }
        self.cx.doc.checkpoint();
        let sources = std::mem::take(&mut self.cx.drawing);
        if let Some(d) = self.cx.doc.drawing_mut() {
            crate::drawing_paper::renew(&sources, d, stale);
        }
        self.cx.drawing = sources;
    }

    /// Delete in a drawing: the selected views (with the views made from
    /// them) and sheets (not the last one). False when nothing went.
    pub(crate) fn delete_in_drawing(&mut self) -> bool {
        let (sheets, views) = selected_items(&self.cx);
        let Some(d) = self.cx.doc.drawing() else {
            return false;
        };
        if views.is_empty() && (sheets.is_empty() || d.sheets.len() < 2) {
            return false;
        }
        self.cx.doc.checkpoint();
        let mut last = false;
        if let Some(d) = self.cx.doc.drawing_mut() {
            d.remove_views(&views);
            for s in sheets {
                last |= !d.remove_sheet(s);
            }
        }
        if last {
            self.give_notice("err_drw_last_sheet", None);
        }
        self.cx.selection.clear();
        true
    }

    /// Whether `id` can run on a drawing; `None` leaves it to the
    /// command's own rule. Drafting's commands are its own; of the others
    /// only the general ones run.
    pub(crate) fn drawing_enabled(&self, id: &str, of_workbench: bool) -> Option<bool> {
        if !self.cx.doc.is_drawing() || of_workbench {
            return None;
        }
        let general = is_general(id)
            || crate::drawing_export::DRAWING_EXPORTS.contains(&id)
            || matches!(id, "compare_shapes" | "export_drawings" | "open_parts");
        match id {
            "delete" => {
                let (sheets, views) = selected_items(&self.cx);
                let many = self.cx.doc.drawing().is_some_and(|d| d.sheets.len() > 1);
                Some(!views.is_empty() || (!sheets.is_empty() && many))
            }
            "update" => Some(
                self.drawing_out_of_date()
                    || self.has_linked_files()
                    || !self.views_to_renew().is_empty(),
            ),
            _ if general => None,
            _ => Some(false),
        }
    }

    /// What a selection box of a drawing command shows for `pick`.
    pub(crate) fn drawing_pick_name(&self, pick: &Pick) -> Option<String> {
        match pick {
            Pick::Feature(f) => self.drawing_item_name(*f),
            _ => None,
        }
    }

    /// The name of a thing of the drawing: a sheet, a view, a dimension
    /// (what it says), a note, a table, a block.
    pub fn drawing_item_name(&self, f: FeatureId) -> Option<String> {
        let d = self.cx.doc.drawing()?;
        if f == drawing::root_item() {
            return Some(self.cx.doc.state.name.clone());
        }
        if f == drawing::reference_item() {
            return Some(
                self.cx
                    .drawing
                    .picked
                    .as_ref()
                    .map_or_else(String::new, |p| p.name.clone()),
            );
        }
        if let Some(s) = d.sheet(f.0) {
            return Some(s.name.clone());
        }
        if let Some(v) = d.annotation_view(f.0) {
            if let Some(dim) = v.dimensions.iter().find(|x| x.id == f.0) {
                return Some(dim.label_with(v.words()));
            }
            if let Some(a) = v.annotations.iter().find(|a| a.id == f.0) {
                return Some(a.label());
            }
            return v.gdt.iter().find(|n| n.id == f.0).map(|n| n.label());
        }
        if let Some(b) = d.block(f.0) {
            return Some(b.name.clone());
        }
        for s in &d.sheets {
            if let Some(a) = s.annotations.iter().find(|a| a.id == f.0) {
                return Some(a.label());
            }
            if let Some(t) = s.tables.iter().find(|t| t.id == f.0) {
                return Some(t.label());
            }
        }
        d.view(f.0).map(|(_, v)| v.name.clone())
    }
}

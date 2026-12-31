// SPDX-License-Identifier: AGPL-3.0-or-later
//! The marking commands of Drafting (docs/design/drafting.md section 14):
//! Arrow, Datum Target, Welding Symbol, Coordinate Dimension and Hole Table.
//! Like the other annotation tools (`drawing_annots`) they take clicks on the
//! sheet; what they make belongs to the view whose edge the first click picked,
//! else to the sheet. One undo step each; an empty selection never errors, OK
//! only says what is missing.

use super::bill_look::LookRows;
use super::click_refusal::after_click;
use super::dim_rows::choice;
use super::drawing_annots::{
    add, check_cells, default_at, edit, need_drawing, owner_at, point_request, target_at, to_owner,
    view_of, Owner,
};
use super::drawing_dims::{slanted, vertex_at};
use super::kept_rows;
use crate::cell_formulas::CellFault;
use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::drawing::{self, ItemId};
use crate::drawing_annot::{
    AnnotKind, CellsLook, SheetTable, StoredFinish, StoredWeld, StoredWeldSide, TableContent,
    Target,
};
use crate::drawing_hole::HoleTableLook;
use crate::drawing_true::REFUSED;
use glam::DVec2;

/// A vertex under `p` (a line's end, a circle's centre), else an edge, as
/// a target.
fn point_target_at(cx: &Cx, p: DVec2) -> Option<(ItemId, Target)> {
    if let Some((view, edge, q)) = vertex_at(cx, p, None) {
        return Some((
            view,
            Target::Edge {
                edge,
                near: q.to_array(),
            },
        ));
    }
    target_at(cx, p)
}

// ---- Arrow --------------------------------------------------------------------------------

/// `drw_arrow`: Arrow. Two clicks: the tail, then the head.
#[derive(Default)]
pub struct ArrowTool {
    tail: Option<(Owner, DVec2)>,
}

impl Command for ArrowTool {
    fn id(&self) -> &'static str {
        "drw_arrow"
    }

    fn prompt(&self) -> &'static str {
        if self.tail.is_some() {
            "prompt_drw_arrow_head"
        } else {
            "prompt_drw_arrow_tail"
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: true,
            dialog: false,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        need_drawing(cx)
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        let Some((owner, from)) = self.tail else {
            let owner = owner_at(cx, p);
            self.tail = Some((owner, to_owner(cx, owner, p)));
            return Flow::Continue;
        };
        let at = to_owner(cx, owner, p);
        if at.distance(from) < 1e-9 {
            return Flow::Continue;
        }
        let kind = AnnotKind::Arrow {
            from: from.to_array(),
        };
        add(cx, owner, kind, at).unwrap_or(Flow::Continue)
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Err(if self.tail.is_some() {
            "prompt_drw_arrow_head"
        } else {
            "prompt_drw_arrow_tail"
        })
    }
}

// ---- Datum Target -------------------------------------------------------------------------

/// `drw_datum_target`: Datum Target. A click on an edge or
/// vertex, then where the label circle goes.
pub struct DatumTargetTool {
    target: Option<(ItemId, Target)>,
    label: String,
    area: String,
    diameter: f64,
    /// Why the last click could not make it (`Command::take_refusal`).
    refused: Option<&'static str>,
}

impl DatumTargetTool {
    pub fn new() -> Self {
        DatumTargetTool {
            target: None,
            label: "A1".into(),
            area: String::new(),
            diameter: 0.0,
            refused: None,
        }
    }

    fn place(&mut self, cx: &mut Cx, at: Option<DVec2>) -> Result<Flow, &'static str> {
        let (view, target) = self.target.clone().ok_or("err_drw_note_target")?;
        let label = self.label.trim().to_uppercase();
        if label.is_empty() {
            return Err("err_drw_text_empty");
        }
        let owner = Owner::View(view);
        let at = at.unwrap_or_else(|| default_at(cx, owner, target.point()));
        let kind = AnnotKind::DatumTarget {
            label,
            area: self.area.trim().to_owned(),
            radius: (self.diameter / 2.0).max(0.0),
            target,
        };
        kept_rows::remember(cx, self, &["f_drw_datum_target_diameter"]);
        add(cx, owner, kind, at)
    }
}

impl Command for DatumTargetTool {
    fn id(&self) -> &'static str {
        "drw_datum_target"
    }

    fn prompt(&self) -> &'static str {
        if self.target.is_some() {
            "prompt_drw_note_place"
        } else {
            "prompt_drw_leader_pick"
        }
    }

    fn request(&self) -> Request {
        point_request()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        kept_rows::recall(cx, self, &["f_drw_datum_target_diameter"]);
        need_drawing(cx)
    }

    fn fields(&self) -> Vec<Field> {
        vec![
            edit("f_drw_datum_target_label"),
            edit("f_drw_datum_target_area"),
            Field {
                key: "f_drw_datum_target_diameter",
                value: FieldValue::Length(self.diameter),
            },
        ]
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let ("f_drw_datum_target_diameter", FieldValue::Length(v)) = (key, value) {
            self.diameter = v.max(0.0);
        }
    }

    fn text(&self, key: &str, _lang: crate::i18n::Lang) -> String {
        match key {
            "f_drw_datum_target_label" => self.label.clone(),
            "f_drw_datum_target_area" => self.area.clone(),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        match key {
            "f_drw_datum_target_label" => self.label = text.to_owned(),
            "f_drw_datum_target_area" => self.area = text.to_owned(),
            _ => {}
        }
        Ok(())
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        let Some((view, _)) = &self.target else {
            self.target = point_target_at(cx, p);
            return Flow::Continue;
        };
        let at = to_owner(cx, Owner::View(*view), p);
        let made = self.place(cx, Some(at));
        after_click(&mut self.refused, made)
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.place(cx, None)
    }
}

// ---- Welding Symbol -----------------------------------------------------------------------

/// `drw_weld`: Welding Symbol (ISO 2553). A click on the joint's
/// edge, then where the reference line's elbow goes.
pub struct WeldTool {
    target: Option<(ItemId, Target)>,
    weld: usize,
    side: usize,
    size: String,
    length: String,
    finish: usize,
    all_around: bool,
    field: bool,
    tail: String,
    /// The weld of the product it stands for; 0: typed here.
    seam: u32,
}

/// The rows a welding symbol takes from the last one.
const WELD_KEPT: &[&str] = &[
    "f_drw_weld_kind",
    "f_drw_weld_side",
    "f_drw_weld_size",
    "f_drw_weld_length",
    "f_drw_weld_finish",
    "f_drw_weld_all_around",
    "f_drw_weld_field",
    "f_drw_weld_tail",
];

impl WeldTool {
    pub fn new() -> Self {
        WeldTool {
            target: None,
            weld: 0,
            side: 0,
            size: "a5".into(),
            length: String::new(),
            finish: 0,
            all_around: false,
            field: false,
            tail: String::new(),
            seam: 0,
        }
    }

    fn place(&mut self, cx: &mut Cx, at: Option<DVec2>) -> Result<Flow, &'static str> {
        let (view, target) = self.target.clone().ok_or("err_drw_note_target")?;
        let owner = Owner::View(view);
        let at = at.unwrap_or_else(|| default_at(cx, owner, target.point()));
        let source = view_of(cx, view).and_then(|v| cx.drawing.get(v.source.as_deref()?));
        let sign = match self.seam {
            0 => None,
            n => {
                let mut all = source.iter().flat_map(|r| r.welds.iter());
                let sign = all.find(|w| w.number == n && w.weld.is_some());
                Some(sign.cloned().ok_or("err_drw_weld_seam")?)
            }
        };
        let mut kind = AnnotKind::Weld {
            weld: StoredWeld::ALL[self.weld.min(StoredWeld::ALL.len() - 1)],
            side: StoredWeldSide::ALL[self.side.min(StoredWeldSide::ALL.len() - 1)],
            size: self.size.trim().to_owned(),
            length: self.length.trim().to_owned(),
            finish: StoredFinish::ALL[self.finish.min(StoredFinish::ALL.len() - 1)],
            all_around: self.all_around,
            field: self.field,
            tail: self.tail.trim().to_owned(),
            seam: sign.as_ref().map(|s| s.number),
            target,
        };
        match &sign {
            Some(sign) => {
                sign.write(&mut kind);
            }
            None => kept_rows::remember(cx, self, WELD_KEPT),
        }
        add(cx, owner, kind, at)
    }
}

impl Command for WeldTool {
    fn id(&self) -> &'static str {
        "drw_weld"
    }

    fn prompt(&self) -> &'static str {
        if self.target.is_some() {
            "prompt_drw_weld_place"
        } else {
            "prompt_drw_weld_pick"
        }
    }

    fn request(&self) -> Request {
        point_request()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        kept_rows::recall(cx, self, WELD_KEPT);
        need_drawing(cx)
    }

    fn fields(&self) -> Vec<Field> {
        let choice = |key, options, selected| Field {
            key,
            value: FieldValue::Choice { options, selected },
        };
        let seam = Field {
            key: "f_drw_weld_seam",
            value: FieldValue::Integer {
                value: i64::from(self.seam),
                min: 0,
                max: 99_999,
            },
        };
        let side = choice("f_drw_weld_side", StoredWeldSide::KEYS, self.side);
        if self.seam > 0 {
            return vec![seam, side];
        }
        vec![
            seam,
            choice("f_drw_weld_kind", StoredWeld::KEYS, self.weld),
            side,
            edit("f_drw_weld_size"),
            edit("f_drw_weld_length"),
            choice("f_drw_weld_finish", StoredFinish::KEYS, self.finish),
            Field {
                key: "f_drw_weld_all_around",
                value: FieldValue::Bool(self.all_around),
            },
            Field {
                key: "f_drw_weld_field",
                value: FieldValue::Bool(self.field),
            },
            edit("f_drw_weld_tail"),
        ]
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_drw_weld_kind", FieldValue::Choice { selected, .. }) => self.weld = selected,
            ("f_drw_weld_side", FieldValue::Choice { selected, .. }) => self.side = selected,
            ("f_drw_weld_finish", FieldValue::Choice { selected, .. }) => self.finish = selected,
            ("f_drw_weld_all_around", FieldValue::Bool(b)) => self.all_around = b,
            ("f_drw_weld_field", FieldValue::Bool(b)) => self.field = b,
            ("f_drw_weld_seam", FieldValue::Integer { value, .. }) => {
                self.seam = u32::try_from(value).unwrap_or(0);
            }
            _ => {}
        }
    }

    fn text(&self, key: &str, _lang: crate::i18n::Lang) -> String {
        match key {
            "f_drw_weld_size" => self.size.clone(),
            "f_drw_weld_length" => self.length.clone(),
            "f_drw_weld_tail" => self.tail.clone(),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        match key {
            "f_drw_weld_size" => self.size = text.to_owned(),
            "f_drw_weld_length" => self.length = text.to_owned(),
            "f_drw_weld_tail" => self.tail = text.to_owned(),
            _ => {}
        }
        Ok(())
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        let Some((view, _)) = &self.target else {
            self.target = target_at(cx, p);
            return Flow::Continue;
        };
        let at = to_owner(cx, Owner::View(*view), p);
        self.place(cx, Some(at)).unwrap_or(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.place(cx, None)
    }
}

// ---- Coordinate Dimension -----------------------------------------------------------------

/// `drw_coord_dim`: 2D Coordinate Dimension. A click on a vertex
/// (a line's end, a circle's centre), then where its "(x, y)" goes. The
/// coordinates are the view's plane, from the model's origin, and follow
/// the 3D on Update.
#[derive(Default)]
pub struct CoordinateTool {
    target: Option<(ItemId, Target)>,
    /// Why the last click could not make it (`Command::take_refusal`).
    refused: Option<&'static str>,
}

impl CoordinateTool {
    fn place(&mut self, cx: &mut Cx, at: Option<DVec2>) -> Result<Flow, &'static str> {
        let (view, target) = self.target.clone().ok_or("err_drw_coord_target")?;
        let owner = Owner::View(view);
        let at = at.unwrap_or_else(|| default_at(cx, owner, target.point()));
        add(cx, owner, AnnotKind::Coordinate { target }, at)
    }
}

impl Command for CoordinateTool {
    fn id(&self) -> &'static str {
        "drw_coord_dim"
    }

    fn prompt(&self) -> &'static str {
        if self.target.is_some() {
            "prompt_drw_note_place"
        } else {
            "prompt_drw_coord_pick"
        }
    }

    fn request(&self) -> Request {
        point_request()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        need_drawing(cx)
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        let Some((view, _)) = &self.target else {
            // Only a vertex: a point of an edge has no meaning of its own.
            let vertex = vertex_at(cx, p, None);
            if vertex.as_ref().is_some_and(|(view, ..)| slanted(cx, *view)) {
                self.refused = Some(REFUSED);
                return Flow::Continue;
            }
            self.target = vertex.map(|(view, edge, q)| {
                (
                    view,
                    Target::Edge {
                        edge,
                        near: q.to_array(),
                    },
                )
            });
            return Flow::Continue;
        };
        let at = to_owner(cx, Owner::View(*view), p);
        let placed = self.place(cx, Some(at));
        after_click(&mut self.refused, placed)
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.place(cx, None)
    }
}

// ---- Hole Table ---------------------------------------------------------------------------

/// `drw_hole_table`: Hole Table. Pick a view (its box in the
/// dialog, or a click in its frame), then click where the table's top
/// left corner goes (OK: beside the view). The holes the view shows end
/// on are listed with their position from the view's origin (or from the
/// vertex clicked with the origin box active) and their diameter, tagged
/// A1, A2, B1 ... in the view, and found again on Update.
#[derive(Default)]
pub struct HoleTableTool {
    view: Option<ItemId>,
    origin: Option<DVec2>,
    /// The origin box is the active one.
    picking_origin: bool,
    /// What it lists.
    look: HoleTableLook,
    /// Why the last click could not make it (`Command::take_refusal`).
    refused: Option<&'static str>,
}

/// What a hole table lists: places and diameters, all of each hole, or a row
/// for each kind.
const HOLE_LISTS: &[&str] = &["drw_holes_places", "drw_holes_details", "drw_holes_kinds"];

fn lists(look: HoleTableLook) -> usize {
    match look {
        HoleTableLook { by_kind: true, .. } => 2,
        HoleTableLook { details: true, .. } => 1,
        _ => 0,
    }
}

impl HoleTableTool {
    fn make(&mut self, cx: &mut Cx, at: Option<DVec2>) -> Result<Flow, &'static str> {
        let view = self.view.ok_or("err_drw_hole_view")?;
        let v = view_of(cx, view).ok_or("err_drw_hole_view")?;
        if slanted(cx, view) {
            return Err(REFUSED);
        }
        let src = v.source.as_deref().ok_or("err_drw_hole_view")?;
        let src = cx.drawing.get(src).ok_or("err_drw_source_closed")?;
        let shown = src.shown(v.look.unfolded);
        let solids: Vec<_> = shown.solids.iter().collect();
        let rows = crate::drawing_hole::filled(v, &solids, &shown.holes, self.look);
        if rows.is_empty() {
            return Err("err_drw_no_holes");
        }
        let (lo, hi) = crate::drawing_display::view_rect(v, &cx.drawing);
        // The view's origin: the model's, not the middle of the view.
        let origin = self.origin.unwrap_or_else(|| v.model_origin()).to_array();
        let at = at.unwrap_or(DVec2::new(hi.x + 10.0, hi.y.max(lo.y)));
        cx.doc.checkpoint();
        let d = cx.doc.drawing_mut().ok_or("err_drw_no_drawing")?;
        let id = d.take_id();
        d.active_mut().tables.push(SheetTable {
            id,
            content: TableContent::Holes {
                view,
                origin,
                rows,
                look: self.look,
            },
            at: at.to_array(),
        });
        cx.selection = vec![SelItem::Feature(drawing::item(id))];
        Ok(Flow::Finish)
    }
}

impl Command for HoleTableTool {
    fn id(&self) -> &'static str {
        "drw_hole_table"
    }

    fn prompt(&self) -> &'static str {
        match (self.view.is_some(), self.picking_origin) {
            (_, true) => "prompt_drw_hole_origin",
            (false, _) => "prompt_drw_hole_view",
            (true, _) => "prompt_drw_table_place",
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: (self.view.is_none()).then_some(SelFilter::DrawingView),
            point: true,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        need_drawing(cx)?;
        // A view selected before the command is taken.
        let picked = cx.selection.iter().find_map(|s| match s {
            SelItem::Feature(f) => cx
                .doc
                .drawing()
                .and_then(|d| d.view(f.0))
                .map(|(_, v)| v.id),
            _ => None,
        });
        self.view = picked;
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        vec![
            Field {
                key: "f_drw_hole_view",
                value: FieldValue::Slot {
                    filled: self.view.map(|id| Pick::Feature(drawing::item(id))),
                    active: self.view.is_none() && !self.picking_origin,
                },
            },
            Field {
                key: "f_drw_hole_origin",
                value: FieldValue::Slot {
                    filled: self
                        .origin
                        .and(self.view)
                        .map(|id| Pick::Feature(drawing::item(id))),
                    active: self.picking_origin,
                },
            },
            choice("f_drw_hole_lists", HOLE_LISTS, lists(self.look)),
        ]
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_drw_hole_view", FieldValue::Slot { filled: None, .. }) => {
                self.view = None;
                self.picking_origin = false;
            }
            (
                "f_drw_hole_origin",
                FieldValue::Slot {
                    filled: None,
                    active,
                },
            ) => {
                self.picking_origin = active;
                self.origin = None;
            }
            ("f_drw_hole_origin", FieldValue::Slot { active, .. }) => self.picking_origin = active,
            ("f_drw_hole_lists", FieldValue::Choice { selected, .. }) => {
                self.look = HoleTableLook {
                    details: selected > 0,
                    by_kind: selected > 1,
                }
            }
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let SelItem::Feature(f) = item {
            if let Some((_, v)) = cx.doc.drawing().and_then(|d| d.view(f.0)) {
                self.view = Some(v.id);
            }
        }
        Flow::Continue
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        if self.picking_origin {
            if let Some((view, edge, _)) = vertex_at(cx, p, self.view) {
                self.view.get_or_insert(view);
                self.origin = Some(edge.point());
                self.picking_origin = false;
            }
            return Flow::Continue;
        }
        if self.view.is_none() {
            if let Owner::View(v) = owner_at(cx, p) {
                self.view = Some(v);
            }
            return Flow::Continue;
        }
        let made = self.make(cx, Some(p));
        after_click(&mut self.refused, made)
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.make(cx, None)
    }
}

// ---- Table Properties ---------------------------------------------------------------------

/// `drw_table_properties`: the properties of a bill of material (the
/// BOM properties): its recapitulation shown or not, the titles of the
/// columns the user adds after the standard ones, and their texts, one
/// line per part: `Part number | text | text`. A click in a table takes
/// it (the table selected before the command too).
#[derive(Default)]
pub struct TableProperties {
    table: Option<ItemId>,
    recap: bool,
    look: LookRows,
    columns: String,
    cells: String,
    /// The columns and formulas of a typed table, the columns as typed.
    typed: CellsLook,
    /// A typed table: its first row is a heading. `None`: a bill of material.
    header: Option<bool>,
    /// The file a table of texts follows, and whether it is to go on.
    file: Option<(String, bool)>,
}

/// The table on the active sheet whose box holds `p`.
fn table_at(cx: &Cx, p: DVec2) -> Option<ItemId> {
    let d = cx.doc.drawing()?;
    d.active()
        .tables
        .iter()
        .find(|t| {
            let (lo, hi) = t.rect(&d.active().style());
            p.cmpge(lo).all() && p.cmple(hi).all()
        })
        .map(|t| t.id)
}

impl TableProperties {
    fn take(&mut self, cx: &Cx, id: ItemId) {
        let Some(t) = cx.doc.drawing().and_then(|d| d.table(id)) else {
            return;
        };
        self.file = None;
        if let TableContent::Cells {
            rows,
            header,
            file,
            look,
        } = &t.content
        {
            self.typed = look.clone();
            self.table = Some(id);
            self.file = file.clone().map(|f| (f, true));
            self.header = Some(*header);
            let rows: Vec<String> = rows.iter().map(|r| r.join(" | ")).collect();
            self.cells = rows.join("\n");
            return;
        }
        let TableContent::Bom {
            recap,
            columns,
            cells,
            look,
            ..
        } = &t.content
        else {
            return;
        };
        self.header = None;
        self.table = Some(id);
        self.recap = recap.is_some();
        self.look.look = look.clone();
        self.columns = columns.join(", ");
        self.cells = cells
            .iter()
            .map(|(part, texts)| {
                std::iter::once(part.as_str())
                    .chain(texts.iter().map(String::as_str))
                    .collect::<Vec<_>>()
                    .join(" | ")
            })
            .collect::<Vec<_>>()
            .join("\n");
    }

    /// What is wrong with a formula typed.
    fn fault(&self) -> Option<CellFault> {
        let rows = crate::drawing_annot::parse_cells(self.cells.trim_end(), 1, 1);
        let mut faults = crate::cell_formulas::worked_out(&rows).1.into_iter();
        faults.next()
    }

    fn parsed(&self) -> (Vec<String>, std::collections::BTreeMap<String, Vec<String>>) {
        let columns: Vec<String> = self
            .columns
            .split(',')
            .map(|s| s.trim().to_owned())
            .filter(|s| !s.is_empty())
            .collect();
        let mut cells = std::collections::BTreeMap::new();
        for line in self.cells.lines() {
            let mut parts = line.split('|').map(|s| s.trim().to_owned());
            let Some(part) = parts.next().filter(|p| !p.is_empty()) else {
                continue;
            };
            let texts: Vec<String> = parts.take(columns.len()).collect();
            if texts.iter().any(|t| !t.is_empty()) {
                cells.insert(part, texts);
            }
        }
        (columns, cells)
    }
}

impl Command for TableProperties {
    fn id(&self) -> &'static str {
        "drw_table_properties"
    }

    fn prompt(&self) -> &'static str {
        "prompt_drw_table_pick"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: true,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        need_drawing(cx)?;
        let picked = cx.selection.iter().find_map(|s| match s {
            SelItem::Feature(f) => Some(f.0),
            _ => None,
        });
        if let Some(id) = picked {
            self.take(cx, id);
        }
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let table = Field {
            key: "f_drw_table",
            value: FieldValue::Slot {
                filled: self.table.map(|id| Pick::Feature(drawing::item(id))),
                active: self.table.is_none(),
            },
        };
        if let Some(header) = self.header {
            let flag = |key, on| Field {
                key,
                value: FieldValue::Bool(on),
            };
            let mut out = vec![table, flag("f_drw_table_header", header)];
            if let Some((_, follows)) = self.file {
                out.push(flag("f_drw_table_follows", follows));
            }
            // What the file says is changed in the file.
            if !matches!(self.file, Some((_, true))) {
                out.push(edit("f_drw_table_lines"));
                if self.fault().is_some() {
                    out.push(Field {
                        key: "f_drw_table_fault",
                        value: FieldValue::Text,
                    });
                }
            }
            out.push(edit("f_drw_table_columns"));
            return out;
        }
        let recap = Field {
            key: "f_drw_bom_recap",
            value: FieldValue::Bool(self.recap),
        };
        let mut out = vec![table, recap];
        out.extend(self.look.fields());
        out.extend([edit("f_drw_bom_columns"), edit("f_drw_bom_cells")]);
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_drw_table", FieldValue::Slot { filled: None, .. }) => {
                self.table = None;
                self.header = None;
            }
            ("f_drw_table_header", FieldValue::Bool(b)) => self.header = Some(b),
            ("f_drw_table_follows", FieldValue::Bool(b)) => {
                if let Some((_, follows)) = &mut self.file {
                    *follows = b;
                }
            }
            ("f_drw_bom_recap", FieldValue::Bool(b)) => self.recap = b,
            (key, value) => self.look.set_field(key, value),
        }
    }

    fn text(&self, key: &str, lang: crate::i18n::Lang) -> String {
        match key {
            "f_drw_bom_columns" => self.columns.clone(),
            "f_drw_bom_cells" | "f_drw_table_lines" => self.cells.clone(),
            "f_drw_table_columns" => self.typed.columns_text(),
            "f_drw_table_fault" => self.fault().map_or_else(String::new, |f| {
                format!("{}: {}", f.cell(), crate::i18n::tr(lang, f.key()))
            }),
            _ => self.look.text(key),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        match key {
            "f_drw_bom_columns" => self.columns = text.to_owned(),
            "f_drw_bom_cells" | "f_drw_table_lines" => self.cells = text.to_owned(),
            "f_drw_table_columns" => return self.typed.read_columns(text),
            _ => return self.look.set_text(key, text),
        }
        Ok(())
    }

    fn multiline(&self, key: &str) -> bool {
        matches!(key, "f_drw_bom_cells" | "f_drw_table_lines")
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        if let Some(id) = table_at(cx, p) {
            self.take(cx, id);
        }
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let id = self.table.ok_or("err_drw_no_bom")?;
        if let Some(header) = self.header {
            let same = cx.doc.drawing().and_then(|d| d.table(id));
            let file = self.file.as_ref().filter(|f| f.1).map(|f| f.0.clone());
            // Its size follows the lines typed; an empty line ends none.
            let typed = || crate::drawing_annot::parse_cells(self.cells.trim_end(), 1, 1);
            let rows = match same.map(|t| &t.content) {
                Some(TableContent::Cells { rows, .. }) if file.is_some() => rows.clone(),
                _ => typed(),
            };
            let mut look = self.typed.clone();
            // The cells of a file are texts, whatever they begin with.
            look.formulas = file.is_none() && crate::cell_formulas::any(&rows);
            let content = TableContent::Cells {
                rows,
                header,
                file,
                look,
            };
            check_cells(&content)?;
            if same.is_none_or(|t| t.content == content) {
                return Ok(Flow::Finish);
            }
            cx.doc.checkpoint();
            let d = cx.doc.drawing_mut().ok_or("err_drw_no_drawing")?;
            d.table_mut(id).ok_or("err_drw_no_bom")?.content = content;
            cx.selection = vec![SelItem::Feature(drawing::item(id))];
            return Ok(Flow::Finish);
        }
        let (new_columns, new_cells) = self.parsed();
        let new_look = self.look.look.clone();
        // The rows and the recapitulation as the product gives them now.
        let view = match cx
            .doc
            .drawing()
            .and_then(|d| d.table(id))
            .map(|t| &t.content)
        {
            Some(TableContent::Bom { view, .. }) => *view,
            _ => return Err("err_drw_no_bom"),
        };
        let now = view_of(cx, view)
            .and_then(|v| cx.drawing.get(v.source.as_deref()?))
            .map(|r| (r.rows(new_look.levels).clone(), r.recap.as_ref().clone()));
        let (rows_now, now) = now.unzip();
        // Other rows only where the levels asked for are others: what the
        // product changed comes with Update.
        let had = (cx.doc.drawing().and_then(|d| d.table(id))).is_some_and(
            |t| matches!(&t.content, TableContent::Bom { look, .. } if look.levels == new_look.levels),
        );
        let new_rows = match had {
            true => None,
            false => Some(rows_now.ok_or("err_drw_bom_closed")?),
        };
        cx.doc.checkpoint();
        let d = cx.doc.drawing_mut().ok_or("err_drw_no_drawing")?;
        let t = d.table_mut(id).ok_or("err_drw_no_bom")?;
        if let TableContent::Bom {
            rows,
            recap,
            columns,
            cells,
            look,
            ..
        } = &mut t.content
        {
            if let Some(new) = new_rows {
                *rows = new.as_ref().clone();
            }
            *look = new_look;
            *recap = match (self.recap, recap.take()) {
                (false, _) => None,
                (true, Some(old)) => Some(now.unwrap_or(old)),
                (true, None) => Some(now.unwrap_or_default()),
            };
            *columns = new_columns;
            *cells = new_cells;
        }
        cx.selection = vec![SelItem::Feature(drawing::item(id))];
        Ok(Flow::Finish)
    }
}

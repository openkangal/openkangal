// SPDX-License-Identifier: AGPL-3.0-or-later
//! The sheet commands of Drafting (docs/design/drafting.md, "Sheets"): the
//! New Drawing dialog (standard, paper format, orientation,
//! asked when a drawing is made) and Sheet Setup for the active sheet, New
//! Sheet, Rename, Delete and Activate Sheet, and the Properties of a view
//! (name, scale, hidden lines). Each change is one undo step.

use super::cut_rows::{self, CutRows};
use super::dim_rows::{choice, edit, flag};
use super::view_rows::ViewRows;
use crate::command::{
    more_heading, Command, Cx, Field, FieldValue, Flow, ListRow, Pick, Request, SelFilter, SelItem,
};
use crate::drawing::{
    self, DrawingSheet, ItemId, Orientation, Paper, Projection, MAX_PAPER, MIN_PAPER,
};
use crate::drawing_style::DrawingStyle;
use crate::drawing_view_look::ViewDress;

const STANDARDS: &[&str] = &["drw_iso"];

/// Slot `key` holding `item`, the box the next pick fills.
fn slot(key: &'static str, item: Option<ItemId>) -> Field {
    Field {
        key,
        value: FieldValue::Slot {
            filled: item.map(|id| Pick::Feature(drawing::item(id))),
            active: true,
        },
    }
}

fn picked_id(item: &SelItem) -> Option<ItemId> {
    match item {
        SelItem::Feature(f) => Some(f.0),
        _ => None,
    }
}

// ---- New Drawing, Sheet Setup ------------------------------------------------------------

/// `drw_new_drawing` (opened by File > New Drawing on the new drawing) and
/// `drw_sheet_setup` (the active sheet).
pub struct SheetSetup {
    new: bool,
    paper: usize,
    orientation: usize,
    projection: usize,
    scale: String,
    /// Width and height of a paper of another size, landscape.
    size: [f64; 2],
    frame: bool,
    block: bool,
    /// A new drawing gets the lines and letters of its paper.
    styled: bool,
    /// What the title block says, as typed ([`TITLE_ROWS`]).
    title: [String; 5],
}

/// The paper choices: the formats, then another size.
const PAPERS: &[&str] = &[
    "drw_paper_a0",
    "drw_paper_a1",
    "drw_paper_a2",
    "drw_paper_a3",
    "drw_paper_a4",
    "drw_paper_ansi_a",
    "drw_paper_ansi_b",
    "drw_paper_ansi_c",
    "drw_paper_ansi_d",
    "drw_paper_ansi_e",
    "drw_paper_custom",
];
const CUSTOM: usize = PAPERS.len() - 1;

/// The title block's rows: the drawing's own properties it is written from.
const TITLE_ROWS: [&str; 5] = [
    "f_drw_title",
    "f_drw_number",
    "f_drw_created_by",
    "f_drw_approved_by",
    "f_drw_revision",
];
const TITLE_CUSTOM: [&str; 3] = ["Created by", "Approved by", "Revision"];

impl SheetSetup {
    pub fn new_drawing() -> Self {
        Self::with(true)
    }

    pub fn sheet_setup() -> Self {
        Self::with(false)
    }

    fn with(new: bool) -> Self {
        SheetSetup {
            new,
            paper: 0,
            orientation: 0,
            projection: 0,
            scale: "1:1".into(),
            size: [600.0, 400.0],
            frame: true,
            block: true,
            styled: false,
            title: Default::default(),
        }
    }

    fn title_of(cx: &Cx) -> [String; 5] {
        let p = &cx.doc.state.properties;
        let [created, approved, revision] =
            TITLE_CUSTOM.map(|k| p.custom.get(k).cloned().unwrap_or_default());
        [
            p.description.clone().unwrap_or_default(),
            p.part_number.clone().unwrap_or_default(),
            created,
            approved,
            revision,
        ]
    }

    /// The active sheet as the dialog says.
    fn set_up(&self, s: &DrawingSheet) -> Result<DrawingSheet, &'static str> {
        let mut out = s.clone();
        out.scale = drawing::parse_scale(&self.scale).ok_or("err_drw_scale")?;
        out.orientation = [Orientation::Landscape, Orientation::Portrait][self.orientation];
        out.projection = [Projection::FirstAngle, Projection::ThirdAngle][self.projection];
        out.no_frame = !self.frame;
        out.no_title_block = !self.block;
        out.custom = None;
        if self.paper == CUSTOM {
            if !self
                .size
                .iter()
                .all(|v| (MIN_PAPER..=MAX_PAPER).contains(v))
            {
                return Err("err_drw_paper_size");
            }
            out.custom = Some(self.size);
        } else {
            out.paper = Paper::ALL[self.paper];
        }
        Ok(out)
    }
}

impl Command for SheetSetup {
    fn id(&self) -> &'static str {
        if self.new {
            "drw_new_drawing"
        } else {
            "drw_sheet_setup"
        }
    }

    fn prompt(&self) -> &'static str {
        "prompt_drw_sheet_setup"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let d = cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        let s = d.active();
        self.paper = s.paper.index();
        self.size = s.paper.landscape().to_array();
        if let Some(size) = s.custom {
            self.paper = CUSTOM;
            self.size = size;
        }
        self.orientation = s.orientation as usize;
        self.projection = s.projection as usize;
        self.scale = drawing::scale_text(s.scale);
        // A new drawing starts with what the options say.
        if self.new && !cx.doc.can_undo() {
            use crate::settings::{FRAME, ORIENTATION, PAPER, PROJECTION, STYLE, TITLE_BLOCK};
            self.paper = cx.options.choice(&PAPER);
            self.orientation = cx.options.choice(&ORIENTATION);
            self.projection = cx.options.choice(&PROJECTION);
            self.frame = cx.options.flag(&FRAME);
            self.block = cx.options.flag(&TITLE_BLOCK);
            self.styled = cx.options.flag(&STYLE);
        } else {
            self.frame = !s.no_frame;
            self.block = !s.no_title_block;
        }
        self.title = Self::title_of(cx);
        Ok(Flow::Continue)
    }

    fn refined(&self) -> bool {
        !self.new && (!self.frame || !self.block)
    }

    fn fields(&self) -> Vec<Field> {
        let length = |key, v| Field {
            key,
            value: FieldValue::Length(v),
        };
        let mut out = vec![
            choice("f_drw_standard", STANDARDS, 0),
            choice("f_drw_paper", PAPERS, self.paper),
        ];
        if self.paper == CUSTOM {
            out.push(length("f_drw_paper_width", self.size[0]));
            out.push(length("f_drw_paper_height", self.size[1]));
        }
        out.extend([
            choice("f_drw_orientation", Orientation::KEYS, self.orientation),
            choice("f_drw_projection", Projection::KEYS, self.projection),
            edit("f_drw_scale"),
            more_heading(),
            flag("f_drw_frame", self.frame),
            flag("f_drw_title_block", self.block),
        ]);
        if self.block {
            out.extend(TITLE_ROWS.map(edit));
        }
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_drw_paper", FieldValue::Choice { selected, .. }) => {
                self.paper = selected.min(CUSTOM);
                // Another size starts from the format chosen before.
                if let Some(p) = Paper::ALL.get(self.paper) {
                    self.size = p.landscape().to_array();
                }
            }
            ("f_drw_orientation", FieldValue::Choice { selected, .. }) => {
                self.orientation = selected.min(1)
            }
            ("f_drw_projection", FieldValue::Choice { selected, .. }) => {
                self.projection = selected.min(1)
            }
            ("f_drw_paper_width", FieldValue::Length(v)) => self.size[0] = v,
            ("f_drw_paper_height", FieldValue::Length(v)) => self.size[1] = v,
            ("f_drw_frame", FieldValue::Bool(b)) => self.frame = b,
            ("f_drw_title_block", FieldValue::Bool(b)) => self.block = b,
            _ => {}
        }
    }

    fn text(&self, key: &str, _lang: crate::i18n::Lang) -> String {
        if key == "f_drw_scale" {
            return self.scale.clone();
        }
        let row = TITLE_ROWS.iter().position(|k| *k == key);
        row.map(|i| self.title[i].clone()).unwrap_or_default()
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == "f_drw_scale" {
            self.scale = text.to_owned();
        } else if let Some(i) = TITLE_ROWS.iter().position(|k| *k == key) {
            self.title[i] = text.to_owned();
        }
        Ok(())
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let d = cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        let s = d.active();
        let sheet = self.set_up(s)?;
        // The set of the old paper gives way to that of the new one; one
        // typed by the user stays.
        let by_paper = d.style == Some(DrawingStyle::by_paper(s));
        let style = match by_paper || self.styled {
            true => Some(DrawingStyle::by_paper(&sheet)),
            false => d.style,
        };
        let title = Self::title_of(cx) != self.title;
        if sheet == *s && !title && style == d.style {
            return Ok(Flow::Finish);
        }
        // The setup of a new drawing is part of making it, not a change.
        let fresh = self.new && !cx.doc.can_undo();
        if !fresh {
            cx.doc.checkpoint();
        }
        if let Some(d) = cx.doc.drawing_mut() {
            *d.active_mut() = sheet;
            d.style = style;
            d.dress();
        }
        if title {
            let given = |t: &String| Some(t.trim().to_owned()).filter(|t| !t.is_empty());
            let p = &mut cx.doc.state.properties;
            p.description = given(&self.title[0]);
            p.part_number = given(&self.title[1]);
            for (key, text) in TITLE_CUSTOM.iter().zip(&self.title[2..]) {
                match given(text) {
                    Some(t) => {
                        p.custom.insert((*key).to_owned(), t);
                    }
                    None => {
                        p.custom.remove(*key);
                    }
                }
            }
        }
        if fresh {
            cx.doc.mark_saved();
        }
        Ok(Flow::Finish)
    }
}

// ---- New Sheet ---------------------------------------------------------------------------

/// `drw_new_sheet`: a sheet like the active one, `Sheet.n`, made active.
#[derive(Default)]
pub struct NewSheet;

impl Command for NewSheet {
    fn id(&self) -> &'static str {
        "drw_new_sheet"
    }

    fn prompt(&self) -> &'static str {
        "prompt_drw_new_sheet"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: false,
            dialog: false,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        cx.doc.checkpoint();
        let id = cx.doc.drawing_mut().map(|d| d.add_sheet());
        cx.selection = id
            .map(|id| SelItem::Feature(drawing::item(id)))
            .into_iter()
            .collect();
        Ok(Flow::Finish)
    }
}

// ---- Rename, Delete, Activate Sheet ------------------------------------------------------

/// What a sheet command does with the sheet in its box.
#[derive(Clone, Copy, PartialEq, Eq)]
enum SheetAction {
    Rename,
    Delete,
    Activate,
}

/// `drw_rename_sheet`, `drw_delete_sheet`, `drw_activate_sheet`: a dialog
/// with the sheet's box (the active sheet to start with; a sheet clicked
/// in the tree takes it).
pub struct SheetCommand {
    action: SheetAction,
    sheet: Option<ItemId>,
    name: String,
}

impl SheetCommand {
    pub fn rename() -> Self {
        Self::with(SheetAction::Rename)
    }
    pub fn delete() -> Self {
        Self::with(SheetAction::Delete)
    }
    pub fn activate() -> Self {
        Self::with(SheetAction::Activate)
    }

    fn with(action: SheetAction) -> Self {
        SheetCommand {
            action,
            sheet: None,
            name: String::new(),
        }
    }

    fn take(&mut self, cx: &Cx, id: ItemId) {
        if let Some(s) = cx.doc.drawing().and_then(|d| d.sheet(id)) {
            self.sheet = Some(id);
            self.name = s.name.clone();
        }
    }
}

impl Command for SheetCommand {
    fn id(&self) -> &'static str {
        match self.action {
            SheetAction::Rename => "drw_rename_sheet",
            SheetAction::Delete => "drw_delete_sheet",
            SheetAction::Activate => "drw_activate_sheet",
        }
    }

    fn prompt(&self) -> &'static str {
        "prompt_drw_sheet"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::DrawingSheet),
            point: false,
            dialog: true,
        }
    }

    fn held(&self) -> Vec<SelItem> {
        self.sheet
            .map(|id| SelItem::Feature(drawing::item(id)))
            .into_iter()
            .collect()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let id = cx.doc.drawing().ok_or("err_drw_no_drawing")?.active_sheet;
        if self.action != SheetAction::Activate {
            self.take(cx, id);
        }
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = vec![slot("f_drw_sheet", self.sheet)];
        if self.action == SheetAction::Rename {
            out.push(Field {
                key: "f_drw_name",
                value: FieldValue::Edit,
            });
        }
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        if let ("f_drw_sheet", FieldValue::Slot { filled: None, .. }) = (key, value) {
            self.sheet = None;
            self.name.clear();
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let Some(id) = picked_id(item) {
            self.take(cx, id);
        }
        // Activate takes the sheet clicked at once.
        if self.action == SheetAction::Activate && self.sheet.is_some() {
            return match self.ok(cx) {
                Ok(flow) => flow,
                Err(_) => Flow::Continue,
            };
        }
        Flow::Continue
    }

    fn text(&self, key: &str, _lang: crate::i18n::Lang) -> String {
        match key {
            "f_drw_name" => self.name.clone(),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == "f_drw_name" {
            self.name = text.to_owned();
        }
        Ok(())
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let id = self.sheet.ok_or("err_drw_no_sheet")?;
        let d = cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        let sheet = d.sheet(id).ok_or("err_drw_no_sheet")?;
        match self.action {
            SheetAction::Rename => {
                let name = self.name.trim();
                if name.is_empty() {
                    return Err("err_drw_name_empty");
                }
                if name == sheet.name {
                    return Ok(Flow::Finish);
                }
                if d.sheets.iter().any(|s| s.id != id && s.name == name) {
                    return Err("err_drw_name_taken");
                }
                let name = name.to_owned();
                cx.doc.checkpoint();
                if let Some(s) = cx.doc.drawing_mut().and_then(|d| d.sheet_mut(id)) {
                    s.name = name;
                }
            }
            SheetAction::Delete => {
                if d.sheets.len() < 2 {
                    return Err("err_drw_last_sheet");
                }
                cx.doc.checkpoint();
                if let Some(d) = cx.doc.drawing_mut() {
                    d.remove_sheet(id);
                }
                cx.selection.clear();
            }
            SheetAction::Activate => {
                // Which sheet is shown is not an undo step.
                if d.active_sheet != id {
                    if let Some(d) = cx.doc.drawing_mut() {
                        d.active_sheet = id;
                    }
                }
            }
        }
        Ok(Flow::Finish)
    }
}

// ---- View properties ---------------------------------------------------------------------

/// `drw_view_properties`: a view's name, scale and hidden lines. A changed
/// scale or hidden-line setting projects the view again.
#[derive(Default)]
pub struct ViewProperties {
    view: Option<ItemId>,
    name: String,
    scale: String,
    /// Where it is cut, and its letter.
    cut: CutRows,
    /// What it shows.
    rows: ViewRows,
}

impl ViewProperties {
    pub fn new() -> Self {
        Self::default()
    }
}

impl Command for ViewProperties {
    fn id(&self) -> &'static str {
        "drw_view_properties"
    }

    fn prompt(&self) -> &'static str {
        "prompt_drw_pick_view"
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::DrawingView),
            point: false,
            dialog: true,
        }
    }

    fn held(&self) -> Vec<SelItem> {
        self.view
            .map(|id| SelItem::Feature(drawing::item(id)))
            .into_iter()
            .collect()
    }

    fn refined(&self) -> bool {
        self.view.is_some() && self.rows.refined()
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = vec![slot("f_drw_view", self.view)];
        if self.view.is_some() {
            out.push(Field {
                key: "f_drw_name",
                value: FieldValue::Edit,
            });
            out.push(Field {
                key: "f_drw_scale",
                value: FieldValue::Edit,
            });
            self.cut.fields(&mut out);
            self.rows.fields(&mut out);
        }
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_drw_view", FieldValue::Slot { filled: None, .. }) => self.view = None,
            (_, value) if self.cut.set(key, &value) => {}
            (_, value) => self.rows.set_field(key, value),
        }
    }

    fn rows(&self, key: &str) -> Vec<ListRow> {
        self.rows.rows(key)
    }

    fn select_row(&mut self, _cx: &mut Cx, key: &str, row: Option<usize>) {
        self.rows.select_row(key, row);
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let Some(id) = picked_id(item) else {
            return Flow::Continue;
        };
        if let Some((_, v)) = cx.doc.drawing().and_then(|d| d.view(id)) {
            self.view = Some(id);
            self.name = v.name.clone();
            self.scale = drawing::scale_text(v.scale);
            self.cut = CutRows::of(v);
            self.rows = ViewRows::of(cx, v);
        }
        Flow::Continue
    }

    fn text(&self, key: &str, _lang: crate::i18n::Lang) -> String {
        match key {
            "f_drw_name" => self.name.clone(),
            "f_drw_scale" => self.scale.clone(),
            _ => self.cut.text(key).unwrap_or_default(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        match key {
            "f_drw_name" => self.name = text.to_owned(),
            "f_drw_scale" => self.scale = text.to_owned(),
            key if cut_rows::TYPED.contains(&key) => return self.cut.set_text(key, text),
            _ => {}
        }
        Ok(())
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let id = self.view.ok_or("err_drw_no_view")?;
        let scale = drawing::parse_scale(&self.scale).ok_or("err_drw_scale")?;
        let name = self.name.trim().to_owned();
        if name.is_empty() {
            return Err("err_drw_name_empty");
        }
        let d = cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        let (sheet, v) = d.view(id).ok_or("err_drw_no_view")?;
        if sheet.views.iter().any(|o| o.id != id && o.name == name) {
            return Err("err_drw_name_taken");
        }
        let dress = &self.rows.dress;
        let old = ViewDress::of(v);
        if v.name == name && v.scale == scale && old == *dress && CutRows::of(v) == self.cut {
            return Ok(Flow::Finish);
        }
        // Marks run a paper length past the outline: a new scale moves
        // their ends.
        let marks =
            (v.axes || v.center_marks || dress.axes || dress.center_marks) && v.scale != scale;
        let again = !dress.projects_as(&old) || marks;
        // Tried on a copy: what cannot be cut changes nothing.
        let mut changed = d.clone();
        let mut moved = false;
        if let Some(v) = changed.view_mut(id) {
            v.name = name;
            v.scale = scale;
            dress.put_on(v);
            moved = self.cut.put_on(&mut changed, id)?;
        }
        if again || moved {
            if let Some(v) = changed.view_mut(id) {
                crate::drawing_session::try_reproject(&cx.drawing, v)
                    .map_err(|e| super::view_limit::cut_error(&e))?;
            }
            crate::hatch_looks::settle(&mut changed, id);
        }
        if moved {
            // What is made from it looks at its new lines.
            let below = made_from(&changed, id);
            crate::drawing_paper::renew(&cx.drawing, &mut changed, below);
        }
        cx.doc.checkpoint();
        if let Some(d) = cx.doc.drawing_mut() {
            *d = changed;
        }
        Ok(Flow::Finish)
    }
}

/// The views made from view `id`, and from those.
fn made_from(d: &drawing::Drawing, id: ItemId) -> Vec<ItemId> {
    let mut out = vec![id];
    let mut k = 0;
    while k < out.len() {
        let of = |v: &&drawing::View| v.kind.parent() == Some(out[k]) && !out.contains(&v.id);
        let more: Vec<ItemId> = d.views().filter(of).map(|v| v.id).collect();
        out.extend(more);
        k += 1;
    }
    out.remove(0);
    out
}

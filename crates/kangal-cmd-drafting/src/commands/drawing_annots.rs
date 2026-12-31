// SPDX-License-Identifier: AGPL-3.0-or-later
//! The annotation commands of Drafting (docs/design/drafting.md section 11):
//! Text (with a leader when an edge is clicked first), Balloon, Roughness
//! Symbol, Axis Line, Center Line, Area Fill, Line, Circle, Arc, Table, Bill
//! of Material and Generate Balloons.
//!
//! The tools take clicks on the sheet (`Session::drawing_point`). What is
//! made belongs to the view whose frame holds the first click (or whose
//! edge it picked), else to the sheet. One undo step each.

use super::balloon_rows::more_of;
use super::click_refusal::after_click;
use super::drawing_dims::{edge_at, edge_at_with};
use super::drawing_edit;
use super::kept_rows;
use super::line_rows;
use super::surface_rows;
use crate::command::{more_heading, Command, Cx, Field, FieldValue, Flow, Request, SelItem};
use crate::drawing::{self, CachedPrim, ItemId, View};
use crate::drawing_annot::{
    AnnotKind, Annotation, SheetTable, StoredProcess, TableContent, Target, TextFrame,
};
use crate::drawing_block::StoredPen;
use crate::drawing_dim::{self as dd, GeomRef};
use glam::DVec2;
use std::collections::BTreeMap;

/// What an annotation belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(super) enum Owner {
    View(ItemId),
    Sheet,
}

pub(super) fn view_of(cx: &Cx, id: ItemId) -> Option<&View> {
    cx.doc.drawing()?.view(id).map(|(_, v)| v)
}

/// The view of the active sheet whose frame holds `p` (the smallest),
/// else the sheet.
pub(super) fn owner_at(cx: &Cx, p: DVec2) -> Owner {
    let Some(d) = cx.doc.drawing() else {
        return Owner::Sheet;
    };
    d.active()
        .views
        .iter()
        .filter_map(|v| {
            let (lo, hi) = crate::drawing_display::view_rect(v, &cx.drawing);
            (p.cmpge(lo).all() && p.cmple(hi).all()).then_some((v.id, (hi - lo).x * (hi - lo).y))
        })
        .min_by(|a, b| a.1.total_cmp(&b.1))
        .map_or(Owner::Sheet, |(id, _)| Owner::View(id))
}

/// The scale and origin of `owner`'s plane on the sheet.
pub(super) fn frame_of(cx: &Cx, owner: Owner) -> (f64, DVec2) {
    match owner {
        Owner::View(id) => view_of(cx, id).map_or((1.0, DVec2::ZERO), |v| (v.scale, v.position())),
        Owner::Sheet => (1.0, DVec2::ZERO),
    }
}

/// Sheet point `p` in `owner`'s plane.
pub(super) fn to_owner(cx: &Cx, owner: Owner, p: DVec2) -> DVec2 {
    match owner {
        Owner::View(id) => view_of(cx, id).map_or(p, |v| v.from_sheet(p)),
        Owner::Sheet => p,
    }
}

/// `q` (in `owner`'s plane) moved onto the nearest end of a line or arc
/// or centre of a circle of the view within the pick tolerance.
pub(super) fn snap(cx: &Cx, owner: Owner, q: DVec2) -> DVec2 {
    let Owner::View(id) = owner else {
        return q;
    };
    let Some(v) = view_of(cx, id) else {
        return q;
    };
    let tol = dd::PICK_TOLERANCE / v.scale;
    let f = DVec2::from_array;
    v.cache
        .edges
        .iter()
        .flat_map(|e| match e.prim {
            CachedPrim::Line { a, b } => vec![f(a), f(b)],
            CachedPrim::Circle { center, .. } => vec![f(center)],
            CachedPrim::Arc {
                center,
                radius,
                start,
                end,
            } => vec![
                f(center),
                f(center) + DVec2::from_angle(start) * radius,
                f(center) + DVec2::from_angle(end) * radius,
            ],
            CachedPrim::Polyline { .. } => Vec::new(),
        })
        .filter(|p| p.distance(q) <= tol)
        .min_by(|a, b| a.distance(q).total_cmp(&b.distance(q)))
        .unwrap_or(q)
}

/// Adds annotation `kind` at `at` to `owner`, as one undo step, and
/// selects it.
pub(super) fn add(
    cx: &mut Cx,
    owner: Owner,
    kind: AnnotKind,
    at: DVec2,
) -> Result<Flow, &'static str> {
    cx.doc.checkpoint();
    let d = cx.doc.drawing_mut().ok_or("err_drw_no_drawing")?;
    let id = d.take_id();
    let a = Annotation {
        id,
        kind,
        at: at.to_array(),
        lost: false,
        pen: None,
    };
    match owner {
        Owner::View(v) => d.view_mut(v).ok_or("err_drw_no_view")?.annotations.push(a),
        Owner::Sheet => d.active_mut().annotations.push(a),
    }
    cx.selection = vec![SelItem::Feature(drawing::item(id))];
    Ok(Flow::Finish)
}

/// An edge under `p` as a target: its view and the target.
pub(super) fn target_at(cx: &Cx, p: DVec2) -> Option<(ItemId, Target)> {
    // Any edge with a model edge, a circle seen edge-on too.
    let (view, edge, q) = edge_at_with(cx, p, None, dd::pick_any_edge)?;
    let near = dd::nearest(&edge.last, q).1.to_array();
    Some((view, Target::Edge { edge, near }))
}

pub(super) fn edit(key: &'static str) -> Field {
    Field {
        key,
        value: FieldValue::Edit,
    }
}

pub(super) fn point_request() -> Request {
    Request {
        pick: None,
        point: true,
        dialog: true,
    }
}

pub(super) fn need_drawing(cx: &Cx) -> Result<Flow, &'static str> {
    cx.doc.drawing().ok_or("err_drw_no_drawing")?;
    Ok(Flow::Continue)
}

/// Where a text or symbol goes with OK: off its target by the default
/// offset, up and right.
pub(super) fn default_at(cx: &Cx, owner: Owner, target: DVec2) -> DVec2 {
    let (s, _) = frame_of(cx, owner);
    target + DVec2::new(1.0, 1.0) * (dd::DEFAULT_OFFSET / s)
}

// ---- Text and Balloon ---------------------------------------------------------------------

/// `drw_text` and `drw_balloon`: a click on an edge first gives the
/// leader; the next click puts the text or balloon there. A text clicked
/// on empty paper first has no leader.
pub struct NoteTool {
    balloon: bool,
    /// Text with Leader and Flag Note: the first click must be on an edge.
    leader_needed: bool,
    /// Flag Note.
    flag: bool,
    target: Option<(ItemId, Target)>,
    text: String,
    frame: TextFrame,
    /// The height of the letters, paper mm; 0: the drawing's.
    height: f64,
    /// How wide it may be, paper mm; 0: any width.
    width: f64,
    /// A balloon's further numbers, as typed.
    more: String,
    /// Why the last click could not make it (`Command::take_refusal`).
    refused: Option<&'static str>,
}

/// The rows a note takes from the last one of its command.
const NOTE_KEPT: &[&str] = &["f_drw_text_frame", "f_drw_text_height", "f_drw_text_width"];

/// The rows a roughness symbol takes from the last one.
const ROUGH_KEPT: &[&str] = &[
    "f_drw_rough_process",
    "f_drw_rough_a",
    "f_drw_rough_c",
    "f_drw_rough_all_around",
    "f_drw_rough_leader",
    "f_drw_rough_b",
    "f_drw_rough_d",
    "f_drw_rough_e",
];

/// The rows an area fill takes from the last one.
const FILL_KEPT: &[&str] = &["f_drw_fill", "f_drw_fill_angle", "f_drw_fill_spacing"];

impl NoteTool {
    pub fn text() -> Self {
        NoteTool {
            balloon: false,
            leader_needed: false,
            flag: false,
            target: None,
            text: "Text".into(),
            frame: TextFrame::None,
            height: 0.0,
            width: 0.0,
            more: String::new(),
            refused: None,
        }
    }

    /// Text with Leader: a click on an edge, then the place.
    pub fn text_with_leader() -> Self {
        NoteTool {
            leader_needed: true,
            ..NoteTool::text()
        }
    }

    /// Flag Note with Leader: a text in a flag, on a leader.
    pub fn flag_note() -> Self {
        NoteTool {
            leader_needed: true,
            flag: true,
            frame: TextFrame::Flag,
            text: "Note".into(),
            ..NoteTool::text()
        }
    }

    pub fn balloon() -> Self {
        NoteTool {
            balloon: true,
            text: "1".into(),
            ..NoteTool::text()
        }
    }

    /// The part whose number the balloon says, when it says that.
    fn part_of(&self, cx: &Cx, owner: Owner, text: &str) -> Option<String> {
        let (Owner::View(id), Some((_, Target::Edge { edge, .. }))) = (owner, &self.target) else {
            return None;
        };
        let (label, key) = bom_label(cx, view_of(cx, id)?, edge)?;
        (label == text.trim()).then_some(key)
    }

    fn kind(&self, cx: &Cx, owner: Owner) -> Result<AnnotKind, &'static str> {
        let text = self.text.trim_end().to_owned();
        if text.trim().is_empty() {
            return Err("err_drw_text_empty");
        }
        let target = self.target.as_ref().map(|(_, t)| t.clone());
        if self.leader_needed && target.is_none() {
            return Err("err_drw_note_target");
        }
        Ok(if self.balloon {
            AnnotKind::Balloon {
                part: self.part_of(cx, owner, &text),
                text,
                target: target.ok_or("err_drw_note_target")?,
                more: match owner {
                    Owner::View(view) => more_of(cx, Some(view), &self.more),
                    Owner::Sheet => more_of(cx, None, &self.more),
                },
            }
        } else {
            let links = linked_values(cx, owner, &text);
            AnnotKind::Text {
                text,
                leader: target,
                frame: self.frame,
                links,
                height: self.height,
                width: self.width,
            }
        })
    }
}

/// The model values the `<name>`s of `text` link to, from the 3D of the view
/// it is in.
pub(super) fn linked_values(cx: &Cx, owner: Owner, text: &str) -> BTreeMap<String, String> {
    let Owner::View(id) = owner else {
        return BTreeMap::new();
    };
    let source = view_of(cx, id).and_then(|v| cx.drawing.get(v.source.as_deref()?));
    let Some(values) = source.map(|r| &r.links) else {
        return BTreeMap::new();
    };
    let names = crate::drawing_annot::link_names(text).into_iter();
    names
        .filter_map(|name| values.get(&name).cloned().map(|value| (name, value)))
        .collect()
}

/// The next balloon number of the drawing: one more than the highest.
pub(super) fn next_balloon(cx: &Cx) -> usize {
    let Some(d) = cx.doc.drawing() else {
        return 1;
    };
    d.views()
        .flat_map(|v| v.annotations.iter())
        .chain(d.sheets.iter().flat_map(|s| s.annotations.iter()))
        .filter_map(|a| match &a.kind {
            AnnotKind::Balloon { text, .. } => text.trim().parse::<usize>().ok(),
            _ => None,
        })
        .max()
        .map_or(1, |n| n + 1)
}

/// What a balloon on edge `edge` of view `v` says of the component the edge
/// belongs to, and the key of its part, when `v` shows a product.
pub(super) fn bom_label(cx: &Cx, v: &View, edge: &GeomRef) -> Option<(String, String)> {
    let src = cx.drawing.get(v.source.as_deref()?)?;
    src.balloon(edge.edge[0])
}

impl Command for NoteTool {
    fn id(&self) -> &'static str {
        match (self.balloon, self.flag, self.leader_needed) {
            (true, _, _) => "drw_balloon",
            (_, true, _) => "drw_flag_note",
            (_, _, true) => "drw_text_leader",
            _ => "drw_text",
        }
    }

    fn prompt(&self) -> &'static str {
        match (self.balloon || self.leader_needed, self.target.is_some()) {
            (true, false) if self.balloon => "prompt_drw_balloon_pick",
            (true, false) => "prompt_drw_leader_pick",
            (false, false) => "prompt_drw_text_pick",
            _ => "prompt_drw_note_place",
        }
    }

    fn request(&self) -> Request {
        point_request()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.balloon {
            self.text = next_balloon(cx).to_string();
        }
        kept_rows::recall(cx, self, NOTE_KEPT);
        need_drawing(cx)
    }

    fn fields(&self) -> Vec<Field> {
        if self.balloon {
            return vec![edit("f_drw_balloon_text"), edit("f_drw_balloon_more")];
        }
        vec![
            edit("f_drw_text"),
            Field {
                key: "f_drw_text_frame",
                value: FieldValue::Choice {
                    options: TextFrame::KEYS,
                    selected: self.frame.index(),
                },
            },
            Field {
                key: "f_drw_text_height",
                value: FieldValue::Length(self.height),
            },
            Field {
                key: "f_drw_text_width",
                value: FieldValue::Length(self.width),
            },
        ]
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_drw_text_frame", FieldValue::Choice { selected, .. }) => {
                self.frame = TextFrame::ALL[selected.min(TextFrame::ALL.len() - 1)]
            }
            ("f_drw_text_height", FieldValue::Length(h)) => self.height = h.max(0.0),
            ("f_drw_text_width", FieldValue::Length(w)) => self.width = w.max(0.0),
            _ => {}
        }
    }

    fn multiline(&self, key: &str) -> bool {
        key == "f_drw_text"
    }

    fn text(&self, key: &str, _lang: crate::i18n::Lang) -> String {
        match key {
            "f_drw_text" | "f_drw_balloon_text" => self.text.clone(),
            "f_drw_balloon_more" => self.more.clone(),
            _ => String::new(),
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        match key {
            "f_drw_text" | "f_drw_balloon_text" => self.text = text.to_owned(),
            "f_drw_balloon_more" => self.more = text.to_owned(),
            _ => {}
        }
        Ok(())
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        if self.target.is_none() {
            if let Some((view, t)) = target_at(cx, p) {
                if self.balloon {
                    // A balloon on a component carries its BOM row.
                    let label = match (&t, view_of(cx, view)) {
                        (Target::Edge { edge, .. }, Some(v)) => bom_label(cx, v, edge),
                        _ => None,
                    };
                    if let Some((label, _)) = label {
                        self.text = label;
                    }
                }
                self.target = Some((view, t));
                return Flow::Continue;
            }
            if self.balloon || self.leader_needed {
                return Flow::Continue;
            }
        }
        let owner = match &self.target {
            Some((view, _)) => Owner::View(*view),
            None => owner_at(cx, p),
        };
        let at = to_owner(cx, owner, p);
        let made = self.kind(cx, owner).and_then(|kind| {
            kept_rows::remember(cx, self, NOTE_KEPT);
            add(cx, owner, kind, at)
        });
        after_click(&mut self.refused, made)
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let (view, t) = self.target.clone().ok_or("err_drw_note_target")?;
        let kind = self.kind(cx, Owner::View(view))?;
        kept_rows::remember(cx, self, NOTE_KEPT);
        let at = default_at(cx, Owner::View(view), t.point());
        add(cx, Owner::View(view), kind, at)
    }
}

// ---- Roughness ------------------------------------------------------------------------

/// `drw_roughness`: a click on the surface's edge, then one on the side
/// the symbol stands on.
pub struct RoughnessTool {
    target: Option<(ItemId, Target)>,
    process: usize,
    a: String,
    c: String,
    all_around: bool,
    /// The symbol stands upright where clicked, on a leader.
    leader: bool,
    /// Second requirement, lay and allowance ([`surface_rows::MORE`]).
    more: [String; 3],
}

impl RoughnessTool {
    pub fn new() -> Self {
        RoughnessTool {
            target: None,
            process: 1,
            a: "Ra 3.2".into(),
            c: String::new(),
            all_around: false,
            leader: false,
            more: Default::default(),
        }
    }

    fn place(&mut self, cx: &mut Cx, at: Option<DVec2>) -> Result<Flow, &'static str> {
        let (view, target) = self.target.clone().ok_or("err_drw_note_target")?;
        let owner = Owner::View(view);
        let at = at.unwrap_or_else(|| default_at(cx, owner, target.point()));
        let [b, d, e] = self.more.each_ref().map(|t| t.trim().to_owned());
        let kind = AnnotKind::Roughness {
            process: StoredProcess::ALL[self.process.min(2)],
            a: self.a.trim().to_owned(),
            c: self.c.trim().to_owned(),
            all_around: self.all_around,
            target,
            leader: self.leader,
            b,
            d,
            e,
        };
        kept_rows::remember(cx, self, ROUGH_KEPT);
        add(cx, owner, kind, at)
    }
}

impl Command for RoughnessTool {
    fn id(&self) -> &'static str {
        "drw_roughness"
    }

    fn prompt(&self) -> &'static str {
        if self.target.is_some() {
            "prompt_drw_rough_side"
        } else {
            "prompt_drw_rough_pick"
        }
    }

    fn request(&self) -> Request {
        point_request()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        kept_rows::recall(cx, self, ROUGH_KEPT);
        need_drawing(cx)
    }

    fn fields(&self) -> Vec<Field> {
        vec![
            Field {
                key: "f_drw_rough_process",
                value: FieldValue::Choice {
                    options: StoredProcess::KEYS,
                    selected: self.process,
                },
            },
            edit("f_drw_rough_a"),
            edit("f_drw_rough_c"),
            Field {
                key: "f_drw_rough_all_around",
                value: FieldValue::Bool(self.all_around),
            },
            Field {
                key: "f_drw_rough_leader",
                value: FieldValue::Bool(self.leader),
            },
            more_heading(),
            edit(surface_rows::MORE[0]),
            edit(surface_rows::MORE[1]),
            edit(surface_rows::MORE[2]),
        ]
    }

    fn refined(&self) -> bool {
        self.more.iter().any(|t| !t.is_empty())
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_drw_rough_process", FieldValue::Choice { selected, .. }) => {
                self.process = selected.min(2)
            }
            ("f_drw_rough_all_around", FieldValue::Bool(b)) => self.all_around = b,
            ("f_drw_rough_leader", FieldValue::Bool(b)) => self.leader = b,
            _ => {}
        }
    }

    fn text(&self, key: &str, _lang: crate::i18n::Lang) -> String {
        match key {
            "f_drw_rough_a" => self.a.clone(),
            "f_drw_rough_c" => self.c.clone(),
            _ => {
                let row = surface_rows::MORE.iter().position(|k| *k == key);
                row.map(|i| self.more[i].clone()).unwrap_or_default()
            }
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        match key {
            "f_drw_rough_a" => self.a = text.to_owned(),
            "f_drw_rough_c" => self.c = text.to_owned(),
            _ => {
                if let Some(i) = surface_rows::MORE.iter().position(|k| *k == key) {
                    self.more[i] = text.to_owned();
                }
            }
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

// ---- Axis Line and Center Line ------------------------------------------------------------

/// `drw_axis_line` (two lines of a view: the axis halfway between them)
/// and `drw_center_line` (a circle or arc: its centre lines).
pub struct AxisTool {
    center: bool,
    view: Option<ItemId>,
    refs: Vec<GeomRef>,
}

impl AxisTool {
    pub fn axis() -> Self {
        AxisTool {
            center: false,
            view: None,
            refs: Vec::new(),
        }
    }

    pub fn center() -> Self {
        AxisTool {
            center: true,
            ..AxisTool::axis()
        }
    }

    fn needed(&self) -> usize {
        if self.center {
            1
        } else {
            2
        }
    }
}

impl Command for AxisTool {
    fn id(&self) -> &'static str {
        if self.center {
            "drw_center_line"
        } else {
            "drw_axis_line"
        }
    }

    fn prompt(&self) -> &'static str {
        if self.center {
            "prompt_drw_center_pick"
        } else {
            "prompt_drw_axis_pick"
        }
    }

    fn request(&self) -> Request {
        point_request()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        need_drawing(cx)
    }

    fn fields(&self) -> Vec<Field> {
        vec![Field {
            key: "f_drw_dim_refs",
            value: FieldValue::Count(self.refs.len()),
        }]
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        let Some((view, r, _)) = edge_at(cx, p, self.view) else {
            return Flow::Continue;
        };
        let fits = match r.last {
            CachedPrim::Line { .. } => !self.center,
            CachedPrim::Circle { .. } | CachedPrim::Arc { .. } => self.center,
            CachedPrim::Polyline { .. } => false,
        };
        if !fits {
            return Flow::Continue;
        }
        self.view = Some(view);
        self.refs.push(r);
        if self.refs.len() < self.needed() {
            return Flow::Continue;
        }
        let kind = if self.center {
            AnnotKind::CenterLine {
                circle: self.refs.remove(0),
            }
        } else {
            let b = self.refs.remove(1);
            AnnotKind::AxisLine {
                a: self.refs.remove(0),
                b,
            }
        };
        add(cx, Owner::View(view), kind, DVec2::ZERO).unwrap_or(Flow::Continue)
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Err(if self.center {
            "prompt_drw_center_pick"
        } else {
            "prompt_drw_axis_pick"
        })
    }
}

// ---- 2D geometry and Area Fill ---------------------------------------------------------------

/// What a geometry tool draws.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Shape {
    Line,
    Circle,
    Arc,
    AreaFill,
}

/// `drw_line` (two points), `drw_circle` (centre, a point of it),
/// `drw_arc` (centre, start, end, counter-clockwise) and `drw_area_fill`
/// (a click inside a closed area of the view or sheet fills it
/// ; with Corners, the corners: a click on the first corner or OK
/// closes it). A click near the end of a line or a centre of the view
/// lands on it.
pub struct GeometryTool {
    shape: Shape,
    owner: Option<Owner>,
    points: Vec<DVec2>,
    solid: bool,
    angle: f64,
    spacing: f64,
    /// Area Fill takes its corners instead of a click inside the area.
    corners: bool,
    /// What a line, a circle or an arc is drawn with.
    pen: StoredPen,
    /// Why the last click could not make it (`Command::take_refusal`).
    refused: Option<&'static str>,
}

/// What closes areas in `owner`'s plane: a view's visible edges and its
/// 2D lines, circles and arcs; the sheet's 2D geometry.
fn area_edges(cx: &Cx, owner: Owner) -> Vec<CachedPrim> {
    let Some(d) = cx.doc.drawing() else {
        return Vec::new();
    };
    let (edges, annotations): (Vec<CachedPrim>, &[crate::drawing_annot::Annotation]) = match owner {
        Owner::View(id) => match view_of(cx, id) {
            Some(v) => (
                v.cache
                    .edges
                    .iter()
                    .filter(|e| e.visible)
                    .map(|e| e.prim.clone())
                    .collect(),
                &v.annotations,
            ),
            None => return Vec::new(),
        },
        Owner::Sheet => (Vec::new(), &d.active().annotations),
    };
    let geometry = annotations.iter().filter_map(|a| match a.kind {
        AnnotKind::Line { a, b } => Some(CachedPrim::Line { a, b }),
        AnnotKind::Circle { center, radius } => Some(CachedPrim::Circle { center, radius }),
        AnnotKind::Arc {
            center,
            radius,
            start,
            end,
        } => Some(CachedPrim::Arc {
            center,
            radius,
            start,
            end,
        }),
        _ => None,
    });
    edges.into_iter().chain(geometry).collect()
}

/// Does `q` lie in the box around `edges`: is it meant for them, not for the
/// empty paper beside them?
fn among(edges: &[CachedPrim], q: DVec2) -> bool {
    let points: Vec<DVec2> = edges.iter().flat_map(ends).collect();
    let least = points.iter().copied().reduce(DVec2::min);
    let most = points.iter().copied().reduce(DVec2::max);
    (least.zip(most)).is_some_and(|(lo, hi)| q.cmpge(lo).all() && q.cmple(hi).all())
}

/// The weld tolerance of areas in a plane at `scale`: a hundredth of a
/// paper millimetre.
const AREA_TOLERANCE: f64 = 0.01;

impl GeometryTool {
    pub fn new(shape: Shape) -> Self {
        GeometryTool {
            shape,
            owner: None,
            points: Vec::new(),
            solid: false,
            angle: std::f64::consts::FRAC_PI_4,
            spacing: 2.5,
            corners: false,
            pen: StoredPen::of(&crate::drawing_pens::visible_pen()),
            refused: None,
        }
    }

    /// The rows it starts with as the last one of its kind had them.
    fn kept(&self) -> &'static [&'static str] {
        match self.shape {
            Shape::AreaFill => FILL_KEPT,
            _ => line_rows::ROWS,
        }
    }

    fn pattern(&self) -> Option<[f64; 2]> {
        (!self.solid).then_some([self.angle.to_degrees(), self.spacing.max(0.2)])
    }

    /// Fills the closed area around sheet point `p`; on empty paper it waits
    /// for another click.
    fn fill_region(&mut self, cx: &mut Cx, p: DVec2) -> Result<Flow, &'static str> {
        let owner = owner_at(cx, p);
        let (s, _) = frame_of(cx, owner);
        let q = to_owner(cx, owner, p);
        let edges = area_edges(cx, owner);
        let Some(area) = crate::drawing_region::region_at(&edges, q, AREA_TOLERANCE / s) else {
            return match among(&edges, q) {
                true => Err("err_drw_no_region"),
                false => Ok(Flow::Continue),
            };
        };
        let a = |l: &[DVec2]| l.iter().map(|p| p.to_array()).collect::<Vec<_>>();
        let at = area.outer[0];
        let kind = AnnotKind::AreaFill {
            points: a(&area.outer),
            pattern: self.pattern(),
            holes: area.holes.iter().map(|h| a(h)).collect(),
        };
        kept_rows::remember(cx, self, FILL_KEPT);
        add(cx, owner, kind, at)
    }

    fn make(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let owner = self.owner.ok_or("err_drw_points")?;
        let p = &self.points;
        let a = |i: usize| p[i].to_array();
        let kind = match self.shape {
            Shape::Line => AnnotKind::Line { a: a(0), b: a(1) },
            Shape::Circle => AnnotKind::Circle {
                center: a(0),
                radius: p[0].distance(p[1]),
            },
            Shape::Arc => {
                let ang = |q: DVec2| (q - p[0]).y.atan2((q - p[0]).x);
                AnnotKind::Arc {
                    center: a(0),
                    radius: p[0].distance(p[1]),
                    start: ang(p[1]),
                    end: ang(p[2]),
                }
            }
            Shape::AreaFill => {
                if p.len() < 3 {
                    return Err("err_drw_points");
                }
                AnnotKind::AreaFill {
                    points: p.iter().map(|q| q.to_array()).collect(),
                    pattern: self.pattern(),
                    holes: Vec::new(),
                }
            }
        };
        if matches!(self.shape, Shape::Circle | Shape::Arc) && p[0].distance(p[1]) < 1e-9 {
            return Err("err_drw_points");
        }
        let at = p[0];
        kept_rows::remember(cx, self, self.kept());
        let made = add(cx, owner, kind, at)?;
        let usual = StoredPen::of(&crate::drawing_pens::visible_pen());
        if let Some(SelItem::Feature(f)) = cx.selection.first().cloned() {
            if self.shape != Shape::AreaFill && self.pen != usual {
                drawing_edit::set_pen(cx, f.0, self.pen);
            }
        }
        Ok(made)
    }
}

impl Command for GeometryTool {
    fn id(&self) -> &'static str {
        match self.shape {
            Shape::Line => "drw_line",
            Shape::Circle => "drw_circle",
            Shape::Arc => "drw_arc",
            Shape::AreaFill => "drw_area_fill",
        }
    }

    fn prompt(&self) -> &'static str {
        match (self.shape, self.points.len()) {
            (Shape::Circle | Shape::Arc, 0) => "prompt_drw_center",
            (Shape::Circle, _) => "prompt_drw_radius_point",
            (Shape::Arc, 1) => "prompt_drw_arc_start",
            (Shape::Arc, _) => "prompt_drw_arc_end",
            (Shape::AreaFill, _) if self.corners => "prompt_drw_fill_corner",
            (Shape::AreaFill, _) => "prompt_drw_fill_inside",
            _ => "prompt_drw_line_point",
        }
    }

    fn request(&self) -> Request {
        point_request()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let keys = self.kept();
        kept_rows::recall(cx, self, keys);
        need_drawing(cx)
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = vec![Field {
            key: "f_drw_points",
            value: FieldValue::Count(self.points.len()),
        }];
        if self.shape != Shape::AreaFill {
            out.extend(line_rows::fields(&self.pen));
        } else {
            out.clear();
            out.push(Field {
                key: "f_drw_fill_by",
                value: FieldValue::Choice {
                    options: &["drw_fill_by_area", "drw_fill_by_corners"],
                    selected: usize::from(self.corners),
                },
            });
            if self.corners {
                out.push(Field {
                    key: "f_drw_points",
                    value: FieldValue::Count(self.points.len()),
                });
            }
            out.push(Field {
                key: "f_drw_fill",
                value: FieldValue::Choice {
                    options: &["drw_fill_hatch", "drw_fill_solid"],
                    selected: usize::from(self.solid),
                },
            });
            if !self.solid {
                out.push(Field {
                    key: "f_drw_fill_angle",
                    value: FieldValue::Angle(self.angle),
                });
                out.push(Field {
                    key: "f_drw_fill_spacing",
                    value: FieldValue::Length(self.spacing),
                });
            }
        }
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_drw_fill", FieldValue::Choice { selected, .. }) => self.solid = selected == 1,
            ("f_drw_fill_by", FieldValue::Choice { selected, .. }) => {
                self.corners = selected == 1;
                self.points.clear();
                self.owner = None;
            }
            ("f_drw_fill_angle", FieldValue::Angle(a)) => self.angle = a,
            ("f_drw_fill_spacing", FieldValue::Length(s)) if s > 0.0 => self.spacing = s,
            (key, value) => line_rows::set(&mut self.pen, key, &value),
        }
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        if self.shape == Shape::AreaFill && !self.corners {
            let made = self.fill_region(cx, p);
            return after_click(&mut self.refused, made);
        }
        let owner = *self.owner.get_or_insert_with(|| owner_at(cx, p));
        let q = snap(cx, owner, to_owner(cx, owner, p));
        if self.shape == Shape::AreaFill && self.points.len() >= 3 {
            let (s, _) = frame_of(cx, owner);
            if q.distance(self.points[0]) <= dd::PICK_TOLERANCE / s {
                return self.make(cx).unwrap_or(Flow::Continue);
            }
        }
        self.points.push(q);
        let needed = match self.shape {
            Shape::Line | Shape::Circle => 2,
            Shape::Arc => 3,
            Shape::AreaFill => usize::MAX,
        };
        if self.points.len() < needed {
            return Flow::Continue;
        }
        match self.make(cx) {
            Ok(flow) => flow,
            Err(_) => {
                self.points.pop();
                Flow::Continue
            }
        }
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if self.shape != Shape::AreaFill || !self.corners {
            return Err("err_drw_points");
        }
        self.make(cx)
    }
}

// ---- Tables and the bill of material ----------------------------------------------------------

/// `drw_table`: a table of typed texts, its upper left corner where the
/// sheet is clicked.
pub struct TableTool {
    rows: i64,
    cols: i64,
    cells: String,
    header: bool,
}

/// Can the formulas of the table `content` be worked out?
pub(super) fn check_cells(content: &TableContent) -> Result<(), &'static str> {
    let TableContent::Cells { rows, look, .. } = content else {
        return Ok(());
    };
    if !look.formulas {
        return Ok(());
    }
    let (_, faults) = crate::cell_formulas::worked_out(rows);
    faults.first().map_or(Ok(()), |f| Err(f.key()))
}

impl TableTool {
    pub fn new() -> Self {
        TableTool {
            rows: 3,
            cols: 3,
            cells: String::new(),
            header: false,
        }
    }

    fn place(&mut self, cx: &mut Cx, at: DVec2) -> Result<Flow, &'static str> {
        let rows =
            crate::drawing_annot::parse_cells(&self.cells, self.rows as usize, self.cols as usize);
        let content = TableContent::plain(rows, self.header);
        check_cells(&content)?;
        cx.doc.checkpoint();
        let d = cx.doc.drawing_mut().ok_or("err_drw_no_drawing")?;
        let id = d.take_id();
        d.active_mut().tables.push(SheetTable {
            id,
            content,
            at: at.to_array(),
        });
        cx.selection = vec![SelItem::Feature(drawing::item(id))];
        Ok(Flow::Finish)
    }
}

impl Command for TableTool {
    fn id(&self) -> &'static str {
        "drw_table"
    }

    fn prompt(&self) -> &'static str {
        "prompt_drw_table_place"
    }

    fn request(&self) -> Request {
        point_request()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        need_drawing(cx)
    }

    fn fields(&self) -> Vec<Field> {
        vec![
            Field {
                key: "f_drw_table_rows",
                value: FieldValue::Integer {
                    value: self.rows,
                    min: 1,
                    max: 100,
                },
            },
            Field {
                key: "f_drw_table_cols",
                value: FieldValue::Integer {
                    value: self.cols,
                    min: 1,
                    max: 20,
                },
            },
            edit("f_drw_table_cells"),
            Field {
                key: "f_drw_table_header",
                value: FieldValue::Bool(self.header),
            },
        ]
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_drw_table_rows", FieldValue::Integer { value, .. }) => {
                self.rows = value.clamp(1, 100)
            }
            ("f_drw_table_cols", FieldValue::Integer { value, .. }) => {
                self.cols = value.clamp(1, 20)
            }
            ("f_drw_table_header", FieldValue::Bool(b)) => self.header = b,
            _ => {}
        }
    }

    fn text(&self, key: &str, _lang: crate::i18n::Lang) -> String {
        if key == "f_drw_table_cells" {
            self.cells.clone()
        } else {
            String::new()
        }
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        if key == "f_drw_table_cells" {
            self.cells = text.to_owned();
        }
        Ok(())
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        self.place(cx, p).unwrap_or(Flow::Continue)
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let d = cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        let size = d.active().size();
        let at = DVec2::new(
            crate::drawing_display::MARGIN_LEFT + 5.0,
            size.y - crate::drawing_display::MARGIN - 5.0,
        );
        self.place(cx, at)
    }
}

pub(super) fn length(p: &CachedPrim) -> f64 {
    match p {
        CachedPrim::Line { a, b } => DVec2::from_array(*a).distance(DVec2::from_array(*b)),
        CachedPrim::Circle { radius, .. } => std::f64::consts::TAU * radius,
        CachedPrim::Arc {
            radius, start, end, ..
        } => radius * (end - start).rem_euclid(std::f64::consts::TAU),
        CachedPrim::Polyline { points, .. } => points
            .windows(2)
            .map(|w| DVec2::from_array(w[0]).distance(DVec2::from_array(w[1])))
            .sum(),
    }
}

/// The points that bound a stored piece.
pub(super) fn ends(p: &CachedPrim) -> Vec<DVec2> {
    let f = DVec2::from_array;
    match p {
        CachedPrim::Line { a, b } => vec![f(*a), f(*b)],
        CachedPrim::Circle { .. } | CachedPrim::Arc { .. } => {
            let own = crate::drawing_dim_box::stroke_box(&p.prim());
            own.map_or_else(Vec::new, |(lo, hi)| vec![lo, hi])
        }
        CachedPrim::Polyline { points, .. } => points.iter().map(|q| f(*q)).collect(),
    }
}

/// A point in the middle of a stored piece.
pub(super) fn middle(p: &CachedPrim) -> DVec2 {
    let f = DVec2::from_array;
    match p {
        CachedPrim::Line { a, b } => (f(*a) + f(*b)) / 2.0,
        CachedPrim::Circle { center, radius } => f(*center) + DVec2::new(0.0, *radius),
        CachedPrim::Arc {
            center,
            radius,
            start,
            end,
        } => {
            let t = start + (end - start).rem_euclid(std::f64::consts::TAU) / 2.0;
            f(*center) + DVec2::from_angle(t) * *radius
        }
        CachedPrim::Polyline { points, .. } => {
            points.get(points.len() / 2).map_or(DVec2::ZERO, |q| f(*q))
        }
    }
}

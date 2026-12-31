// SPDX-License-Identifier: AGPL-3.0-or-later
//! The dimension commands of Drafting (docs/design/drafting.md section 10):
//! Dimensions (the general tool: what is clicked decides the kind),
//! Chained, Cumulated, Stacked, Angle, Radius, Diameter and Chamfer
//! Dimensions, each with the rows of `dim_rows.rs`; Geometrical Tolerance and
//! Datum Feature.
//!
//! Each tool takes clicks on the sheet (`Session::drawing_point`). A click
//! near an edge of a view picks it; once enough is picked, a click on
//! empty paper puts the dimension there, and OK puts it at a default
//! place. One undo step each.

use super::click_refusal::after_click;
use super::dim_rows::{self, choice, DimRows, DimShape};
use super::{frame_rows, kept_rows};
use crate::command::{Command, Cx, Field, FieldValue, Flow, Request, SelItem};
use crate::drawing::{self, CachedPrim, ItemId, View};
use crate::drawing_corner as corner;
use crate::drawing_dim::{
    self as dd, Attach, DimKind, DimOrientation, Dimension, GdtNote, GeomRef, NoteKind, RefPoint,
};
use crate::drawing_dim_arrange as arrange;
use crate::drawing_true::{self, outline_of, outlines_of_one_face};
use crate::sheet_pick;
use glam::DVec2;

/// Which dimension tool.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum DimMode {
    /// What is picked decides: a line its length, a circle its diameter,
    /// an arc its radius, two lines their distance or angle, two other
    /// things the distance between them.
    Auto,
    Chained,
    Cumulated,
    Stacked,
    Angle,
    Radius,
    Diameter,
    Chamfer,
    /// The slope of a line, against another or the view's x.
    Slope,
    /// The taper between the two outlines of a cone.
    Taper,
    /// The length of an arc or a curve.
    Curve,
}

impl DimMode {
    fn id(self) -> &'static str {
        match self {
            DimMode::Auto => "drw_dimension",
            DimMode::Chained => "drw_dim_chained",
            DimMode::Cumulated => "drw_dim_cumulated",
            DimMode::Stacked => "drw_dim_stacked",
            DimMode::Angle => "drw_dim_angle",
            DimMode::Radius => "drw_dim_radius",
            DimMode::Diameter => "drw_dim_diameter",
            DimMode::Chamfer => "drw_dim_chamfer",
            DimMode::Slope => "drw_dim_slope",
            DimMode::Taper => "drw_dim_taper",
            DimMode::Curve => "drw_dim_curve",
        }
    }

    fn chain(self) -> bool {
        matches!(
            self,
            DimMode::Chained | DimMode::Cumulated | DimMode::Stacked
        )
    }

    /// The most references it takes (`usize::MAX`: any number).
    fn most(self) -> usize {
        match self {
            DimMode::Radius | DimMode::Diameter | DimMode::Curve => 1,
            DimMode::Auto | DimMode::Angle | DimMode::Chamfer | DimMode::Slope | DimMode::Taper => {
                2
            }
            _ => usize::MAX,
        }
    }

    /// Does it take `prim`?
    fn takes(self, prim: &CachedPrim) -> bool {
        let round = matches!(prim, CachedPrim::Circle { .. } | CachedPrim::Arc { .. });
        let line = matches!(prim, CachedPrim::Line { .. });
        match self {
            DimMode::Radius | DimMode::Diameter => round,
            DimMode::Angle | DimMode::Chamfer | DimMode::Slope | DimMode::Taper => line,
            DimMode::Curve => !line,
            _ => round || line,
        }
    }
}

/// The other outlines of the curved face whose outline `r` is, in view `v`:
/// the other side of a cylinder or a cone seen side-on.
fn other_sides<'a>(v: &'a View, r: &GeomRef) -> impl Iterator<Item = GeomRef> + 'a {
    let of = outline_of(r);
    let on = move |e: &&drawing::CachedEdge| {
        let (Some([s, n]), Some((solid, face, k))) = (e.source, of) else {
            return false;
        };
        s == solid && kangal_kernel::hlr::silhouette_of(n).is_some_and(|(f, j)| f == face && j != k)
    };
    let sides = v.cache.edges.iter().filter(on);
    sides.filter_map(|e| dd::reference_to(v, e))
}

/// The other outline of the cylinder whose outline `r` is, in view `v`.
fn other_outline(v: &View, r: &GeomRef) -> Option<GeomRef> {
    other_sides(v, r).find(|o| outlines_of_one_face(r, o))
}

/// The view of the active sheet nearest to `p` (sheet mm) with an edge
/// within the pick tolerance, limited to view `only` when set; with the
/// reference to it and `p` in that view's plane.
pub(crate) fn edge_at(cx: &Cx, p: DVec2, only: Option<ItemId>) -> Option<(ItemId, GeomRef, DVec2)> {
    edge_at_with(cx, p, only, dd::pick_edge)
}

/// As [`edge_at`], with `pick` finding the edge in a view.
pub(crate) fn edge_at_with(
    cx: &Cx,
    p: DVec2,
    only: Option<ItemId>,
    pick: sheet_pick::Picker,
) -> Option<(ItemId, GeomRef, DVec2)> {
    sheet_pick::edge_at(cx.doc.drawing()?.active(), p, only, pick)
}

/// The vertex of a view of the active sheet nearest `p` (sheet mm) within
/// the vertex tolerance, limited to view `only` when set; with the
/// reference to it and `p` in that view's plane.
pub(crate) fn vertex_at(
    cx: &Cx,
    p: DVec2,
    only: Option<ItemId>,
) -> Option<(ItemId, GeomRef, DVec2)> {
    edge_at_with(cx, p, only, sheet_pick::vertex)
}

/// The dimension of the active sheet whose box holds `p` (sheet mm).
pub(super) fn dimension_at(cx: &Cx, p: DVec2) -> Option<(ItemId, ItemId)> {
    let d = cx.doc.drawing()?;
    let m = DVec2::splat(dd::PICK_TOLERANCE);
    d.active().views.iter().find_map(|v| {
        v.dimensions.iter().find_map(|x| {
            let (lo, hi) = dd::bounds(&dd::dimension_strokes(v, x))?;
            (p.cmpge(lo - m).all() && p.cmple(hi + m).all()).then_some((v.id, x.id))
        })
    })
}

fn view_of(cx: &Cx, id: ItemId) -> Option<&View> {
    cx.doc.drawing()?.view(id).map(|(_, v)| v)
}

/// Does the view look at its part aslant, so that a length in it is not the
/// true one?
pub(super) fn slanted(cx: &Cx, view: ItemId) -> bool {
    let d = cx.doc.drawing();
    let v = d.and_then(|d| Some((d, d.view(view)?.1)));
    v.is_some_and(|(d, v)| drawing_true::slanted(d, v, &cx.drawing))
}

/// What a click on a round means to a length: the round, its side clicked,
/// or the corner it rounds off.
const ROUND_AT: &[&str] = &["drw_round_itself", "drw_round_side", "drw_round_corner"];

/// The point of round `r` of `v` that `q` clicked, as `round_at` says; `None`:
/// the round itself.
fn point_of_round(
    round_at: usize,
    v: &View,
    r: &GeomRef,
    q: DVec2,
) -> Result<Option<GeomRef>, &'static str> {
    if !matches!(r.last, CachedPrim::Circle { .. } | CachedPrim::Arc { .. }) {
        return Ok(None);
    }
    match round_at {
        1 => Ok(corner::at_side(r, q)),
        2 => corner::rounded_away(v, r)
            .map(Some)
            .ok_or("err_drw_dim_corner"),
        _ => Ok(None),
    }
}

fn orientation_field(selected: usize) -> Field {
    Field {
        key: "f_drw_dim_orientation",
        value: FieldValue::Choice {
            options: DimOrientation::KEYS,
            selected,
        },
    }
}

// ---- The dimension tools ---------------------------------------------------------------

pub struct DimensionTool {
    mode: DimMode,
    /// The view the picks are in: the first pick decides.
    view: Option<ItemId>,
    /// It picks in that view only.
    fixed: bool,
    refs: Vec<GeomRef>,
    orientation: usize,
    /// What a click on a round means (`ROUND_AT`).
    round_at: usize,
    /// Where the cursor is on the sheet (sheet mm): the dimension follows
    /// it once the picks are enough.
    hover: Option<DVec2>,
    /// How it is written.
    rows: DimRows,
    /// Why the last click could not make it (`Command::take_refusal`).
    refused: Option<&'static str>,
}

/// The colour of what a command shows before it is placed (the
/// pre-highlight orange).
pub const PREVIEW_COLOR: [u8; 3] = [255, 128, 0];

/// `strokes` in the preview colour.
pub(crate) fn previewed(
    strokes: Vec<kangal_kernel::draw2d::Stroke>,
) -> Vec<kangal_kernel::draw2d::Stroke> {
    strokes
        .into_iter()
        .map(|mut s| {
            s.pen.color = PREVIEW_COLOR;
            s
        })
        .collect()
}

impl DimensionTool {
    pub fn new(mode: DimMode) -> Self {
        DimensionTool {
            mode,
            view: None,
            fixed: false,
            refs: Vec::new(),
            orientation: 0,
            round_at: 0,
            hover: None,
            rows: DimRows::default(),
            refused: None,
        }
    }

    /// The tool as Re-route uses it: it picks in view `view` only.
    pub(super) fn in_view(mode: DimMode, view: ItemId) -> Self {
        DimensionTool {
            view: Some(view),
            fixed: true,
            ..DimensionTool::new(mode)
        }
    }

    /// Lets go of what was picked in a slanted view when it can only be
    /// measured wrong there, and says why; a view the tool found itself is
    /// free again. `value`: a text of its own stands in place of the measure.
    pub(super) fn refuse_false(&mut self, cx: &Cx, value: bool) -> Option<&'static str> {
        let view = self.view.filter(|_| !value && !self.refs.is_empty())?;
        let is_false = match (self.kind(), self.refs.as_slice()) {
            // One side of a cylinder: the other may follow.
            (Some(_), [one]) if outline_of(one).is_some() && self.mode == DimMode::Auto => false,
            (Some(kind), refs) => {
                drawing_true::is_false(&made(0, kind, refs.to_vec(), DVec2::ZERO))
            }
            // What asks for two picks or more is a length or an angle.
            (None, _) => true,
        };
        if !is_false || !slanted(cx, view) {
            return None;
        }
        self.refs.clear();
        if !self.fixed {
            self.view = None;
        }
        Some(drawing_true::REFUSED)
    }

    pub(super) fn refs(&self) -> &[GeomRef] {
        &self.refs
    }

    pub(super) fn is_full(&self) -> bool {
        self.refs.len() >= self.mode.most()
    }

    pub(super) fn clear(&mut self) {
        self.refs.clear();
    }

    fn orientation(&self) -> DimOrientation {
        DimOrientation::ALL[self.orientation.min(3)]
    }

    /// What the picks make; `None` while they are not enough.
    pub(super) fn kind(&self) -> Option<DimKind> {
        let orientation = self.orientation();
        let line = |r: &GeomRef| {
            let whole = r.point.is_none() && r.crossing.is_none();
            whole && matches!(r.last, CachedPrim::Line { .. })
        };
        let n = self.refs.len();
        Some(match self.mode {
            DimMode::Auto => match self.refs.as_slice() {
                // A point alone measures nothing yet.
                [one] if one.point.is_some() || one.crossing.is_some() => return None,
                [one] => match one.last {
                    CachedPrim::Circle { .. } => DimKind::Diameter,
                    CachedPrim::Arc { .. } => DimKind::Radius,
                    _ => DimKind::Linear { orientation },
                },
                [a, b] if line(a) && line(b) => {
                    let l = |r: &GeomRef| match r.last {
                        CachedPrim::Line { a, b } => (DVec2::from_array(a), DVec2::from_array(b)),
                        _ => (DVec2::ZERO, DVec2::X),
                    };
                    if dd::parallel(l(a), l(b)) {
                        DimKind::Linear { orientation }
                    } else {
                        DimKind::Angle
                    }
                }
                [_, _] => DimKind::Linear { orientation },
                _ => return None,
            },
            DimMode::Angle if n == 2 => DimKind::Angle,
            DimMode::Radius if n == 1 => DimKind::Radius,
            DimMode::Diameter if n == 1 => DimKind::Diameter,
            // A cylinder seen side-on: across its two outlines.
            DimMode::Diameter if n == 2 => DimKind::Linear { orientation },
            DimMode::Chamfer if n >= 1 => DimKind::Chamfer,
            DimMode::Slope if n >= 1 => DimKind::Slope,
            DimMode::Taper if n == 2 => DimKind::Taper,
            DimMode::Curve if n == 1 => DimKind::Curve,
            DimMode::Chained if n >= 2 => DimKind::Chained { orientation },
            DimMode::Cumulated if n >= 2 => DimKind::Cumulated { orientation },
            DimMode::Stacked if n >= 2 => DimKind::Stacked { orientation },
            _ => return None,
        })
    }

    /// Puts the dimension at `at` (view plane; `None`: the default place).
    fn place(&mut self, cx: &mut Cx, at: Option<DVec2>) -> Result<Flow, &'static str> {
        let kind = self.kind().ok_or("err_drw_dim_refs")?;
        let id = self.view.ok_or("err_drw_dim_refs")?;
        let v = view_of(cx, id).ok_or("err_drw_no_view")?;
        let spacing = crate::settings::spacing(cx);
        let own = || Dimension::default_at(kind, &self.refs, v.scale, &spacing);
        let mut dim = made(0, kind, self.refs.clone(), at.unwrap_or_else(own));
        self.rows.dress(&mut dim)?;
        if drawing_true::is_false(&dim) && slanted(cx, id) {
            return Err(drawing_true::REFUSED);
        }
        dim.recount(&v.cache);
        if at.is_none() {
            // Clear of the dimensions there are: slope and taper of one edge
            // would stand on each other.
            dim.at = arrange::clear_place(v, &dim, &spacing).to_array();
        }
        self.rows.remember(cx);
        self.refs.clear();
        cx.doc.checkpoint();
        let Some(d) = cx.doc.drawing_mut() else {
            return Err("err_drw_no_drawing");
        };
        let dim_id = d.take_id();
        dim.id = dim_id;
        let v = d.view_mut(id).ok_or("err_drw_no_view")?;
        v.dimensions.push(dim);
        cx.selection = vec![SelItem::Feature(drawing::item(dim_id))];
        Ok(Flow::Finish)
    }

    /// Takes the vertex or edge under `p` (sheet mm) while it wants another;
    /// false when nothing was taken.
    pub(super) fn pick_at(&mut self, cx: &Cx, p: DVec2) -> bool {
        if self.refs.len() < self.mode.most() {
            let of_points = matches!(self.mode, DimMode::Auto) || self.mode.chain();
            if of_points && self.round_at > 0 {
                let found = edge_at(cx, p, self.view).and_then(|(view, r, q)| {
                    let v = view_of(cx, view)?;
                    Some((view, point_of_round(self.round_at, v, &r, q).transpose()?))
                });
                if let Some((view, made)) = found {
                    match made {
                        Ok(r) => {
                            self.view = Some(view);
                            self.refs.push(r);
                        }
                        Err(why) => self.refused = Some(why),
                    }
                    return true;
                }
            }
            // A click on a vertex (a line's end, a centre) picks the point:
            // distances between points.
            if of_points {
                if let Some((view, r, _)) = vertex_at(cx, p, self.view) {
                    self.view = Some(view);
                    self.refs.push(r);
                    return true;
                }
            }
            let pick = if self.mode == DimMode::Curve {
                dd::pick_any_edge
            } else {
                dd::pick_edge
            };
            if let Some((view, mut r, q)) = edge_at_with(cx, p, self.view, pick) {
                if self.mode == DimMode::Taper && self.refs.is_empty() {
                    // One side of a cone: the other comes with it.
                    if let Some(o) = view_of(cx, view)
                        .and_then(|v| other_sides(v, &r).find(|o| o.line().is_some()))
                    {
                        self.view = Some(view);
                        self.refs = vec![r, o];
                        return true;
                    }
                }
                // Diameter on one outline of a cylinder seen side-on: the
                // other outline comes with it.
                if self.mode == DimMode::Diameter && self.refs.is_empty() {
                    if let Some(other) = view_of(cx, view).and_then(|v| other_outline(v, &r)) {
                        self.view = Some(view);
                        self.refs = vec![r, other];
                        return true;
                    }
                }
                if self.mode.takes(&r.last) {
                    if self.mode.chain() {
                        // A chain measures points: the end of a line nearer
                        // the click, a circle's centre.
                        r.point = Some(match r.last {
                            CachedPrim::Line { a, b } => {
                                if DVec2::from_array(a).distance(q)
                                    <= DVec2::from_array(b).distance(q)
                                {
                                    RefPoint::Start
                                } else {
                                    RefPoint::End
                                }
                            }
                            _ => RefPoint::Center,
                        });
                    }
                    self.view = Some(view);
                    self.refs.push(r);
                    return true;
                }
            }
        }
        false
    }
}

/// The dimension `kind` over `refs`: a length across the two outlines of
/// one cylinder is its diameter, written with Ø (a
/// turned part's diameters are dimensioned so in its side view).
fn made(id: ItemId, kind: DimKind, refs: Vec<GeomRef>, at: DVec2) -> Dimension {
    let diameter = matches!(kind, DimKind::Linear { .. })
        && matches!(refs.as_slice(), [a, b] if outlines_of_one_face(a, b));
    let mut d = Dimension::new(id, kind, refs, at);
    if diameter {
        d.prefix = "Ø".into();
    }
    d
}

impl Command for DimensionTool {
    fn id(&self) -> &'static str {
        self.mode.id()
    }

    fn prompt(&self) -> &'static str {
        if self.kind().is_some() {
            "prompt_drw_dim_place"
        } else {
            match self.mode {
                DimMode::Slope => "prompt_drw_dim_slope",
                DimMode::Taper => "prompt_drw_dim_taper",
                DimMode::Curve => "prompt_drw_dim_curve",
                _ => "prompt_drw_dim_pick",
            }
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: true,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        self.rows = DimRows::remembered(cx);
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = vec![Field {
            key: "f_drw_dim_refs",
            value: FieldValue::Count(self.refs.len()),
        }];
        if matches!(self.mode, DimMode::Auto) || self.mode.chain() {
            out.push(orientation_field(self.orientation));
            out.push(choice("f_drw_dim_round_at", ROUND_AT, self.round_at));
        }
        let shape = DimShape {
            chamfer: self.mode == DimMode::Chamfer,
            slope: matches!(self.mode, DimMode::Slope | DimMode::Taper),
            length: matches!(self.mode, DimMode::Auto | DimMode::Diameter),
            stacked: self.mode == DimMode::Stacked,
            angle: self.mode == DimMode::Angle,
            round: matches!(self.mode, DimMode::Radius | DimMode::Diameter),
            radius: self.mode == DimMode::Radius,
            // Where its lines run is told of one that is there.
            straight: false,
        };
        self.rows.tool_fields(shape, &mut out);
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_drw_dim_orientation", FieldValue::Choice { selected, .. }) => {
                self.orientation = selected.min(3)
            }
            ("f_drw_dim_round_at", FieldValue::Choice { selected, .. }) => {
                self.round_at = selected.min(ROUND_AT.len() - 1)
            }
            (_, value) => self.rows.set_field(key, value),
        }
    }

    fn text(&self, key: &str, lang: crate::i18n::Lang) -> String {
        let dim = |kind| made(0, kind, self.refs.clone(), DVec2::ZERO);
        let size = self.kind().and_then(|kind| dim(kind).measured());
        self.rows.text(key, size, lang)
    }

    fn takes_number(&self, key: &str, _cell: Option<(usize, usize)>) -> bool {
        dim_rows::TYPED_NUMBERS.contains(&key)
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        self.rows.set_text(key, text);
        Ok(())
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        if self.pick_at(cx, p) {
            let why = self.refuse_false(cx, self.rows.has_value());
            self.refused = self.refused.take().or(why);
            return Flow::Continue;
        }
        let Some(v) = self.view.and_then(|id| view_of(cx, id)) else {
            return Flow::Continue;
        };
        let q = v.from_sheet(p);
        if self.kind().is_none() {
            return Flow::Continue;
        }
        let made = self.place(cx, Some(q));
        after_click(&mut self.refused, made)
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn sheet_hover(&mut self, _cx: &Cx, p: DVec2) {
        self.hover = Some(p);
    }

    fn sheet_preview(&self, cx: &Cx) -> Vec<kangal_kernel::draw2d::Stroke> {
        let (Some(kind), Some(p)) = (self.kind(), self.hover) else {
            return Vec::new();
        };
        let Some(v) = self.view.and_then(|id| view_of(cx, id)) else {
            return Vec::new();
        };
        let q = v.from_sheet(p);
        let mut d = made(0, kind, self.refs.clone(), q);
        // A tolerance half typed is not shown yet.
        let _ = self.rows.dress(&mut d);
        if drawing_true::is_false(&d) && slanted(cx, v.id) {
            return Vec::new();
        }
        d.recount(&v.cache);
        previewed(dd::dimension_strokes(v, &d))
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.place(cx, None)
    }
}

// ---- Thread Dimension ------------------------------------------------------------------

/// The name of a metric thread of nominal diameter `d` and pitch `p`
/// without its "M": "8" for a coarse M8, "8x1" for a fine one.
pub fn thread_size(d: f64, p: f64) -> String {
    let coarse = crate::thread::METRIC_COARSE
        .iter()
        .any(|s| (s.diameter - d).abs() < 1e-6 && (s.pitch - p).abs() < 1e-6);
    let n = |v: f64| crate::drafting_symbols::format_number(v, 0.01, '.');
    if coarse || p <= 0.0 {
        n(d)
    } else {
        format!("{}x{}", n(d), n(p))
    }
}

/// The thread line of a view of the active sheet nearest `p` (sheet mm):
/// its view, the reference to it, its thread and its number in it.
fn thread_at(cx: &Cx, p: DVec2) -> Option<(ItemId, GeomRef, usize, usize)> {
    let (view, r, _) = edge_at_with(cx, p, None, sheet_pick::thread_line)?;
    let n = r.edge[1];
    let (thread, line) = (n / drawing::THREAD_LINES, n % drawing::THREAD_LINES);
    Some((view, r, thread, line))
}

/// `drw_dim_thread`: Thread Dimensions. A click on the thin line
/// of a cosmetic thread dimensions the thread: across its two lines in a
/// side view, on its three-quarter circle in an end view, written with its
/// designation (M8, M8x1).
#[derive(Default)]
pub struct ThreadDimTool {
    /// Why the last click could not make it (`Command::take_refusal`).
    refused: Option<&'static str>,
}

impl ThreadDimTool {
    pub fn new() -> Self {
        Self::default()
    }

    /// Dimensions `thread` of view `view`, clicked on its line `r`, number
    /// `k`.
    fn make(
        cx: &mut Cx,
        (view, r, thread, k): (ItemId, GeomRef, usize, usize),
    ) -> Result<Flow, &'static str> {
        let v = view_of(cx, view).ok_or("err_drw_no_view")?;
        let src = v
            .source
            .as_deref()
            .and_then(|s| cx.drawing.get(s))
            .ok_or("err_drw_source_closed")?;
        let t = src.threads.get(thread).ok_or("err_drw_no_thread")?;
        let size = thread_size(t.diameter, t.pitch);
        let (kind, refs) = match r.last {
            CachedPrim::Line { .. } => {
                // The other line of the same thread, parallel to this one.
                let line = r.line().ok_or("err_drw_no_thread")?;
                let other = v
                    .cache
                    .threads
                    .iter()
                    .filter(|e| {
                        e.source.is_some_and(|[s, n]| {
                            s == drawing::THREAD_SOURCE
                                && n / drawing::THREAD_LINES == thread
                                && n % drawing::THREAD_LINES != k
                        })
                    })
                    .filter_map(|e| dd::reference_to(v, e))
                    .find(|o| {
                        o.line().is_some_and(|l| {
                            dd::parallel(l, line)
                                && (l.0 - line.0)
                                    .perp_dot((line.1 - line.0).normalize_or_zero())
                                    .abs()
                                    > 1e-9
                        })
                    })
                    .ok_or("err_drw_no_thread")?;
                (
                    DimKind::Linear {
                        orientation: DimOrientation::Auto,
                    },
                    vec![r, other],
                )
            }
            _ => (DimKind::Diameter, vec![r]),
        };
        let at = Dimension::default_at(kind, &refs, v.scale, &crate::settings::spacing(cx));
        let mut dim = Dimension::new(0, kind, refs, at);
        dim.prefix = "M".into();
        dim.value = Some(size);
        cx.doc.checkpoint();
        let d = cx.doc.drawing_mut().ok_or("err_drw_no_drawing")?;
        let id = d.take_id();
        dim.id = id;
        d.view_mut(view)
            .ok_or("err_drw_no_view")?
            .dimensions
            .push(dim);
        cx.selection = vec![SelItem::Feature(drawing::item(id))];
        Ok(Flow::Finish)
    }
}

impl Command for ThreadDimTool {
    fn id(&self) -> &'static str {
        "drw_dim_thread"
    }

    fn prompt(&self) -> &'static str {
        "prompt_drw_dim_thread"
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: true,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        vec![Field {
            key: "f_drw_thread_hint",
            value: FieldValue::Info("prompt_drw_dim_thread"),
        }]
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        // A click elsewhere waits for one on a thread.
        let Some(found) = thread_at(cx, p) else {
            return Flow::Continue;
        };
        after_click(&mut self.refused, Self::make(cx, found))
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn ok(&mut self, _cx: &mut Cx) -> Result<Flow, &'static str> {
        Err("err_drw_no_thread")
    }
}

// ---- Geometrical Tolerance, Datum Feature ----------------------------------------------

/// `drw_gdt` (a feature control frame) and `drw_datum_feature`: attached
/// to an edge or a dimension, then placed.
pub struct GdtTool {
    view: Option<ItemId>,
    attach: Option<Attach>,
    kind: NoteKind,
    /// The datums of the drawing.
    letters: Vec<crate::part_notes::frame_check::Known>,
    /// Why the last click could not make it (`Command::take_refusal`).
    refused: Option<&'static str>,
}

impl GdtTool {
    pub fn frame() -> Self {
        Self::with(frame_rows::new_frame())
    }

    pub fn datum() -> Self {
        Self::with(NoteKind::Datum { letter: "A".into() })
    }

    fn with(kind: NoteKind) -> Self {
        GdtTool {
            view: None,
            attach: None,
            kind,
            letters: Vec::new(),
            refused: None,
        }
    }

    fn is_datum(&self) -> bool {
        matches!(self.kind, NoteKind::Datum { .. })
    }

    fn place(&mut self, cx: &mut Cx, at: Option<DVec2>) -> Result<Flow, &'static str> {
        frame_rows::check(&self.kind)?;
        let kind = self.kind.clone();
        let attach = self.attach.clone().ok_or("err_drw_gdt_attach")?;
        let id = self.view.ok_or("err_drw_gdt_attach")?;
        let v = view_of(cx, id).ok_or("err_drw_no_view")?;
        let at = match at {
            Some(at) => at,
            None => {
                let probe = GdtNote {
                    id: 0,
                    kind: kind.clone(),
                    attach: attach.clone(),
                    at: [0.0; 2],
                    lost: false,
                };
                let t = probe.target(v).ok_or("err_drw_gdt_attach")?;
                t + DVec2::new(1.0, 1.0) * (dd::DEFAULT_OFFSET / v.scale)
            }
        };
        kept_rows::remember(cx, self, frame_rows::KEPT);
        cx.doc.checkpoint();
        let Some(d) = cx.doc.drawing_mut() else {
            return Err("err_drw_no_drawing");
        };
        let note_id = d.take_id();
        let v = d.view_mut(id).ok_or("err_drw_no_view")?;
        v.gdt.push(GdtNote {
            id: note_id,
            kind,
            attach,
            at: at.to_array(),
            lost: false,
        });
        cx.selection = vec![SelItem::Feature(drawing::item(note_id))];
        Ok(Flow::Finish)
    }
}

impl Command for GdtTool {
    fn id(&self) -> &'static str {
        if self.is_datum() {
            "drw_datum_feature"
        } else {
            "drw_gdt"
        }
    }

    fn prompt(&self) -> &'static str {
        if self.attach.is_some() {
            "prompt_drw_gdt_place"
        } else {
            "prompt_drw_gdt_pick"
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: None,
            point: true,
            dialog: true,
        }
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        let d = cx.doc.drawing().ok_or("err_drw_no_drawing")?;
        if self.is_datum() {
            // The next letter no datum of the drawing has yet.
            let used: Vec<String> = d
                .views()
                .flat_map(|v| v.gdt.iter())
                .filter_map(|n| match &n.kind {
                    NoteKind::Datum { letter } => Some(letter.clone()),
                    _ => None,
                })
                .collect();
            let letter = (1..)
                .map(drawing::letter)
                .find(|l| !used.contains(l))
                .unwrap_or_else(|| "A".into());
            self.kind = NoteKind::Datum { letter };
        } else {
            kept_rows::recall(cx, self, frame_rows::KEPT);
            self.letters = frame_rows::letters(cx);
        }
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        let mut out = Vec::new();
        frame_rows::fields(&self.kind, &mut out);
        out.extend(frame_rows::wrong_row(&self.kind, &self.letters));
        out
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            (_, value) => frame_rows::set_field(&mut self.kind, key, value),
        }
    }

    fn text(&self, key: &str, lang: crate::i18n::Lang) -> String {
        if key == frame_rows::WRONG {
            return frame_rows::wrong_text(&self.kind, &self.letters, lang);
        }
        frame_rows::text(&self.kind, key)
    }

    fn set_text(&mut self, _cx: &mut Cx, key: &str, text: &str) -> Result<(), &'static str> {
        frame_rows::set_text(&mut self.kind, key, text)
    }

    fn point(&mut self, cx: &mut Cx, p: DVec2) -> Flow {
        if self.attach.is_none() {
            if let Some((view, dim)) = dimension_at(cx, p) {
                self.view = Some(view);
                self.attach = Some(Attach::Dimension(dim));
            } else if let Some((view, edge, q)) = edge_at(cx, p, None) {
                let near = dd::nearest(&edge.last, q).1.to_array();
                self.view = Some(view);
                self.attach = Some(Attach::Edge { edge, near });
            }
            return Flow::Continue;
        }
        let Some(v) = self.view.and_then(|id| view_of(cx, id)) else {
            return Flow::Continue;
        };
        let q = v.from_sheet(p);
        let made = self.place(cx, Some(q));
        after_click(&mut self.refused, made)
    }

    fn take_refusal(&mut self) -> Option<&'static str> {
        self.refused.take()
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.place(cx, None)
    }
}

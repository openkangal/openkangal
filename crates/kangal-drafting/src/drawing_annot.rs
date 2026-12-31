// SPDX-License-Identifier: AGPL-3.0-or-later
//! Annotations, 2D geometry and tables of a drawing (docs/design/drafting.md
//! section 11): texts with or without a leader, balloons, surface texture
//! (roughness) symbols, axis lines and centre lines added by hand, area fills,
//! lines, circles and arcs, tables and the bill of material of a product view.
//!
//! An annotation belongs to a view or to the sheet. One of a view is kept
//! in the view plane (model millimetres) and drawn with the view's shrunk
//! style (`drawing_dim::view_style`), so it moves with the view and keeps
//! its paper size. What it points at is an edge reference
//! (`drawing_dim::GeomRef`), looked up again after every projection like a
//! dimension's: a balloon follows its component, an axis line its
//! cylinder. One of the sheet is kept in sheet millimetres and points at
//! fixed points only.
//!
//! A table is a thing of the sheet. A bill of material lists the
//! first-level components of the product a view shows (one row per
//! referenced part or product, with its quantity); its rows are kept in
//! the file and taken again from the product when its view is updated.
//! Generate Balloons numbers the balloons as the rows.

use crate::bend_rows::BendRow;
use crate::drafting_symbols::annotation as ann;
use crate::drafting_symbols::fold::Fold;
use crate::drafting_symbols::roughness::{self, Process, Requirements};
use crate::drafting_symbols::table::{Align, Growth, Table};
use crate::drafting_symbols::{perp, unit, ArrowKind, Style, TextBlock};
use crate::drawing::{CachedPrim, DrawingSheet, ItemId, View, ViewCache};
use crate::drawing_block::StoredPen;
use crate::drawing_bom;
pub use crate::drawing_bom::{BomLook, BomOrder, BomRow, BOM_COLUMNS};
use crate::drawing_dim::{nearest, GeomRef};
use crate::drawing_hole::{HoleNoteLook, HoleSpec, HoleTableLook};
use crate::drawing_points::{self, PointRow};
use crate::hole_ring;
pub use crate::typed_table::CellsLook;
use glam::DVec2;
use kangal_base::unit_system::UnitSystem;
use kangal_kernel::draw2d::{Pen, Prim, Stroke};
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;

/// How far (paper mm) Generate Balloons puts a balloon from its edge.
pub const BALLOON_OFFSET: f64 = 15.0;

fn v2(p: [f64; 2]) -> DVec2 {
    DVec2::from_array(p)
}

/// What an annotation points at.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Target {
    /// An edge of the view, at the point of it nearest `near`.
    Edge { edge: GeomRef, near: [f64; 2] },
    /// A fixed point of the view plane or the sheet.
    Point([f64; 2]),
}

impl Target {
    /// The point pointed at.
    pub fn point(&self) -> DVec2 {
        match self {
            // A vertex (a line's end, a centre) is that point; an edge
            // the point of it nearest where it was clicked.
            Target::Edge { edge, .. } if edge.point.is_some() => edge.point(),
            Target::Edge { edge, near } => nearest(&edge.last, v2(*near)).1,
            Target::Point(p) => v2(*p),
        }
    }

    /// Looks its edge up in `cache` again; true when found (a point always
    /// is).
    fn resolve(&mut self, cache: &ViewCache) -> bool {
        match self {
            Target::Edge { edge, near } => {
                let found = edge.resolve(cache);
                if found {
                    *near = nearest(&edge.last, v2(*near)).1.to_array();
                }
                found
            }
            Target::Point(_) => true,
        }
    }

    fn edge(&self) -> Option<&GeomRef> {
        match self {
            Target::Edge { edge, .. } => Some(edge),
            Target::Point(_) => None,
        }
    }
}

/// ISO 1302: whether removing material is required.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StoredProcess {
    #[default]
    Any,
    Removal,
    NoRemoval,
}

impl StoredProcess {
    pub const ALL: [StoredProcess; 3] = [
        StoredProcess::Any,
        StoredProcess::Removal,
        StoredProcess::NoRemoval,
    ];
    pub const KEYS: &'static [&'static str] =
        &["drw_rough_any", "drw_rough_removal", "drw_rough_no_removal"];

    pub(crate) fn process(self) -> Process {
        match self {
            StoredProcess::Any => Process::Any,
            StoredProcess::Removal => Process::Removal,
            StoredProcess::NoRemoval => Process::NoRemoval,
        }
    }
}

fn is_false(b: &bool) -> bool {
    !*b
}

fn is_default<T: Default + PartialEq>(t: &T) -> bool {
    *t == T::default()
}

/// The frame around a text.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum TextFrame {
    #[default]
    None,
    Rectangle,
    Rounded,
    Circle,
    /// A flag (Flag Note).
    Flag,
}

impl TextFrame {
    pub const ALL: [TextFrame; 5] = [
        TextFrame::None,
        TextFrame::Rectangle,
        TextFrame::Rounded,
        TextFrame::Circle,
        TextFrame::Flag,
    ];
    pub const KEYS: &'static [&'static str] = &[
        "drw_frame_none",
        "drw_frame_rectangle",
        "drw_frame_rounded",
        "drw_frame_circle",
        "drw_frame_flag",
    ];

    pub fn index(self) -> usize {
        Self::ALL.iter().position(|f| *f == self).unwrap_or(0)
    }

    fn shape(self) -> ann::FrameShape {
        match self {
            TextFrame::None => ann::FrameShape::None,
            TextFrame::Rectangle => ann::FrameShape::Rectangle,
            TextFrame::Rounded => ann::FrameShape::Rounded,
            TextFrame::Circle => ann::FrameShape::Circle,
            TextFrame::Flag => ann::FrameShape::Flag,
        }
    }
}

/// The basic weld symbol (ISO 2553), as stored.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StoredWeld {
    #[default]
    Fillet,
    SquareButt,
    VButt,
    BevelButt,
    Spot,
}

impl StoredWeld {
    pub const ALL: [StoredWeld; 5] = [
        StoredWeld::Fillet,
        StoredWeld::SquareButt,
        StoredWeld::VButt,
        StoredWeld::BevelButt,
        StoredWeld::Spot,
    ];
    pub const KEYS: &'static [&'static str] = &[
        "drw_weld_fillet",
        "drw_weld_square",
        "drw_weld_v",
        "drw_weld_bevel",
        "drw_weld_spot",
    ];

    fn kind(self) -> ann::WeldKind {
        match self {
            StoredWeld::Fillet => ann::WeldKind::Fillet,
            StoredWeld::SquareButt => ann::WeldKind::SquareButt,
            StoredWeld::VButt => ann::WeldKind::VButt,
            StoredWeld::BevelButt => ann::WeldKind::BevelButt,
            StoredWeld::Spot => ann::WeldKind::Spot,
        }
    }
}

/// Which side of the joint a weld is on (ISO 2553 system A).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StoredWeldSide {
    #[default]
    Arrow,
    Other,
    Both,
}

impl StoredWeldSide {
    pub const ALL: [StoredWeldSide; 3] = [
        StoredWeldSide::Arrow,
        StoredWeldSide::Other,
        StoredWeldSide::Both,
    ];
    pub const KEYS: &'static [&'static str] = &[
        "drw_weld_arrow_side",
        "drw_weld_other_side",
        "drw_weld_both_sides",
    ];

    fn side(self) -> ann::WeldSide {
        match self {
            StoredWeldSide::Arrow => ann::WeldSide::Arrow,
            StoredWeldSide::Other => ann::WeldSide::Other,
            StoredWeldSide::Both => ann::WeldSide::Both,
        }
    }
}

/// The surface of a weld (ISO 2553 supplementary symbol).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum StoredFinish {
    #[default]
    None,
    Flush,
    Convex,
    Concave,
}

impl StoredFinish {
    pub const ALL: [StoredFinish; 4] = [
        StoredFinish::None,
        StoredFinish::Flush,
        StoredFinish::Convex,
        StoredFinish::Concave,
    ];
    pub const KEYS: &'static [&'static str] = &[
        "drw_weld_finish_none",
        "drw_weld_flush",
        "drw_weld_convex",
        "drw_weld_concave",
    ];

    fn finish(self) -> ann::WeldFinish {
        match self {
            StoredFinish::None => ann::WeldFinish::None,
            StoredFinish::Flush => ann::WeldFinish::Flush,
            StoredFinish::Convex => ann::WeldFinish::Convex,
            StoredFinish::Concave => ann::WeldFinish::Concave,
        }
    }
}

/// `text` with every `<name>` that `links` knows replaced by its value
/// (attribute links): a linked text shows the model's value as
/// last taken. Unknown names stay as written.
pub fn linked_text(text: &str, links: &BTreeMap<String, String>) -> String {
    if links.is_empty() {
        return text.to_owned();
    }
    let mut out = String::new();
    let mut rest = text;
    while let Some(i) = rest.find('<') {
        out.push_str(&rest[..i]);
        let tail = &rest[i..];
        match tail.find('>') {
            Some(j) => match links.get(&tail[1..j]) {
                Some(v) => {
                    out.push_str(v);
                    rest = &tail[j + 1..];
                }
                None => {
                    out.push('<');
                    rest = &tail[1..];
                }
            },
            None => {
                out.push_str(tail);
                rest = "";
            }
        }
    }
    out.push_str(rest);
    out
}

/// The `<name>` placeholders of `text`, in order, once each.
pub fn link_names(text: &str) -> Vec<String> {
    let mut out: Vec<String> = Vec::new();
    let mut rest = text;
    while let Some(i) = rest.find('<') {
        let tail = &rest[i + 1..];
        let Some(j) = tail.find('>') else { break };
        let name = &tail[..j];
        if !name.is_empty() && !name.contains('<') && !out.iter().any(|n| n == name) {
            out.push(name.to_owned());
        }
        rest = &tail[j + 1..];
    }
    out
}

/// What an annotation is.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum AnnotKind {
    /// A text, its first baseline starting at `at`; with a leader, the
    /// text sits on the leader's shoulder at `at`.
    Text {
        text: String,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        leader: Option<Target>,
        /// The frame around it.
        #[serde(default, skip_serializing_if = "is_default")]
        frame: TextFrame,
        /// The model values its `<name>` placeholders show, as last taken from
        /// the view's 3D (attribute links).
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        links: BTreeMap<String, String>,
        /// The height of its letters, paper mm; 0: the drawing's.
        #[serde(default, skip_serializing_if = "is_zero")]
        height: f64,
        /// How wide it may be, paper mm: it is broken into lines there; 0:
        /// only where it was typed so.
        #[serde(default, skip_serializing_if = "is_zero")]
        width: f64,
    },
    /// A balloon (ISO 6433) centred at `at`, its leader on `target`.
    Balloon {
        text: String,
        target: Target,
        /// The part whose number it shows (`BomRow::key`): the text follows
        /// the product. Absent: the text was typed.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        part: Option<String>,
        /// Further numbers on the same leader, beside the first: the washer
        /// and the nut of a screw.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        more: Vec<BalloonPart>,
    },
    /// A surface texture symbol (ISO 1302) standing on its edge at the
    /// target point, on the side of `at`.
    Roughness {
        #[serde(default)]
        process: StoredProcess,
        /// The requirement in position a ("Ra 1.6").
        a: String,
        /// The manufacturing method in position c.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        c: String,
        #[serde(default, skip_serializing_if = "is_false")]
        all_around: bool,
        target: Target,
        /// The symbol stands upright at `at`, a leader runs to the surface.
        #[serde(default, skip_serializing_if = "is_false")]
        leader: bool,
        /// A second requirement under the first, position b.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        b: String,
        /// The lay of the surface, position d (`=`, `X`, `M`).
        #[serde(default, skip_serializing_if = "String::is_empty")]
        d: String,
        /// The machining allowance, mm, position e.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        e: String,
    },
    /// The surface symbol that holds for the whole sheet, its foot at `at`:
    /// the value given or the one most symbols have, and in brackets the
    /// others in use (`surface_signs.rs`).
    GeneralRoughness {
        #[serde(default)]
        process: StoredProcess,
        /// Empty: the one used most.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        a: String,
    },
    /// The ring a circle of holes stands on, with a short stroke across it at
    /// each hole.
    HoleRing {
        holes: Vec<GeomRef>,
    },
    /// A 2D arrow from `from` to its head at `at`.
    Arrow {
        from: [f64; 2],
    },
    /// A datum target (ISO 5459) on `target`, its frame circle at `at`: a point
    /// (`radius` 0) or a circular area.
    DatumTarget {
        /// "A1".
        label: String,
        /// The area size written above the label ("Ø4").
        #[serde(default, skip_serializing_if = "String::is_empty")]
        area: String,
        #[serde(default, skip_serializing_if = "is_default")]
        radius: f64,
        target: Target,
    },
    /// A weld symbol (ISO 2553) whose arrow points at `target`, its reference
    /// line from the elbow at `at`.
    Weld {
        #[serde(default)]
        weld: StoredWeld,
        #[serde(default, skip_serializing_if = "is_default")]
        side: StoredWeldSide,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        size: String,
        #[serde(default, skip_serializing_if = "String::is_empty")]
        length: String,
        #[serde(default, skip_serializing_if = "is_default")]
        finish: StoredFinish,
        #[serde(default, skip_serializing_if = "is_false")]
        all_around: bool,
        #[serde(default, skip_serializing_if = "is_false")]
        field: bool,
        /// The tail's text (process, reference); empty: no tail.
        #[serde(default, skip_serializing_if = "String::is_empty")]
        tail: String,
        /// The number of the weld of the product it stands for (drawing_weld.rs):
        /// all but its side is that one's, as last taken.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        seam: Option<u32>,
        target: Target,
    },
    /// A coordinate dimension (Coordinate Dimension): the coordinates
    /// of the target point in the view, measured from the view's origin (the
    /// model's origin, [`View::model_origin`]), written at `at` with a leader.
    Coordinate {
        target: Target,
    },
    /// All a shop needs of a hole at one spot, on a leader's shoulder at `at`
    /// (`drawing_hole`).
    HoleNote {
        /// The circle or the outline of the hole.
        target: Target,
        #[serde(default, skip_serializing_if = "is_default")]
        look: HoleNoteLook,
        /// The hole as last taken from the view's 3D.
        hole: HoleSpec,
        /// What it said before the hole changed, until somebody confirms it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        was: Option<String>,
    },
    /// The axis line halfway between two lines (a cylinder seen side-on).
    AxisLine {
        a: GeomRef,
        b: GeomRef,
    },
    /// The centre lines of a circle or arc.
    CenterLine {
        circle: GeomRef,
    },
    /// A filled or hatched polygon.
    AreaFill {
        points: Vec<[f64; 2]>,
        /// Hatch angle (degrees) and spacing (paper mm); absent: solid.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pattern: Option<[f64; 2]>,
        /// The islands left out (a hole seen end-on), when the area was found
        /// from a click inside it.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        holes: Vec<Vec<[f64; 2]>>,
    },
    Line {
        a: [f64; 2],
        b: [f64; 2],
    },
    Circle {
        center: [f64; 2],
        radius: f64,
    },
    /// Counter-clockwise from `start` to `end` (radians).
    Arc {
        center: [f64; 2],
        radius: f64,
        start: f64,
        end: f64,
    },
}

/// A further number of a balloon.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct BalloonPart {
    pub text: String,
    /// As that of the balloon itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub part: Option<String>,
}

/// An annotation or 2D element of a view or sheet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Annotation {
    pub id: ItemId,
    pub kind: AnnotKind,
    /// Where its text or symbol is (its owner's plane); geometry and
    /// lines between edges do not use it.
    pub at: [f64; 2],
    /// An edge it refers to was not found when the view was last
    /// projected.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub lost: bool,
    /// What a line, a circle or an arc is drawn with; absent: as a visible
    /// edge.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pen: Option<StoredPen>,
}

fn is_zero(v: &f64) -> bool {
    *v == 0.0
}

/// The strokes' text block for `text` in letters of `h`, `width` wide at most
/// (0: any width): one run per line, downwards.
fn block(text: &str, h: f64, width: f64, style: &Style) -> TextBlock {
    let lines = crate::text_lines::lines(text, width, h).into_iter();
    let down = style.line_spacing * h;
    let run = |(i, (indent, line)): (usize, (f64, String))| {
        (DVec2::new(indent, -down * i as f64), h, line)
    };
    TextBlock {
        runs: lines.enumerate().map(run).collect(),
        ..Default::default()
    }
}

fn line_of(r: &GeomRef) -> Option<(DVec2, DVec2)> {
    match r.last {
        CachedPrim::Line { a, b } => Some((v2(a), v2(b))),
        _ => None,
    }
}

fn circle_of(r: &GeomRef) -> Option<(DVec2, f64)> {
    match r.last {
        CachedPrim::Circle { center, radius } | CachedPrim::Arc { center, radius, .. } => {
            Some((v2(center), radius))
        }
        _ => None,
    }
}

impl Annotation {
    pub fn at(&self) -> DVec2 {
        v2(self.at)
    }

    /// Its name, as the canvas and the selection boxes show it.
    pub fn label(&self) -> String {
        match &self.kind {
            AnnotKind::Text { text, .. } => text.lines().next().unwrap_or("").to_owned(),
            AnnotKind::Balloon { text, .. } => format!("Balloon {text}"),
            AnnotKind::Roughness { a, .. } => format!("Roughness {a}"),
            AnnotKind::Arrow { .. } => "Arrow".into(),
            AnnotKind::DatumTarget { label, .. } => format!("Datum target {label}"),
            AnnotKind::Weld { .. } => "Weld".into(),
            AnnotKind::Coordinate { .. } => "Coordinates".into(),
            AnnotKind::HoleNote { look, hole, .. } => {
                hole.note(look, &Style::default()).replace('\n', " / ")
            }
            AnnotKind::AxisLine { .. } => "Axis line".into(),
            AnnotKind::CenterLine { .. } => "Center line".into(),
            AnnotKind::GeneralRoughness { .. } => "General roughness".into(),
            AnnotKind::HoleRing { holes } => format!("Ring of {} holes", holes.len()),
            AnnotKind::AreaFill { .. } => "Area fill".into(),
            AnnotKind::Line { .. } => "Line".into(),
            AnnotKind::Circle { .. } => "Circle".into(),
            AnnotKind::Arc { .. } => "Arc".into(),
        }
    }

    /// What a text or a balloon says.
    pub fn text(&self) -> Option<&str> {
        match &self.kind {
            AnnotKind::Text { text, .. } | AnnotKind::Balloon { text, .. } => Some(text),
            _ => None,
        }
    }

    /// What it points at, when it points at something.
    pub fn target(&self) -> Option<&Target> {
        match &self.kind {
            AnnotKind::Text { leader, .. } => leader.as_ref(),
            AnnotKind::Balloon { target, .. }
            | AnnotKind::Roughness { target, .. }
            | AnnotKind::DatumTarget { target, .. }
            | AnnotKind::Weld { target, .. }
            | AnnotKind::HoleNote { target, .. }
            | AnnotKind::Coordinate { target } => Some(target),
            _ => None,
        }
    }

    /// The edges it refers to.
    pub fn refs(&self) -> Vec<&GeomRef> {
        match &self.kind {
            AnnotKind::AxisLine { a, b } => vec![a, b],
            AnnotKind::CenterLine { circle } => vec![circle],
            AnnotKind::HoleRing { holes } => holes.iter().collect(),
            _ => (self.target().and_then(Target::edge).into_iter()).collect(),
        }
    }

    /// Looks its edges up in `cache` again and marks it lost when one is
    /// not there.
    fn resolve(&mut self, cache: &ViewCache) {
        self.lost = !match &mut self.kind {
            AnnotKind::Text {
                leader: Some(t), ..
            }
            | AnnotKind::Balloon { target: t, .. }
            | AnnotKind::Roughness { target: t, .. }
            | AnnotKind::DatumTarget { target: t, .. }
            | AnnotKind::Weld { target: t, .. }
            | AnnotKind::HoleNote { target: t, .. }
            | AnnotKind::Coordinate { target: t } => t.resolve(cache),
            AnnotKind::AxisLine { a, b } => a.resolve(cache) & b.resolve(cache),
            AnnotKind::CenterLine { circle } => circle.resolve(cache),
            AnnotKind::HoleRing { holes } => {
                (holes.iter_mut()).fold(true, |all, hole| hole.resolve(cache) & all)
            }
            _ => true,
        };
    }

    /// Can it be put elsewhere? Lines between edges are where these are.
    pub fn moves(&self) -> bool {
        !matches!(
            self.kind,
            AnnotKind::AxisLine { .. } | AnnotKind::CenterLine { .. } | AnnotKind::HoleRing { .. }
        )
    }

    /// Moves it by `step` (its owner's plane): a text or symbol moves its
    /// place, geometry all its points; what does not [move](Self::moves)
    /// stays.
    pub fn translate(&mut self, step: DVec2) {
        if !self.moves() {
            return;
        }
        let mv = |p: &mut [f64; 2]| *p = (v2(*p) + step).to_array();
        match &mut self.kind {
            AnnotKind::AreaFill { points, holes, .. } => {
                points.iter_mut().for_each(mv);
                holes.iter_mut().flatten().for_each(mv);
            }
            AnnotKind::Line { a, b } => {
                mv(a);
                mv(b);
            }
            AnnotKind::Circle { center, .. } | AnnotKind::Arc { center, .. } => mv(center),
            AnnotKind::Arrow { from } => mv(from),
            _ => {}
        }
        mv(&mut self.at);
    }

    /// Is it geometry drawn on the view, not a symbol or a text?
    fn is_geometry(&self) -> bool {
        matches!(
            self.kind,
            AnnotKind::AreaFill { .. }
                | AnnotKind::Line { .. }
                | AnnotKind::Circle { .. }
                | AnnotKind::Arc { .. }
        )
    }

    /// Whether it is a line, a circle or an arc, which have a pen of their
    /// own.
    pub fn takes_pen(&self) -> bool {
        self.is_geometry() && !matches!(self.kind, AnnotKind::AreaFill { .. })
    }

    /// The pen its line, circle or arc is drawn with.
    pub fn pen(&self) -> Pen {
        let own = self.pen.as_ref().map(StoredPen::pen);
        own.unwrap_or_else(crate::drawing_pens::visible_pen)
    }

    /// It as drawn on the paper of a view shortened by `fold`, and how far
    /// its target moved.
    fn on_paper(&self, fold: &Fold) -> (Annotation, DVec2) {
        let mut out = self.clone();
        let to = |p: &mut [f64; 2]| *p = fold.to_paper(v2(*p)).to_array();
        let edge = |r: &mut GeomRef| match &mut r.last {
            CachedPrim::Line { a, b } => {
                to(a);
                to(b);
            }
            CachedPrim::Arc { center, .. } | CachedPrim::Circle { center, .. } => to(center),
            CachedPrim::Polyline { points, .. } => points.iter_mut().for_each(to),
        };
        to(&mut out.at);
        let mut by = DVec2::ZERO;
        match &mut out.kind {
            AnnotKind::Text {
                leader: Some(target),
                ..
            }
            | AnnotKind::Balloon { target, .. }
            | AnnotKind::Roughness { target, .. }
            | AnnotKind::DatumTarget { target, .. }
            | AnnotKind::Weld { target, .. }
            | AnnotKind::HoleNote { target, .. }
            | AnnotKind::Coordinate { target } => {
                let before = target.point();
                by = fold.to_paper(before) - before;
                match target {
                    Target::Edge { edge: e, near } => {
                        edge(e);
                        to(near);
                    }
                    Target::Point(p) => to(p),
                }
            }
            AnnotKind::Arrow { from } => to(from),
            AnnotKind::AxisLine { a, b } => {
                edge(a);
                edge(b);
            }
            AnnotKind::CenterLine { circle } => edge(circle),
            AnnotKind::HoleRing { holes } => holes.iter_mut().for_each(edge),
            _ => {}
        }
        (out, by)
    }

    /// Its strokes in its owner's plane, with `style` (a view's shrunk
    /// style, or the paper style on a sheet).
    pub fn plane_strokes(&self, style: &Style) -> Vec<Stroke> {
        self.plane_strokes_from(style, DVec2::ZERO)
    }

    /// [`Annotation::plane_strokes`] with coordinates measured from
    /// `origin` (a view's [`View::model_origin`]).
    pub fn plane_strokes_from(&self, style: &Style, origin: DVec2) -> Vec<Stroke> {
        let at = self.at();
        let pen = style.thin;
        let drawn = self.pen();
        let stroke = |prim| Stroke { prim, pen: drawn };
        match &self.kind {
            AnnotKind::Text {
                text,
                leader,
                frame,
                links,
                height,
                width,
            } => {
                let h = match *height > 0.0 {
                    true => height * style.paper,
                    false => style.text_height,
                };
                let b = block(&linked_text(text, links), h, width * style.paper, style);
                let (lo, hi) = b.bounds();
                let (mut out, at_lo) = match leader {
                    Some(t) => {
                        // Where leader_text puts the block: its bottom
                        // middle on the shoulder.
                        let right = at.x >= t.point().x;
                        let len = b.width() + 2.0 * style.text_gap;
                        let tip = at + DVec2::X * if right { len } else { -len };
                        let c = (at + tip) / 2.0 + DVec2::Y * style.text_offset;
                        let anchor = DVec2::new((lo.x + hi.x) / 2.0, lo.y);
                        (
                            ann::leader_text(&[t.point(), at], &b, ArrowKind::Filled, style),
                            c - anchor,
                        )
                    }
                    None => (b.place(at, DVec2::ZERO, 0.0, pen), at),
                };
                out.extend(ann::text_frame(
                    frame.shape(),
                    at_lo + lo,
                    at_lo + hi,
                    style,
                ));
                out
            }
            AnnotKind::Arrow { from } => ann::leader(&[at, v2(*from)], ArrowKind::Filled, style),
            AnnotKind::DatumTarget {
                label,
                area,
                radius,
                target,
            } => {
                let kind = if *radius > 0.0 {
                    crate::drafting_symbols::gdt::TargetKind::Area(*radius)
                } else {
                    crate::drafting_symbols::gdt::TargetKind::Point
                };
                crate::drafting_symbols::gdt::datum_target(
                    target.point(),
                    kind,
                    at,
                    label,
                    area,
                    style,
                )
            }
            AnnotKind::Weld {
                weld,
                side,
                size,
                length,
                finish,
                all_around,
                field,
                tail,
                seam,
                target,
            } => ann::weld_with(
                target.point(),
                at,
                weld.kind(),
                side.side(),
                // Of a weld that is gone: nobody is to weld after it.
                &match self.lost && seam.is_some() {
                    true => format!("? {size}"),
                    false => size.clone(),
                },
                length,
                &ann::WeldExtras {
                    finish: finish.finish(),
                    all_around: *all_around,
                    field: *field,
                    tail: tail.clone(),
                },
                style,
            ),
            AnnotKind::Coordinate { target } => {
                let p = target.point();
                let c = p - origin;
                let text = format!("({}, {})", style.length(c.x), style.length(c.y));
                let b = TextBlock::single(&text, style.text_height);
                ann::leader_text(&[p, at], &b, ArrowKind::Dot, style)
            }
            AnnotKind::HoleNote {
                target, look, hole, ..
            } => {
                // The figures are those of the paper, the letters as tall as
                // the shrunk style has them.
                let b = hole.block(look, style, style.text_height);
                let tip = match target.edge().and_then(circle_of) {
                    // On the rim, pointing at the centre.
                    Some((c, r)) => c + unit(at - c) * r,
                    None => target.point(),
                };
                ann::leader_text(&[tip, at], &b, ArrowKind::Filled, style)
            }
            AnnotKind::Balloon {
                text, target, more, ..
            } => {
                let to = target.point();
                let mut out = ann::balloon(at, text, to, ArrowKind::Filled, style);
                // The others stand in a row on the side away from the part.
                let side = if at.x < to.x { -1.0 } else { 1.0 };
                let mut c = at;
                let mut r = ann::balloon_radius(text, style);
                for m in more {
                    let next = ann::balloon_radius(&m.text, style);
                    c.x += side * (r + next);
                    r = next;
                    out.extend(ann::numbered_circle(c, &m.text, style));
                }
                out
            }
            AnnotKind::Roughness {
                process,
                a,
                c,
                all_around,
                target,
                leader,
                b,
                d,
                e,
            } => {
                let req = Requirements {
                    a: a.clone(),
                    b: b.clone(),
                    c: c.clone(),
                    d: d.clone(),
                    e: e.clone(),
                };
                if *leader {
                    // Upright at `at`, a leader from its foot to the
                    // surface.
                    let mut out = roughness::surface_texture(
                        at,
                        DVec2::Y,
                        process.process(),
                        &req,
                        *all_around,
                        style,
                    );
                    out.extend(ann::leader(&[target.point(), at], ArrowKind::Filled, style));
                    return out;
                }
                let foot = target.point();
                let side = at - foot;
                let n = match target.edge().map(|e| &e.last) {
                    Some(CachedPrim::Line { a, b }) => perp(unit(v2(*b) - v2(*a))),
                    Some(CachedPrim::Circle { center, .. } | CachedPrim::Arc { center, .. }) => {
                        unit(foot - v2(*center))
                    }
                    _ => unit(side),
                };
                let up = if n.dot(side) < 0.0 { -n } else { n };
                roughness::surface_texture(foot, up, process.process(), &req, *all_around, style)
            }
            AnnotKind::AxisLine { a, b } => match (line_of(a), line_of(b)) {
                (Some(a), Some(b)) => ann::axis_line(a, b, style),
                _ => Vec::new(),
            },
            AnnotKind::CenterLine { circle } => match circle_of(circle) {
                Some((c, r)) => ann::centre_mark(c, r, 0.0, style),
                None => Vec::new(),
            },
            // What it says is on the sheet around it: `sheet_strokes`.
            AnnotKind::GeneralRoughness { .. } => Vec::new(),
            AnnotKind::HoleRing { holes } => {
                let holes: Vec<_> = holes.iter().filter_map(circle_of).collect();
                ring_strokes(&holes, style)
            }
            AnnotKind::AreaFill {
                points,
                pattern,
                holes,
            } => vec![Stroke {
                prim: Prim::Area {
                    loops: std::iter::once(points)
                        .chain(holes)
                        .map(|l| l.iter().map(|p| v2(*p)).collect())
                        .collect(),
                    pattern: pattern.map(|[a, s]| (a.to_radians(), s)),
                },
                pen,
            }],
            AnnotKind::Line { a, b } => vec![stroke(Prim::Line {
                a: v2(*a),
                b: v2(*b),
            })],
            AnnotKind::Circle { center, radius } => vec![stroke(Prim::Circle {
                center: v2(*center),
                radius: *radius,
            })],
            AnnotKind::Arc {
                center,
                radius,
                start,
                end,
            } => vec![stroke(Prim::Arc {
                center: v2(*center),
                radius: *radius,
                start: *start,
                end: *end,
            })],
        }
    }
}

/// The ring through `holes` (centre, radius) and the stroke across it at each.
fn ring_strokes(holes: &[(DVec2, f64)], style: &Style) -> Vec<Stroke> {
    let centres: Vec<DVec2> = holes.iter().map(|h| h.0).collect();
    let Some(ring) = hole_ring::fit(&centres) else {
        return Vec::new();
    };
    let circle = Prim::Circle {
        center: ring.center,
        radius: ring.radius,
    };
    let chain = |prim| Stroke {
        prim,
        pen: style.chain,
    };
    let across = holes.iter().map(|(c, r)| {
        let out = unit(*c - ring.center) * (r + style.axis_overshoot);
        chain(Prim::Line {
            a: *c - out,
            b: *c + out,
        })
    });
    std::iter::once(chain(circle)).chain(across).collect()
}

/// The centres of the holes of view `v` that stand on a ring drawn in it:
/// these have no cross of their own.
pub fn ring_centres(v: &View) -> Vec<DVec2> {
    let rings = v.annotations.iter().filter_map(|a| match &a.kind {
        AnnotKind::HoleRing { holes } => Some(holes),
        _ => None,
    });
    let circles = rings.flatten().filter_map(circle_of);
    circles.map(|(c, _)| c).collect()
}

/// Looks the edges of view `v`'s annotations up again (after a
/// projection).
pub fn refresh(v: &mut View) {
    let cache = &v.cache;
    for a in &mut v.annotations {
        a.resolve(cache);
    }
}

/// Takes the values the texts of view `v` link to again from `values`
/// (the view's 3D as it is now). A name the 3D no longer has keeps its
/// last value. True when a text changed.
pub fn refresh_links(v: &mut View, values: &BTreeMap<String, String>) -> bool {
    let mut changed = false;
    for a in &mut v.annotations {
        if let AnnotKind::Text { text, links, .. } = &mut a.kind {
            let mut next = BTreeMap::new();
            for name in link_names(text) {
                if let Some(value) = values.get(&name).or_else(|| links.get(&name)) {
                    next.insert(name, value.clone());
                }
            }
            if next != *links {
                *links = next;
                changed = true;
            }
        }
    }
    changed
}

/// How many of view `v`'s annotations are lost.
pub fn lost_count(v: &View) -> usize {
    v.annotations.iter().filter(|a| a.lost).count()
}

fn placed(strokes: Vec<Stroke>, scale: f64, at: DVec2) -> Vec<Stroke> {
    strokes
        .into_iter()
        .map(|st| Stroke {
            prim: st.prim.placed(scale, at),
            pen: st.pen,
        })
        .collect()
}

/// The sheet strokes of annotation `a` of view `v`. What it draws on the
/// view (lines, areas) is broken as the view is; its symbols and texts move
/// whole.
pub fn view_strokes(v: &View, a: &Annotation) -> Vec<Stroke> {
    let (style, fold) = (v.note_style(), v.fold());
    let origin = v.model_origin();
    if fold.is_flat() {
        return placed(a.plane_strokes_from(&style, origin), v.scale, v.position());
    }
    if a.is_geometry() {
        let strokes = a.plane_strokes_from(&style, origin);
        let broken = strokes.iter().flat_map(|s| {
            let pieces = fold.pieces(&s.prim).into_iter();
            pieces.map(|prim| Stroke { prim, pen: s.pen })
        });
        return placed(broken.collect(), v.scale, v.position());
    }
    let (moved, by) = a.on_paper(&fold);
    placed(
        moved.plane_strokes_from(&style, origin + by),
        v.scale,
        v.position(),
    )
}

/// The strokes of annotation `a` of `sheet` itself.
pub fn sheet_strokes(sheet: &DrawingSheet, a: &Annotation) -> Vec<Stroke> {
    let style = sheet.style();
    match &a.kind {
        AnnotKind::GeneralRoughness { process, a: value } => {
            crate::surface_signs::strokes(sheet, a.at(), *process, value, &style)
        }
        // A text of the sheet can say the notes of its block.
        AnnotKind::Text { text, .. } if text.contains('<') => {
            let mut said = a.clone();
            if let AnnotKind::Text { links, .. } = &mut said.kind {
                for (name, note) in sheet.all_notes() {
                    links.entry(name).or_insert(note);
                }
            }
            said.plane_strokes(&style)
        }
        _ => a.plane_strokes(&style),
    }
}

// ---- Tables ----------------------------------------------------------------------------

/// What a table holds.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum TableContent {
    /// Texts typed in, row by row; the first row is a header when
    /// `header` is set.
    Cells {
        rows: Vec<Vec<String>>,
        #[serde(default, skip_serializing_if = "is_false")]
        header: bool,
        /// Where the file is the rows follow: Update takes them again.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        file: Option<String>,
        /// Its columns, and whether it has formulas.
        #[serde(default, skip_serializing_if = "CellsLook::is_plain")]
        look: CellsLook,
    },
    /// The bill of material of the product view `view` shows, its rows as
    /// last taken from the product.
    Bom {
        view: ItemId,
        rows: Vec<BomRow>,
        /// The recapitulation: every part at every level of the product, with
        /// its total quantity, as last taken; absent: not shown.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        recap: Option<Vec<BomRow>>,
        /// Titles of the columns the user added after the standard ones.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        columns: Vec<String>,
        /// The user columns' texts, by part number, so they stay with their
        /// part when the rows change.
        #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
        cells: BTreeMap<String, Vec<String>>,
        /// Its columns, levels, order and pieces.
        #[serde(default, skip_serializing_if = "BomLook::is_plain")]
        look: BomLook,
    },
    /// A hole table (Hole Table): the holes view `view` shows end on,
    /// their position from `origin` (the view's plane, mm) and their diameter,
    /// as last found; each hole is tagged in the view with its row's label.
    Holes {
        view: ItemId,
        origin: [f64; 2],
        rows: Vec<HoleRow>,
        /// What it lists of each, and whether it lists each.
        #[serde(default, skip_serializing_if = "HoleTableLook::is_default")]
        look: HoleTableLook,
    },
    /// The coordinates of vertices of view `view`, measured from `origin`
    /// (the view's plane, mm), each tagged in the view.
    Points {
        view: ItemId,
        origin: [f64; 2],
        rows: Vec<PointRow>,
    },
    /// The bends of an unfolded view, each numbered in it.
    Bends { view: ItemId, rows: Vec<BendRow> },
}

impl TableContent {
    /// A table of `rows` that follows no file; one with a formula in it is
    /// worked out.
    pub fn plain(rows: Vec<Vec<String>>, header: bool) -> TableContent {
        TableContent::Cells {
            look: CellsLook {
                formulas: crate::cell_formulas::any(&rows),
                ..CellsLook::default()
            },
            rows,
            header,
            file: None,
        }
    }

    /// The view a bill of material or hole table is made from.
    pub fn view(&self) -> Option<ItemId> {
        match self {
            TableContent::Bom { view, .. }
            | TableContent::Holes { view, .. }
            | TableContent::Points { view, .. }
            | TableContent::Bends { view, .. } => Some(*view),
            TableContent::Cells { .. } => None,
        }
    }
}

/// One row of a hole table.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct HoleRow {
    /// "A1", "A2", ...: the letter per diameter, the number per hole.
    pub label: String,
    /// The hole's centre in the view's plane (mm of the model).
    pub center: [f64; 2],
    pub diameter: f64,
    /// Its data, in a table that lists them.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hole: Option<HoleSpec>,
}

/// The circles of view `v` that are holes seen end-on: whole circles
/// projected from a model edge that bounds a hole's wall (a cylinder
/// whose material is outside it) in `solids`, the view's source. Centre
/// and radius in the view's plane.
pub fn hole_circles(v: &View, solids: &[&kangal_kernel::brep::Solid]) -> Vec<(DVec2, f64)> {
    use kangal_kernel::brep::Surface;
    v.cache
        .edges
        .iter()
        .filter_map(|e| {
            let CachedPrim::Circle { center, radius } = e.prim else {
                return None;
            };
            let [solid, edge] = e.source?;
            let s = solids.get(solid)?;
            if edge >= s.edges.len() {
                return None;
            }
            let hole = s
                .edge_faces(edge)
                .into_iter()
                .any(|f| matches!(s.faces[f].surface, Surface::Cylinder(_)) && s.faces[f].reversed);
            hole.then_some((v2(center), radius))
        })
        .collect()
}

/// The column titles of a hole table.
pub const HOLE_COLUMNS: [&str; 4] = ["Hole", "X", "Y", "Diameter"];
/// The column titles of a recapitulation.
pub const RECAP_COLUMNS: [&str; 3] = ["Part Number", "Total Quantity", "Type"];
/// The space between a bill of material and its recapitulation (mm).
pub const RECAP_GAP: f64 = 5.0;

/// The holes seen end-on among `circles` (centre and radius in a view's
/// plane), one row per centre (concentric circles of a counterbore are one
/// hole of the smallest diameter), ordered by diameter, then left to
/// right and top to bottom, labelled with a letter per diameter.
pub fn hole_rows(circles: &[(DVec2, f64)]) -> Vec<HoleRow> {
    let tol = 1e-6 * (1.0 + circles.iter().map(|c| c.0.length()).fold(0.0, f64::max));
    let mut holes: Vec<(DVec2, f64)> = Vec::new();
    for &(c, r) in circles {
        match holes.iter_mut().find(|h| h.0.distance(c) <= tol) {
            Some(h) => h.1 = h.1.min(r),
            None => holes.push((c, r)),
        }
    }
    let round = |v: f64| (v * 1e4).round();
    holes.sort_by(|a, b| {
        round(a.1)
            .total_cmp(&round(b.1))
            .then(round(a.0.x).total_cmp(&round(b.0.x)))
            .then(round(b.0.y).total_cmp(&round(a.0.y)))
    });
    let mut out = Vec::new();
    let mut letter = 0u8;
    let mut number = 0;
    let mut last: Option<f64> = None;
    for (c, r) in holes {
        if last.is_some_and(|l| round(l) != round(r)) {
            letter += 1;
            number = 0;
        }
        last = Some(r);
        number += 1;
        let l = (b'A' + letter.min(25)) as char;
        out.push(HoleRow {
            label: format!("{l}{number}"),
            center: c.to_array(),
            diameter: 2.0 * r,
            hole: None,
        });
    }
    out
}

/// A table on a sheet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SheetTable {
    pub id: ItemId,
    pub content: TableContent,
    /// Sheet mm: the upper left corner of a table of cells, the lower left
    /// corner of a bill of material (it grows upwards from its header, as
    /// a parts list standing on the title block, unless its look says down:
    /// then the upper left one).
    pub at: [f64; 2],
}

impl SheetTable {
    pub fn at(&self) -> DVec2 {
        v2(self.at)
    }

    pub fn label(&self) -> String {
        match &self.content {
            TableContent::Cells { .. } => "Table".into(),
            TableContent::Bom { .. } => "Bill of Material".into(),
            TableContent::Holes { .. } => "Hole Table".into(),
            TableContent::Points { .. } => "Point Table".into(),
            TableContent::Bends { .. } => "Table of Bends".into(),
        }
    }

    /// The tables drawn, each with its origin from `at`: one, or a bill of
    /// material with its recapitulation on top. Lengths are written in the
    /// `units` of the drawing, texts with the `style` of the sheet.
    pub fn tables(&self, units: Option<UnitSystem>, style: &Style) -> Vec<(DVec2, Table)> {
        let main = self.table(units);
        let TableContent::Bom { recap, look, .. } = &self.content else {
            return vec![(DVec2::ZERO, main)];
        };
        let growth = main.growth;
        let mut out = drawing_bom::pieces(main, look.split, style);
        if let Some(recap) = recap {
            let mut rows = vec![RECAP_COLUMNS.iter().map(|s| s.to_string()).collect()];
            for r in recap {
                rows.push(vec![
                    r.part_number.clone(),
                    r.quantity.to_string(),
                    if r.product { "Assembly" } else { "Part" }.into(),
                ]);
            }
            // Beyond the last row of the first piece, the longest.
            let h = out[0].1.size(style).y;
            let y = match growth {
                Growth::Up => h + RECAP_GAP,
                Growth::Down => -h - RECAP_GAP,
            };
            out.push((
                DVec2::new(0.0, y),
                Table {
                    widths: vec![None, Some(28.0), Some(20.0)],
                    align: vec![Align::Left, Align::Center, Align::Left],
                    rows,
                    header: true,
                    row_height: 0.0,
                    growth,
                },
            ));
        }
        out
    }

    /// The table as `drafting_symbols` draws it (a bill of material
    /// without its recapitulation: [`SheetTable::tables`]).
    pub fn table(&self, units: Option<UnitSystem>) -> Table {
        let style = Style::default().written_in(units);
        match &self.content {
            TableContent::Cells {
                rows, header, look, ..
            } => look.table(rows, *header),
            TableContent::Points { origin, rows, .. } => {
                drawing_points::table(v2(*origin), rows, &style)
            }
            TableContent::Bends { rows, .. } => crate::bend_rows::table(rows, &style),
            TableContent::Holes {
                origin, rows, look, ..
            } if !look.is_default() => {
                crate::drawing_hole::table_of(*look, v2(*origin), rows, &style)
            }
            TableContent::Holes { origin, rows, .. } => {
                let mut out = vec![HOLE_COLUMNS.iter().map(|s| s.to_string()).collect()];
                for r in rows {
                    let c = v2(r.center) - v2(*origin);
                    out.push(vec![
                        r.label.clone(),
                        style.length(c.x),
                        style.length(c.y),
                        format!("Ø{}", style.length(r.diameter)),
                    ]);
                }
                Table {
                    widths: vec![Some(15.0), Some(20.0), Some(20.0), Some(22.0)],
                    align: vec![Align::Center, Align::Right, Align::Right, Align::Center],
                    rows: out,
                    header: true,
                    row_height: 0.0,
                    growth: Growth::Down,
                }
            }
            TableContent::Bom {
                rows,
                columns,
                cells,
                look,
                ..
            } => drawing_bom::table(rows, look, columns, cells),
        }
    }

    pub fn strokes(&self, units: Option<UnitSystem>, style: &Style) -> Vec<Stroke> {
        self.tables(units, style)
            .into_iter()
            .flat_map(|(o, t)| t.strokes(self.at() + o, style))
            .collect()
    }

    /// Its box on a sheet with `style`.
    pub fn rect(&self, style: &Style) -> (DVec2, DVec2) {
        let mut lo = DVec2::splat(f64::INFINITY);
        let mut hi = DVec2::splat(f64::NEG_INFINITY);
        // The columns of lengths have a width of their own.
        for (o, t) in self.tables(None, style) {
            let size = t.size(style);
            let at = self.at() + o;
            let (a, b) = match t.growth {
                Growth::Down => (at - DVec2::new(0.0, size.y), at + DVec2::new(size.x, 0.0)),
                Growth::Up => (at, at + size),
            };
            lo = lo.min(a);
            hi = hi.max(b);
        }
        (lo, hi)
    }

    /// The tags a hole or point table puts in its view (sheet mm, `v` its
    /// view): each label beside its hole, up and right of the circle.
    pub fn tag_strokes(&self, v: &View) -> Vec<Stroke> {
        if let TableContent::Points { rows, .. } = &self.content {
            return drawing_points::tags(v, rows);
        }
        if let TableContent::Bends { rows, .. } = &self.content {
            return crate::bend_rows::tags(v, rows);
        }
        let TableContent::Holes { rows, .. } = &self.content else {
            return Vec::new();
        };
        let style = crate::drawing_style::notes(v.drawn.as_ref());
        let pen = style.thin;
        rows.iter()
            .map(|r| {
                let c = v.to_sheet(v2(r.center));
                let off =
                    DVec2::splat(r.diameter / 2.0 * v.scale * std::f64::consts::FRAC_1_SQRT_2)
                        + DVec2::splat(style.text_gap);
                crate::drafting_symbols::text(
                    c + off,
                    style.small_height(),
                    0.0,
                    kangal_kernel::draw2d::Anchor::BottomLeft,
                    &r.label,
                    pen,
                )
            })
            .collect()
    }
}

/// The table of cells that `text` describes: rows separated by `;` or a
/// line break, cells by `|`; padded to `rows` x `cols` with empty cells.
pub fn parse_cells(text: &str, rows: usize, cols: usize) -> Vec<Vec<String>> {
    let given: Vec<Vec<String>> = text
        .split([';', '\n'])
        .map(|r| r.split('|').map(|c| c.trim().to_owned()).collect())
        .collect();
    let cols = cols.max(given.iter().map(Vec::len).max().unwrap_or(0));
    let rows = rows.max(if text.trim().is_empty() {
        0
    } else {
        given.len()
    });
    (0..rows)
        .map(|r| {
            (0..cols)
                .map(|c| {
                    given
                        .get(r)
                        .and_then(|row| row.get(c))
                        .cloned()
                        .unwrap_or_default()
                })
                .collect()
        })
        .collect()
}

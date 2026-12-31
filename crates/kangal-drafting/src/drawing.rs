// SPDX-License-Identifier: AGPL-3.0-or-later
//! The drawing document (docs/design/drafting.md): sheets of ISO paper, each
//! with its views of part and product documents. Also the `.kdraw` file
//! (docs/format/kdraw.md).
//!
//! A drawing is held by a document like a product: its state
//! (`DocState::drawing`) is part of the undo history and of the "modified"
//! test, and the document's `FileMeta` is its identity.
//! It has no features. A view points to the document it shows by permanent
//! id, through the drawing's `documents` table (the product's [`Link`]),
//! whose `path` is relative to the drawing's file. Each view keeps what was
//! last projected (`ViewCache`), so a drawing opens and prints without its
//! 3D; the fingerprint of the source the cache was made from tells when the
//! 3D changed (the drawing is then out of date, and Update projects again:
//! `drawing_view.rs`).

use crate::drawing_shape::ViewShape;
use crate::drawing_style::DrawingStyle;
use crate::drawing_view_look::ViewLook;
use crate::drawing_words::DrawingWords;
use crate::sheet_lists::{Change, Common};
use crate::view_rules::EdgePen;
use glam::{DVec2, DVec3};
use kangal_base::flaw::Flaw;
use kangal_base::unit_system::UnitSystem;
use kangal_kernel::draw2d::{ClipRegion, Prim};
use kangal_kernel::hlr::{EdgeKind, ProjectedEdge, ViewFrame};
pub use kangal_sketch::link::{Link, LinkKind};
use kangal_sketch::refs::FeatureId;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};
use std::collections::BTreeMap;

/// The file format's name (the `format` member).
pub const FORMAT_NAME: &str = kangal_base::name::ending::DRAWING;
/// The file extension, without the dot.
pub const EXTENSION: &str = kangal_base::name::ending::DRAWING;
/// The media type of a drawing file.
pub const MEDIA_TYPE: &str = kangal_base::name::media_type!("drawing");
/// The uniform type identifier (Apple).
pub const UTI: &str = kangal_base::name::type_identifier!("drawing");
/// The name of the file type in dialogs.
pub const FILE_TYPE_NAME: &str = concat!(kangal_base::name::shown!(), " drawing");
/// Version of the `.kdraw` format written by this build.
pub const FORMAT_VERSION: u32 = 1;

/// The id of a sheet or a view, unique in its drawing, never reused.
pub type ItemId = u64;

/// The drafting standard (the New Drawing dialog): ISO only.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Standard {
    #[default]
    Iso,
}

/// ISO 216 paper formats, and the ASME Y14.1 ones.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Paper {
    /// 1189 x 841 mm: the default sheet style (A0 ISO).
    #[default]
    A0,
    A1,
    A2,
    A3,
    A4,
    /// 11 x 8.5 in.
    AnsiA,
    AnsiB,
    AnsiC,
    AnsiD,
    /// 44 x 34 in.
    AnsiE,
}

impl Paper {
    pub const ALL: [Paper; 10] = [
        Paper::A0,
        Paper::A1,
        Paper::A2,
        Paper::A3,
        Paper::A4,
        Paper::AnsiA,
        Paper::AnsiB,
        Paper::AnsiC,
        Paper::AnsiD,
        Paper::AnsiE,
    ];
    /// The i18n keys of [`Paper::ALL`], for dialog choices.
    pub const KEYS: &'static [&'static str] = &[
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
    ];

    /// `A0` ... `A4`, `A` ... `E`.
    pub fn name(self) -> &'static str {
        match self {
            Paper::A0 => "A0",
            Paper::A1 => "A1",
            Paper::A2 => "A2",
            Paper::A3 => "A3",
            Paper::A4 => "A4",
            Paper::AnsiA => "A",
            Paper::AnsiB => "B",
            Paper::AnsiC => "C",
            Paper::AnsiD => "D",
            Paper::AnsiE => "E",
        }
    }

    /// Width and height in landscape, mm.
    pub fn landscape(self) -> DVec2 {
        let (w, h) = match self {
            Paper::A0 => (1189.0, 841.0),
            Paper::A1 => (841.0, 594.0),
            Paper::A2 => (594.0, 420.0),
            Paper::A3 => (420.0, 297.0),
            Paper::A4 => (297.0, 210.0),
            Paper::AnsiA => (279.4, 215.9),
            Paper::AnsiB => (431.8, 279.4),
            Paper::AnsiC => (558.8, 431.8),
            Paper::AnsiD => (863.6, 558.8),
            Paper::AnsiE => (1117.6, 863.6),
        };
        DVec2::new(w, h)
    }

    /// The grid reference fields along the long and the short side
    /// (ISO 5457).
    pub fn grid(self) -> (usize, usize) {
        match self {
            Paper::A0 => (24, 16),
            Paper::A1 => (16, 12),
            Paper::A2 => (12, 8),
            Paper::A3 => (8, 6),
            Paper::A4 => (6, 4),
            _ => grid_of(self.landscape()),
        }
    }

    pub fn index(self) -> usize {
        Paper::ALL.iter().position(|p| *p == self).unwrap_or(0)
    }
}

/// The least and greatest side of a paper of another size, mm.
pub const MIN_PAPER: f64 = 50.0;
pub const MAX_PAPER: f64 = 5000.0;

/// The grid fields of a paper of another size: an even number, each about
/// 50 mm (ISO 5457).
pub fn grid_of(size: DVec2) -> (usize, usize) {
    let n = |v: f64| ((v / 100.0).round() as usize * 2).max(2);
    (n(size.x), n(size.y))
}

#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Orientation {
    #[default]
    Landscape,
    Portrait,
}

impl Orientation {
    pub const KEYS: &'static [&'static str] = &["drw_landscape", "drw_portrait"];
}

/// Where projection views go (ISO: first angle).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum Projection {
    /// A view goes on the side its eye looks towards: the view from the
    /// left is drawn on the right (the ISO default).
    #[default]
    FirstAngle,
    /// A view goes on the side of its eye (ANSI).
    ThirdAngle,
}

impl Projection {
    pub const KEYS: &'static [&'static str] = &["drw_first_angle", "drw_third_angle"];
}

/// The side a projection view looks from, seen from its parent.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum Direction {
    /// Seen from the left of the parent (drawn on its right, first angle).
    Left,
    Right,
    /// Seen from above the parent (drawn below it, first angle).
    Top,
    Bottom,
    /// Seen from behind.
    Rear,
}

impl Direction {
    pub const ALL: [Direction; 5] = [
        Direction::Left,
        Direction::Right,
        Direction::Top,
        Direction::Bottom,
        Direction::Rear,
    ];
    pub const KEYS: &'static [&'static str] = &[
        "drw_dir_left",
        "drw_dir_right",
        "drw_dir_top",
        "drw_dir_bottom",
        "drw_dir_rear",
    ];

    /// The view's name (as `Left view`).
    pub fn view_name(self) -> &'static str {
        match self {
            Direction::Left => "Left view",
            Direction::Right => "Right view",
            Direction::Top => "Top view",
            Direction::Bottom => "Bottom view",
            Direction::Rear => "Rear view",
        }
    }
}

/// What a view is and what it was made from.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum ViewKind {
    /// The first view: on a plane or planar face of the 3D.
    Front,
    /// Projected from `parent`, aligned with it.
    Projection {
        parent: ItemId,
        direction: Direction,
    },
    /// An isometric view, from `parent`'s axes when it has one, else from
    /// the model's.
    Isometric {
        #[serde(default, skip_serializing_if = "Option::is_none")]
        parent: Option<ItemId>,
    },
    /// Looking at `parent` perpendicular to a line in it at `angle`
    /// (degrees from the parent's x axis).
    Auxiliary {
        parent: ItemId,
        angle: f64,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        flip: bool,
        /// The line of the parent it is square to: the angle follows it.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        edge: Option<crate::drawing_dim::GeomRef>,
    },
    /// A section along the cut line `from` - `to` in `parent`'s view plane (mm
    /// of the model), looking perpendicular to it; `flip` looks the other way.
    /// `steps` are the ends of further cuts parallel to the first, each through
    /// its end and starting where the one before ends. `aligned`: the further
    /// cuts go on from end to end in any direction, each shown turned into the
    /// plane of the first.
    Section {
        parent: ItemId,
        from: [f64; 2],
        to: [f64; 2],
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        flip: bool,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        steps: Vec<[f64; 2]>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        aligned: bool,
        /// The hole centres the cut line goes through and follows.
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        pins: Vec<crate::drawing_cut::CutPin>,
    },
    /// The part of `parent` inside the circle (`center`, `radius` in the
    /// parent's view plane, mm of the model), at the view's own scale; with
    /// `half`, inside the rectangle of those half sizes about the centre; with
    /// `outline`, inside that closed outline, the centre being the middle of
    /// its box.
    Detail {
        parent: ItemId,
        center: [f64; 2],
        radius: f64,
        #[serde(default, skip_serializing_if = "Option::is_none")]
        half: Option<[f64; 2]>,
        #[serde(default, skip_serializing_if = "Vec::is_empty")]
        outline: Vec<[f64; 2]>,
        /// The circle or arc of the parent its centre follows.
        #[serde(default, skip_serializing_if = "Option::is_none")]
        pin: Option<crate::drawing_dim::GeomRef>,
    },
}

impl ViewKind {
    /// What a detail shows of its parent: its centre, the half sizes of the
    /// box around it and the region itself.
    pub fn detail(&self) -> Option<(DVec2, DVec2, ClipRegion)> {
        let ViewKind::Detail {
            center,
            radius,
            half,
            outline,
            ..
        } = self
        else {
            return None;
        };
        let c = DVec2::from_array(*center);
        if !outline.is_empty() {
            let points: Vec<DVec2> = outline.iter().map(|p| DVec2::from_array(*p)).collect();
            let half = points
                .iter()
                .fold(DVec2::ZERO, |h, p| h.max((*p - c).abs()));
            return Some((c, half, ClipRegion::Polygon(points)));
        }
        Some(match half {
            Some(h) => {
                let h = DVec2::from_array(*h);
                let corner = |x: f64, y: f64| c + h * DVec2::new(x, y);
                let corners = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)];
                let poly = corners.map(|(x, y)| corner(x, y)).to_vec();
                (c, h, ClipRegion::Polygon(poly))
            }
            None => {
                let region = ClipRegion::Circle {
                    center: c,
                    radius: *radius,
                };
                (c, DVec2::splat(*radius), region)
            }
        })
    }

    /// The view this one is made from.
    pub fn parent(&self) -> Option<ItemId> {
        match self {
            ViewKind::Front => None,
            ViewKind::Isometric { parent } => *parent,
            ViewKind::Projection { parent, .. }
            | ViewKind::Auxiliary { parent, .. }
            | ViewKind::Section { parent, .. }
            | ViewKind::Detail { parent, .. } => Some(*parent),
        }
    }

    /// The key of the kind (`front`, `projection`, ...): tree icons, MCP.
    pub fn key(&self) -> &'static str {
        match self {
            ViewKind::Front => "front",
            ViewKind::Projection { .. } => "projection",
            ViewKind::Isometric { .. } => "isometric",
            ViewKind::Auxiliary { .. } => "auxiliary",
            ViewKind::Section { .. } => "section",
            ViewKind::Detail { .. } => "detail",
        }
    }
}

/// A view frame as the file holds it.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct Frame {
    pub origin: [f64; 3],
    pub x: [f64; 3],
    pub y: [f64; 3],
}

impl Frame {
    pub fn of(f: &ViewFrame) -> Frame {
        Frame {
            origin: f.origin.to_array(),
            x: f.x.to_array(),
            y: f.y.to_array(),
        }
    }

    pub fn view_frame(&self) -> ViewFrame {
        ViewFrame {
            origin: DVec3::from_array(self.origin),
            x: DVec3::from_array(self.x),
            y: DVec3::from_array(self.y),
        }
    }

    /// Are the axes unit length and square to each other?
    pub fn is_orthonormal(&self) -> bool {
        let f = self.view_frame();
        let ok = |v: f64, want: f64| (v - want).abs() < 1e-6;
        f.origin.is_finite()
            && ok(f.x.length(), 1.0)
            && ok(f.y.length(), 1.0)
            && ok(f.x.dot(f.y), 0.0)
    }
}

/// How a projected piece is stored.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum CachedPrim {
    Line {
        a: [f64; 2],
        b: [f64; 2],
    },
    Arc {
        center: [f64; 2],
        radius: f64,
        start: f64,
        end: f64,
    },
    Circle {
        center: [f64; 2],
        radius: f64,
    },
    Polyline {
        points: Vec<[f64; 2]>,
        #[serde(default, skip_serializing_if = "std::ops::Not::not")]
        closed: bool,
    },
}

impl CachedPrim {
    /// The stored form of `p`; `None` for text and areas (no view edge is
    /// one).
    pub fn of(p: &Prim) -> Option<CachedPrim> {
        let a = |v: DVec2| v.to_array();
        Some(match p {
            Prim::Line { a: p0, b } => CachedPrim::Line {
                a: a(*p0),
                b: a(*b),
            },
            Prim::Arc {
                center,
                radius,
                start,
                end,
            } => CachedPrim::Arc {
                center: a(*center),
                radius: *radius,
                start: *start,
                end: *end,
            },
            Prim::Circle { center, radius } => CachedPrim::Circle {
                center: a(*center),
                radius: *radius,
            },
            Prim::Polyline { points, closed } => CachedPrim::Polyline {
                points: points.iter().map(|v| a(*v)).collect(),
                closed: *closed,
            },
            Prim::Text { .. } | Prim::Area { .. } => return None,
        })
    }

    pub fn prim(&self) -> Prim {
        let v = |p: [f64; 2]| DVec2::from_array(p);
        match self {
            CachedPrim::Line { a, b } => Prim::Line { a: v(*a), b: v(*b) },
            CachedPrim::Arc {
                center,
                radius,
                start,
                end,
            } => Prim::Arc {
                center: v(*center),
                radius: *radius,
                start: *start,
                end: *end,
            },
            CachedPrim::Circle { center, radius } => Prim::Circle {
                center: v(*center),
                radius: *radius,
            },
            CachedPrim::Polyline { points, closed } => Prim::Polyline {
                points: points.iter().map(|p| v(*p)).collect(),
                closed: *closed,
            },
        }
    }
}

/// What a stored edge comes from (`hlr::EdgeKind`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CachedKind {
    #[default]
    Sharp,
    Smooth,
    Silhouette,
}

impl CachedKind {
    pub fn of(k: EdgeKind) -> CachedKind {
        match k {
            EdgeKind::Sharp => CachedKind::Sharp,
            EdgeKind::Smooth => CachedKind::Smooth,
            EdgeKind::Silhouette => CachedKind::Silhouette,
        }
    }
}

fn is_true(b: &bool) -> bool {
    *b
}

fn yes() -> bool {
    true
}

/// One projected piece of a view, in its view plane (mm of the model).
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CachedEdge {
    pub prim: CachedPrim,
    #[serde(default = "yes", skip_serializing_if = "is_true")]
    pub visible: bool,
    #[serde(default, skip_serializing_if = "is_sharp")]
    pub kind: CachedKind,
    /// The solid and B-rep edge it is the projection of
    /// (`hlr::ProjectedEdge::source`): what dimensions refer to. A silhouette's
    /// names its face (`hlr::silhouette_of`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<[usize; 2]>,
    /// The line it is drawn with when it is not that of its kind.
    #[serde(default, skip_serializing_if = "EdgePen::is_own")]
    pub pen: EdgePen,
}

/// The first number of the source of a cosmetic thread's line in
/// `ViewCache::threads`: `[THREAD_SOURCE, thread * THREAD_LINES
/// + k]`, the `k`th line the view drew of thread `thread` of its source.
/// What a thread dimension refers to.
pub const THREAD_SOURCE: usize = 1 << 30;
/// How many lines of one thread are told apart.
pub const THREAD_LINES: usize = 16;

fn is_sharp(k: &CachedKind) -> bool {
    *k == CachedKind::Sharp
}

impl CachedEdge {
    pub fn of(e: &ProjectedEdge) -> Option<CachedEdge> {
        Some(CachedEdge {
            prim: CachedPrim::of(&e.prim)?,
            visible: e.visible,
            kind: CachedKind::of(e.kind),
            source: e.source.map(|(s, e)| [s, e]),
            pen: EdgePen::Own,
        })
    }
}

/// What a view last projected, and from what.
#[derive(Clone, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct ViewCache {
    /// The fingerprint of the source document the edges were made from
    /// ([`fingerprint`]); `None` while the view was never projected.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub fingerprint: Option<String>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub edges: Vec<CachedEdge>,
    /// The cut faces of a section, to be hatched: loops (outer first, then
    /// holes) in the view plane.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hatch: Vec<Vec<Vec<[f64; 2]>>>,
    /// The part each of `hatch` is cut from: its row in the source's bill of
    /// material, or the solid's place. Absent: one part.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hatch_parts: Vec<usize>,
    /// Which hatching each of `hatch` has among those of the parts it touches
    /// (`hatch_looks::look`). Absent: by its row.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hatch_looks: Vec<usize>,
    /// The direction of the hatching of each of `hatch`, degrees, where that
    /// depends on the plane of the cut (`ViewLook::corner`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub hatch_tilts: Vec<f64>,
    /// Axis lines and centre marks (`View::axes`, `View::center_marks`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub marks: Vec<CachedMark>,
    /// The break lines round what is cut open (`ViewShape::openings`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub borders: Vec<CachedPrim>,
    /// The thin lines of cosmetic threads (`View::threads`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub threads: Vec<CachedEdge>,
    /// How each solid of the source is moved in the scene the view shows, by
    /// its number. Absent: none is.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub moved: Vec<CachedMove>,
}

/// How a view shows a part elsewhere than it is.
#[derive(Clone, Copy, Debug, PartialEq, Default, Serialize, Deserialize)]
pub struct CachedMove {
    /// In the view plane, mm.
    pub shift: [f64; 2],
    /// Parts turned alike have one number; 0: not turned.
    pub turned: usize,
}

/// What an axis mark is (`hlr::MarkKind`).
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum CachedMarkKind {
    /// The axis of a cylinder or cone seen side-on: one line.
    Axis,
    /// The centre of a circle seen face-on: two crossing lines.
    Center,
    /// The middle line of a bend, in a view of the flat pattern.
    Bend,
}

/// What is bent at a bend line of a flat pattern.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct BendNote {
    /// Towards the eye.
    pub up: bool,
    /// Degrees.
    pub angle: f64,
    /// The inner radius, mm.
    pub radius: f64,
}

impl BendNote {
    /// `UP 90\u{b0} R2`.
    pub fn text(&self) -> String {
        let number = |v: f64| {
            let s = format!("{v:.2}");
            s.trim_end_matches('0').trim_end_matches('.').to_owned()
        };
        format!(
            "{} {}\u{b0} R{}",
            if self.up { "UP" } else { "DOWN" },
            number(self.angle),
            number(self.radius)
        )
    }
}

/// An axis line or a centre mark of a view, in its view plane.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CachedMark {
    pub kind: CachedMarkKind,
    pub lines: Vec<CachedPrim>,
    /// The circle's centre, or the middle of the axis.
    pub center: [f64; 2],
    /// The radius of the circle or of the face.
    pub radius: f64,
    /// What is bent there (`CachedMarkKind::Bend`).
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub bend: Option<BendNote>,
}

impl CachedMark {
    pub fn of(m: &kangal_kernel::hlr::AxisMark) -> CachedMark {
        CachedMark {
            kind: match m.kind {
                kangal_kernel::hlr::MarkKind::Axis => CachedMarkKind::Axis,
                kangal_kernel::hlr::MarkKind::Center => CachedMarkKind::Center,
            },
            lines: m.lines.iter().filter_map(CachedPrim::of).collect(),
            center: m.center.to_array(),
            radius: m.radius,
            bend: None,
        }
    }
}

impl ViewCache {
    pub fn is_empty(&self) -> bool {
        *self == ViewCache::default()
    }
}

/// A view on a sheet.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct View {
    pub id: ItemId,
    /// Its name in the tree and its label: `Front view`, `Section view A-A`.
    pub name: String,
    pub kind: ViewKind,
    /// The id of the document it shows (a link of `Drawing::documents`);
    /// `None` for a view of nothing.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub source: Option<String>,
    pub frame: Frame,
    /// Paper mm per model mm.
    pub scale: f64,
    /// Where the frame's origin is on the sheet, mm from its lower left
    /// corner.
    pub position: [f64; 2],
    /// The callout letter of a section, detail or auxiliary view (`A`).
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub ident: String,
    /// Hidden edges are drawn (dashed). Default: not.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub hidden_lines: bool,
    /// Axis lines of cylinders and cones seen side-on are drawn (Generate
    /// Axis). Default: not.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub axes: bool,
    /// Centre marks of circles seen face-on are drawn (Generate Center
    /// Lines). Default: not.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub center_marks: bool,
    /// Cosmetic threads are drawn (Generate Threads). Default: not.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub threads: bool,
    /// What else it shows (`drawing_view_look.rs`).
    #[serde(default, skip_serializing_if = "ViewLook::is_default")]
    pub look: ViewLook,
    /// What part of its model it shows (`drawing_shape.rs`).
    #[serde(default, skip_serializing_if = "ViewShape::is_default")]
    pub shape: ViewShape,
    #[serde(default, skip_serializing_if = "ViewCache::is_empty")]
    pub cache: ViewCache,
    /// Its dimensions (`drawing_dim.rs`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub dimensions: Vec<crate::drawing_dim::Dimension>,
    /// Its geometrical tolerances and datum features.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub gdt: Vec<crate::drawing_dim::GdtNote>,
    /// Its texts, balloons, symbols and 2D geometry (`drawing_annot.rs`).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub annotations: Vec<crate::drawing_annot::Annotation>,
    /// The units its lengths are written in: those of the drawing
    /// (`Drawing::write_in`), which the file keeps once.
    #[serde(skip)]
    pub units: Option<UnitSystem>,
    /// What it is drawn with: the style of the drawing (`Drawing::dress`).
    #[serde(skip)]
    pub drawn: Option<DrawingStyle>,
    /// How its dimensions are written: the words of the drawing
    /// (`Drawing::dress`).
    #[serde(skip)]
    pub house: DrawingWords,
    #[serde(flatten, default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

impl View {
    /// How its dimensions and tolerances are drawn, in its plane.
    pub fn style(&self) -> crate::drafting_symbols::Style {
        self.words().shrunk(self.shrink())
    }

    /// How its notes, balloons and symbols are drawn, in its plane.
    pub fn note_style(&self) -> crate::drafting_symbols::Style {
        let paper = crate::drawing_style::notes(self.drawn.as_ref());
        let paper = self.house.on(paper.written_in(self.units));
        paper.shrunk(self.shrink())
    }

    fn shrink(&self) -> f64 {
        1.0 / self.scale.max(1e-9)
    }

    /// The ids of its dimensions, notes and annotations.
    pub fn annotation_ids(&self) -> impl Iterator<Item = ItemId> + '_ {
        self.dimensions
            .iter()
            .map(|d| d.id)
            .chain(self.gdt.iter().map(|n| n.id))
            .chain(self.annotations.iter().map(|a| a.id))
    }

    pub fn position(&self) -> DVec2 {
        DVec2::from_array(self.position)
    }

    /// The view's origin: the model's origin seen in the
    /// view plane. The plane's own origin is the middle of the part (the
    /// view is centred on it); coordinate dimensions and hole tables
    /// measure from this point.
    pub fn model_origin(&self) -> DVec2 {
        self.frame.view_frame().to_plane(DVec3::ZERO)
    }

    /// A point of the view plane (model mm) on the sheet.
    pub fn to_sheet(&self, p: DVec2) -> DVec2 {
        self.position() + self.fold().to_paper(p) * self.scale
    }

    /// The point of the view plane (model mm) drawn at `p` on the sheet.
    pub fn from_sheet(&self, p: DVec2) -> DVec2 {
        self.fold().from_paper((p - self.position()) / self.scale)
    }

    /// The label under the view: its name and its scale.
    pub fn label(&self) -> [String; 2] {
        [
            self.name.clone(),
            format!("Scale: {}", scale_text(self.scale)),
        ]
    }
}

fn one() -> f64 {
    1.0
}

/// One sheet of the drawing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct DrawingSheet {
    pub id: ItemId,
    /// `Sheet.1`.
    pub name: String,
    #[serde(default)]
    pub paper: Paper,
    #[serde(default)]
    pub orientation: Orientation,
    /// Width and height in landscape, mm, of a paper that is none of the
    /// formats; used in place of `paper`.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub custom: Option<[f64; 2]>,
    /// No frame, grid references and centring marks.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_frame: bool,
    /// No title block.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub no_title_block: bool,
    /// The title block, or frame and title block, read from a file that take
    /// the place of the built-in ones.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub template: Option<crate::drawing_template::SheetTemplate>,
    /// The scale new views get, and the one the title block shows.
    #[serde(default = "one")]
    pub scale: f64,
    #[serde(default)]
    pub projection: Projection,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub views: Vec<View>,
    /// 2D blocks on the sheet (Insert DXF).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub blocks: Vec<crate::drawing_block::Block>,
    /// Texts, balloons and 2D geometry of the sheet itself, sheet mm.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub annotations: Vec<crate::drawing_annot::Annotation>,
    /// Tables and bills of material.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub tables: Vec<crate::drawing_annot::SheetTable>,
    /// Notes of its title block that differ from the drawing's, by name
    /// (`sheet_lists.rs`).
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub notes: BTreeMap<String, String>,
    /// What it shares with the other sheets (`Drawing::dress`), which the
    /// file keeps once.
    #[serde(skip)]
    pub common: Common,
    #[serde(flatten, default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

impl DrawingSheet {
    /// The ids of its own annotations and tables.
    pub fn item_ids(&self) -> impl Iterator<Item = ItemId> + '_ {
        self.annotations
            .iter()
            .map(|a| a.id)
            .chain(self.tables.iter().map(|t| t.id))
    }

    pub fn new(id: ItemId, name: String) -> DrawingSheet {
        DrawingSheet {
            id,
            name,
            paper: Paper::default(),
            orientation: Orientation::default(),
            custom: None,
            no_frame: false,
            no_title_block: false,
            template: None,
            scale: 1.0,
            projection: Projection::default(),
            views: Vec::new(),
            blocks: Vec::new(),
            annotations: Vec::new(),
            tables: Vec::new(),
            notes: BTreeMap::new(),
            common: Common::default(),
            extra: Map::new(),
        }
    }

    /// The paper size in mm, as oriented.
    pub fn size(&self) -> DVec2 {
        let l = match self.custom {
            Some(size) => DVec2::from_array(size),
            None => self.paper.landscape(),
        };
        match self.orientation {
            Orientation::Landscape => l,
            Orientation::Portrait => DVec2::new(l.y, l.x),
        }
    }

    /// The grid fields along the long and the short side.
    pub fn grid(&self) -> (usize, usize) {
        match self.custom {
            Some(size) => grid_of(DVec2::from_array(size)),
            None => self.paper.grid(),
        }
    }

    /// The format as the title block names it: `A3`, `600 x 300`.
    pub fn paper_name(&self) -> String {
        match self.custom {
            Some([w, h]) => {
                let n = |v| crate::drafting_symbols::format_number(v, 0.1, '.');
                format!("{} x {}", n(w), n(h))
            }
            None => self.paper.name().to_owned(),
        }
    }

    pub fn view(&self, id: ItemId) -> Option<&View> {
        self.views.iter().find(|v| v.id == id)
    }

    pub fn view_mut(&mut self, id: ItemId) -> Option<&mut View> {
        self.views.iter_mut().find(|v| v.id == id)
    }
}

/// The drawing.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Drawing {
    #[serde(default)]
    pub standard: Standard,
    /// The id the next sheet or view gets.
    pub next_id: ItemId,
    /// The sheet views go on and the canvas shows.
    pub active_sheet: ItemId,
    pub sheets: Vec<DrawingSheet>,
    /// The documents the views show, each once.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub documents: Vec<Link>,
    /// Callout letters given out (sections, details, auxiliary views): the
    /// next one is the letter after this many.
    #[serde(default, skip_serializing_if = "is_zero")]
    pub callouts: u32,
    /// Line widths and letter heights of all sheets; absent: as they were
    /// before a drawing could have its own. After a change [`Drawing::dress`].
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub style: Option<DrawingStyle>,
    /// What holds for the whole drawing, by name: the notes of the title
    /// block. After a change [`Drawing::dress`].
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub sheet_notes: BTreeMap<String, String>,
    /// The list of changes, the oldest first. After a change
    /// [`Drawing::dress`].
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub changes: Vec<Change>,
    /// How the values of all views are written. After a change
    /// [`Drawing::dress`].
    #[serde(default, skip_serializing_if = "DrawingWords::is_default")]
    pub words: DrawingWords,
    /// Sizes the shop knows from elsewhere, so that the check does not ask for
    /// them.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub given: Vec<crate::drawing_check::Given>,
    #[serde(flatten, default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

fn is_zero(n: &u32) -> bool {
    *n == 0
}

impl Default for Drawing {
    fn default() -> Self {
        Self::new()
    }
}

impl Drawing {
    /// Every view writes its lengths in `units`.
    pub fn write_in(&mut self, units: Option<UnitSystem>) {
        let views = self.sheets.iter_mut().flat_map(|s| s.views.iter_mut());
        views.for_each(|v| v.units = units);
        self.dress();
    }

    /// Tells every sheet and view the style, words, notes and changes of the
    /// drawing.
    pub fn dress(&mut self) {
        let common = Common {
            style: self.style,
            notes: self.sheet_notes.clone(),
            changes: self.changes.clone(),
        };
        for s in &mut self.sheets {
            for v in &mut s.views {
                (v.drawn, v.house) = (common.style, self.words);
            }
            s.common = common.clone();
        }
    }

    /// A new drawing: one sheet, `Sheet.1`, A0 landscape, ISO.
    pub fn new() -> Drawing {
        Drawing {
            standard: Standard::Iso,
            next_id: 2,
            active_sheet: 1,
            sheets: vec![DrawingSheet::new(1, "Sheet.1".into())],
            documents: Vec::new(),
            callouts: 0,
            style: None,
            sheet_notes: BTreeMap::new(),
            changes: Vec::new(),
            words: DrawingWords::default(),
            given: Vec::new(),
            extra: Map::new(),
        }
    }

    pub fn take_id(&mut self) -> ItemId {
        let id = self.next_id;
        self.next_id += 1;
        id
    }

    /// Does the drawing hold note `id` (an annotation of a view or sheet, or
    /// a tolerance frame or datum)?
    pub fn has_note(&self, id: ItemId) -> bool {
        if let Some(v) = self.annotation_view(id) {
            return v.gdt.iter().any(|n| n.id == id) || v.annotations.iter().any(|a| a.id == id);
        }
        self.sheets
            .iter()
            .any(|s| s.annotations.iter().any(|a| a.id == id))
    }

    pub fn sheet(&self, id: ItemId) -> Option<&DrawingSheet> {
        self.sheets.iter().find(|s| s.id == id)
    }

    pub fn sheet_mut(&mut self, id: ItemId) -> Option<&mut DrawingSheet> {
        self.sheets.iter_mut().find(|s| s.id == id)
    }

    /// The active sheet (the first when the id is stale).
    pub fn active(&self) -> &DrawingSheet {
        self.sheet(self.active_sheet).unwrap_or(&self.sheets[0])
    }

    pub fn active_mut(&mut self) -> &mut DrawingSheet {
        let id = self.active().id;
        self.sheet_mut(id).expect("the active sheet exists")
    }

    /// The view `id` and the sheet it is on.
    pub fn view(&self, id: ItemId) -> Option<(&DrawingSheet, &View)> {
        self.sheets.iter().find_map(|s| s.view(id).map(|v| (s, v)))
    }

    pub fn view_mut(&mut self, id: ItemId) -> Option<&mut View> {
        self.sheets.iter_mut().find_map(|s| s.view_mut(id))
    }

    /// Every view of every sheet.
    /// The 2D block `id`, on whichever sheet it is.
    pub fn block(&self, id: ItemId) -> Option<&crate::drawing_block::Block> {
        self.sheets
            .iter()
            .find_map(|s| s.blocks.iter().find(|b| b.id == id))
    }

    /// The 2D block `id`, on whichever sheet it is.
    pub fn block_mut(&mut self, id: ItemId) -> Option<&mut crate::drawing_block::Block> {
        self.sheets
            .iter_mut()
            .find_map(|s| s.blocks.iter_mut().find(|b| b.id == id))
    }

    pub fn views(&self) -> impl Iterator<Item = &View> {
        self.sheets.iter().flat_map(|s| s.views.iter())
    }

    pub fn link(&self, id: &str) -> Option<&Link> {
        self.documents.iter().find(|l| l.id == id)
    }

    /// Puts `link` in the table (once) and returns its id.
    pub fn add_link(&mut self, link: Link) -> String {
        let id = link.id.clone();
        if self.link(&id).is_none() {
            self.documents.push(link);
        }
        id
    }

    /// The views of document `id` show the document of `link` instead; they
    /// keep what they are drawn with until they are updated.
    pub fn replace_link(&mut self, id: &str, link: Link) {
        self.source_views(id, Some(&link.id));
        self.documents.retain(|l| l.id != id && l.id != link.id);
        self.documents.push(link);
    }

    /// The views of document `id` keep what they show and forget where it
    /// came from: they are not updated any more.
    pub fn isolate_link(&mut self, id: &str) {
        self.source_views(id, None);
        self.documents.retain(|l| l.id != id);
    }

    fn source_views(&mut self, old: &str, new: Option<&str>) {
        let views = self.sheets.iter_mut().flat_map(|s| s.views.iter_mut());
        for v in views.filter(|v| v.source.as_deref() == Some(old)) {
            v.source = new.map(str::to_owned);
        }
    }

    /// Drops the links no view uses.
    pub fn prune_links(&mut self) {
        let used: Vec<String> = self.views().filter_map(|v| v.source.clone()).collect();
        self.documents.retain(|l| used.contains(&l.id));
    }

    /// The name the next sheet gets: `Sheet.n`, one above the highest in
    /// use.
    pub fn next_sheet_name(&self) -> String {
        let n = self
            .sheets
            .iter()
            .filter_map(|s| s.name.strip_prefix("Sheet.")?.parse::<u32>().ok())
            .max()
            .unwrap_or(0);
        format!("Sheet.{}", n + 1)
    }

    /// Adds a sheet like the active one (paper, orientation, scale,
    /// projection) and makes it active; returns its id.
    pub fn add_sheet(&mut self) -> ItemId {
        let id = self.take_id();
        let like = self.active().clone();
        let mut sheet = DrawingSheet::new(id, self.next_sheet_name());
        sheet.paper = like.paper;
        sheet.orientation = like.orientation;
        sheet.custom = like.custom;
        sheet.no_frame = like.no_frame;
        sheet.no_title_block = like.no_title_block;
        sheet.template = like.template;
        sheet.scale = like.scale;
        sheet.projection = like.projection;
        sheet.notes = like.notes;
        sheet.common = like.common;
        self.sheets.push(sheet);
        self.active_sheet = id;
        id
    }

    /// Takes sheet `id` out; the last one stays (false). The sheet before it
    /// becomes active when it was.
    pub fn remove_sheet(&mut self, id: ItemId) -> bool {
        if self.sheets.len() < 2 {
            return false;
        }
        let Some(i) = self.sheets.iter().position(|s| s.id == id) else {
            return false;
        };
        self.sheets.remove(i);
        // Views made from views of that sheet go with them.
        self.drop_orphans();
        if self.active_sheet == id {
            self.active_sheet = self.sheets[i.saturating_sub(1).min(self.sheets.len() - 1)].id;
        }
        self.prune_links();
        true
    }

    /// The view holding dimension or note `id`.
    pub fn annotation_view(&self, id: ItemId) -> Option<&View> {
        self.views().find(|v| v.annotation_ids().any(|a| a == id))
    }

    /// The view holding dimension or note `id`, to change.
    pub fn annotation_view_mut(&mut self, id: ItemId) -> Option<&mut View> {
        self.sheets
            .iter_mut()
            .flat_map(|s| s.views.iter_mut())
            .find(|v| v.annotation_ids().any(|a| a == id))
    }

    /// The sheet annotation `id`, to change.
    pub fn sheet_annotation_mut(
        &mut self,
        id: ItemId,
    ) -> Option<&mut crate::drawing_annot::Annotation> {
        self.sheets
            .iter_mut()
            .flat_map(|s| s.annotations.iter_mut())
            .find(|a| a.id == id)
    }

    /// The table `id`.
    pub fn table(&self, id: ItemId) -> Option<&crate::drawing_annot::SheetTable> {
        self.sheets
            .iter()
            .flat_map(|s| s.tables.iter())
            .find(|t| t.id == id)
    }

    /// The table `id`, to change.
    pub fn table_mut(&mut self, id: ItemId) -> Option<&mut crate::drawing_annot::SheetTable> {
        self.sheets
            .iter_mut()
            .flat_map(|s| s.tables.iter_mut())
            .find(|t| t.id == id)
    }

    /// Is `id` an annotation or table of a sheet itself?
    pub fn is_sheet_item(&self, id: ItemId) -> bool {
        self.sheets.iter().any(|s| s.item_ids().any(|i| i == id))
    }

    /// Takes the views, 2D blocks, dimensions and notes `ids` out, with
    /// the views made from them and the notes attached to a dimension that
    /// went; returns how many views went.
    pub fn remove_views(&mut self, ids: &[ItemId]) -> usize {
        let before = self.views().count();
        for s in &mut self.sheets {
            s.views.retain(|v| !ids.contains(&v.id));
            s.blocks.retain(|b| !ids.contains(&b.id));
            s.annotations.retain(|a| !ids.contains(&a.id));
            s.tables.retain(|t| !ids.contains(&t.id));
            for v in &mut s.views {
                v.annotations.retain(|a| !ids.contains(&a.id));
                v.dimensions.retain(|d| !ids.contains(&d.id));
                let dims: Vec<ItemId> = v.dimensions.iter().map(|d| d.id).collect();
                v.gdt.retain(|n| {
                    !ids.contains(&n.id)
                        && match n.attach {
                            crate::drawing_dim::Attach::Dimension(d) => dims.contains(&d),
                            _ => true,
                        }
                });
            }
        }
        self.drop_orphans();
        // A bill of material or hole table goes with its view.
        let views: Vec<ItemId> = self.views().map(|v| v.id).collect();
        for s in &mut self.sheets {
            s.tables
                .retain(|t| t.content.view().is_none_or(|view| views.contains(&view)));
        }
        self.prune_links();
        before - self.views().count()
    }

    /// Removes the views whose parent is gone, until none is left.
    fn drop_orphans(&mut self) {
        loop {
            let all: Vec<ItemId> = self.views().map(|v| v.id).collect();
            let mut changed = false;
            for s in &mut self.sheets {
                let n = s.views.len();
                s.views
                    .retain(|v| v.kind.parent().is_none_or(|p| all.contains(&p)));
                changed |= s.views.len() != n;
            }
            if !changed {
                return;
            }
        }
    }

    /// The next callout letter: `A`, `B`, ... `Z`, `AA`, ...
    pub fn take_letter(&mut self) -> String {
        self.callouts += 1;
        letter(self.callouts)
    }

    /// A view name not yet used on sheet `sheet`: `name`, else `name (2)`.
    pub fn free_view_name(&self, sheet: ItemId, name: &str) -> String {
        let taken = |n: &str| {
            self.sheet(sheet)
                .is_some_and(|s| s.views.iter().any(|v| v.name == n))
        };
        if !taken(name) {
            return name.to_owned();
        }
        (2..)
            .map(|k| format!("{name} ({k})"))
            .find(|n| !taken(n))
            .expect("some name is free")
    }

    /// Does it hold together? Ids once and below `next_id`, the active
    /// sheet present, every parent and source present, frames and scales
    /// valid. Returns the first problem.
    pub fn check(&self) -> Result<(), Flaw> {
        let problem = |key: &'static str, detail: String| Flaw { key, detail };
        if self.sheets.is_empty() {
            return Err(problem("chk_drawing_no_sheet", String::new()));
        }
        let mut seen: Vec<ItemId> = Vec::new();
        for s in &self.sheets {
            if seen.contains(&s.id) || s.id >= self.next_id {
                return Err(problem("chk_drawing_id", s.id.to_string()));
            }
            seen.push(s.id);
            if !(s.scale.is_finite() && s.scale > 0.0) {
                return Err(problem("chk_drawing_scale", s.name.clone()));
            }
            if self.style.is_some_and(|style| !style.is_valid()) {
                return Err(problem("chk_drawing_style", String::new()));
            }
            if let Some(size) = s.custom {
                if !size.iter().all(|v| (MIN_PAPER..=MAX_PAPER).contains(v)) {
                    return Err(problem("chk_drawing_paper", s.name.clone()));
                }
            }
            for v in &s.views {
                for id in std::iter::once(v.id).chain(v.annotation_ids()) {
                    if seen.contains(&id) || id >= self.next_id {
                        return Err(problem("chk_drawing_id", id.to_string()));
                    }
                    seen.push(id);
                }
                for n in &v.gdt {
                    if let crate::drawing_dim::Attach::Dimension(d) = n.attach {
                        if !v.dimensions.iter().any(|x| x.id == d) {
                            return Err(problem("chk_drawing_attach", n.id.to_string()));
                        }
                    }
                    if let crate::drawing_dim::NoteKind::Frame {
                        characteristic,
                        second,
                        ..
                    } = &n.kind
                    {
                        let known = |c: &str| crate::drawing_dim::characteristic_index(c).is_some();
                        let second = second.as_ref().is_none_or(|l| known(&l.characteristic));
                        if !known(characteristic) || !second {
                            return Err(problem("chk_drawing_attach", n.id.to_string()));
                        }
                    }
                }
            }
            for id in s.item_ids() {
                if seen.contains(&id) || id >= self.next_id {
                    return Err(problem("chk_drawing_id", id.to_string()));
                }
                seen.push(id);
            }
            for b in &s.blocks {
                if seen.contains(&b.id) || b.id >= self.next_id {
                    return Err(problem("chk_drawing_id", b.id.to_string()));
                }
                seen.push(b.id);
                if !(b.scale.is_finite() && b.scale > 0.0) {
                    return Err(problem("chk_drawing_scale", b.name.clone()));
                }
            }
        }
        if !self.words.is_valid() {
            return Err(problem("chk_drawing_scale", "words".into()));
        }
        if self.sheet(self.active_sheet).is_none() {
            return Err(problem("chk_drawing_active", self.active_sheet.to_string()));
        }
        let mut names: Vec<&str> = Vec::new();
        for s in &self.sheets {
            if names.contains(&s.name.as_str()) {
                return Err(problem("chk_drawing_sheet_name", s.name.clone()));
            }
            names.push(&s.name);
        }
        let views: Vec<ItemId> = self.views().map(|v| v.id).collect();
        for t in self.sheets.iter().flat_map(|s| s.tables.iter()) {
            if let Some(view) = t.content.view() {
                if !views.contains(&view) {
                    return Err(problem("chk_drawing_attach", t.id.to_string()));
                }
            }
        }
        for v in self.views() {
            if v.kind
                .parent()
                .is_some_and(|p| !views.contains(&p) || p == v.id)
            {
                return Err(problem("chk_drawing_parent", v.name.clone()));
            }
            if v.source.as_deref().is_some_and(|d| self.link(d).is_none()) {
                return Err(problem("chk_drawing_source", v.name.clone()));
            }
            if !v.frame.is_orthonormal() {
                return Err(problem("chk_drawing_frame", v.name.clone()));
            }
            if !(v.scale.is_finite() && v.scale > 0.0) {
                return Err(problem("chk_drawing_scale", v.name.clone()));
            }
            if !v.shape.is_valid() {
                return Err(problem("chk_drawing_detail", v.name.clone()));
            }
            if let ViewKind::Detail { radius, .. } = v.kind {
                if !(radius.is_finite() && radius > 0.0) {
                    return Err(problem("chk_drawing_detail", v.name.clone()));
                }
            }
        }
        let mut links: Vec<&str> = Vec::new();
        for l in &self.documents {
            if links.contains(&l.id.as_str()) {
                return Err(problem("chk_drawing_link", l.id.clone()));
            }
            links.push(&l.id);
        }
        Ok(())
    }
}

/// Callout letter `n` (1: `A`, 26: `Z`, 27: `AA`).
pub fn letter(mut n: u32) -> String {
    let mut out = Vec::new();
    while n > 0 {
        n -= 1;
        out.push(b'A' + (n % 26) as u8);
        n /= 26;
    }
    out.reverse();
    String::from_utf8(out).unwrap_or_default()
}

/// A scale as a drawing writes it: `1:1`, `2:1`, `1:2.5`.
pub fn scale_text(s: f64) -> String {
    let num = |v: f64| {
        let r = (v * 1000.0).round() / 1000.0;
        if (r - r.round()).abs() < 1e-9 {
            format!("{}", r.round() as i64)
        } else {
            format!("{r}")
        }
    };
    if s >= 1.0 {
        format!("{}:1", num(s))
    } else {
        format!("1:{}", num(1.0 / s))
    }
}

/// Reads a scale typed as `1:2`, `2:1` or `0.5`.
pub fn parse_scale(text: &str) -> Option<f64> {
    let t = text.trim();
    let s = match t.split_once(':') {
        Some((a, b)) => a.trim().parse::<f64>().ok()? / b.trim().parse::<f64>().ok()?,
        None => t.parse::<f64>().ok()?,
    };
    (s.is_finite() && s > 0.0).then_some(s)
}

/// A content fingerprint: FNV-1a 64 of `text`, in hex. Stable across
/// builds and platforms (it is stored in files).
pub fn fingerprint(text: &str) -> String {
    let mut h: u64 = 0xcbf2_9ce4_8422_2325;
    for b in text.as_bytes() {
        h ^= *b as u64;
        h = h.wrapping_mul(0x0100_0000_01b3);
    }
    format!("{h:016x}")
}

// ---- tree items --------------------------------------------------------------------------

/// What a selection holds for the drawing itself (the tree's top row).
pub fn root_item() -> FeatureId {
    kangal_sketch::refs::root_item()
}

/// What a selection holds for sheet or view `id`: the id itself (a drawing
/// has no features).
pub fn item(id: ItemId) -> FeatureId {
    FeatureId(id)
}

/// The bit of the id a Front View box holds for the plane picked in a 3D
/// window (`Sources::picked`).
const REFERENCE_BIT: u64 = 1 << 58;

/// What a Front View's Reference box holds for the plane or face picked in
/// a 3D window.
pub fn reference_item() -> FeatureId {
    FeatureId(REFERENCE_BIT)
}

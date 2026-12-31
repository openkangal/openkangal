// SPDX-License-Identifier: AGPL-3.0-or-later
//! Generate Dimensions (docs/design/drafting.md section 12): the dimensions of
//! a drawing made from the 3D dimensions of the part or product it shows.
//!
//! The design dimensions of a part (`design_dims` in kangal-model) are the
//! dimensional constraints of its sketches and the values of its features,
//! those of a product (`product_dims`) its constraints with a value, in the
//! space of the document. A view can show one when what it measures lies in the
//! view's plane: a length square to the eye, a circle facing it.
//! [`generate`] finds, for each design dimension in turn, the first view of
//! a list that can show it, on visible edges before hidden ones, looks for
//! the projected edges that stand for what it measures (the same points,
//! lines and circles), and makes a drawing dimension of them, kept only
//! when it measures the design value. Each design dimension is generated
//! once in a drawing: the dimension keeps its name
//! (`Dimension::generated`) and a second run skips it. A length from a zero
//! that is not drawn is measured from the nearest face that is (`datum`),
//! equal diameters of a turned part are given once (`steps`), and what is
//! left out is named with the reason ([`Why`]). The overall sizes no design
//! dimension gives are added (`spans`), and all find places clear of each
//! other, of the frame and of the names of the views (`layout`, `marks`).

mod datum;
mod layout;
mod marks;
mod matching;
mod run;
mod spans;
mod steps;

pub use layout::{view_box, Ground, Layout};
pub use run::{generate, Generated, Wanted, Why};

use crate::drawing_dim::StoredTolerance;
use glam::DVec3;
use kangal_kernel::transform::Transform;

/// Two directions within this cosine of square count as square.
const SQUARE: f64 = 1e-6;

/// What a design dimension measures from, in the part's space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Anchor {
    Point(DVec3),
    /// A line, by two of its points.
    Line(DVec3, DVec3),
    /// The plane through a point with a normal: an edge on it.
    Plane(DVec3, DVec3),
}

/// What a design dimension measures.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum DesignKind {
    /// The length of a line from `a` to `b`.
    Length { a: DVec3, b: DVec3 },
    /// The distance between two anchors along `dir` (a unit vector).
    Distance { a: Anchor, b: Anchor, dir: DVec3 },
    /// A circle's radius or diameter.
    Round {
        center: DVec3,
        normal: DVec3,
        radius: f64,
        diameter: bool,
    },
    /// The angle between two lines, degrees.
    Angle {
        a: (DVec3, DVec3),
        b: (DVec3, DVec3),
    },
    /// A length along `dir` from the plane through `base` square to it
    /// (a pad's limit, a hole's depth), to either side.
    Extent { base: DVec3, dir: DVec3 },
    /// The diameter of what a profile makes at `radius` from the axis it is
    /// turned about, between two points `at` of the axis. The design value
    /// is the radius.
    Turned {
        axis: DVec3,
        radius: f64,
        at: [DVec3; 2],
    },
    /// The radius of a fillet round an axis: the section `minor` of a ring
    /// whose sections are centred `major` from `center`.
    Ring {
        center: DVec3,
        axis: DVec3,
        major: f64,
        minor: f64,
    },
    /// A straight chamfer, its section from `a` to `b` seen along `along`.
    Chamfer { a: DVec3, b: DVec3, along: DVec3 },
    /// A chamfer round an axis: its rims, each a centre and a radius.
    Cone {
        axis: DVec3,
        rims: [(DVec3, f64); 2],
    },
}

/// A dimension of the 3D part.
#[derive(Clone, Debug, PartialEq)]
pub struct DesignDim {
    /// `Sketch.1\Length.3`, `Pad.1\FirstLimit`.
    pub name: String,
    pub kind: DesignKind,
    /// The value it holds: mm, or degrees for an angle.
    pub value: f64,
    /// Where it comes from.
    pub from: Source,
    /// The same dimension elsewhere: the other corners of a fillet, the
    /// other holes of a pattern.
    pub also: Vec<DesignKind>,
    /// The tolerance it was given in the part; degrees for an angle.
    pub tolerance: StoredTolerance,
    /// It only holds the sketch: construction, the centre of an arc, a point
    /// where curves run into each other. Nobody makes or measures it, so a
    /// drawing has it on request only.
    pub holds: bool,
}

/// What a design dimension belongs to.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Source {
    /// A constraint of a sketch.
    Sketch,
    /// A feature's own value.
    Feature,
    /// A constraint of the product itself.
    Product,
    /// A part of the product.
    Part,
}

/// The three sorts of dimensions a reader tells apart.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Sort {
    Length,
    /// A radius, a diameter or a chamfer.
    Round,
    Angle,
}

impl Anchor {
    fn moved(self, t: &Transform) -> Anchor {
        match self {
            Anchor::Point(p) => Anchor::Point(t.point(p)),
            Anchor::Line(a, b) => Anchor::Line(t.point(a), t.point(b)),
            Anchor::Plane(p, n) => Anchor::Plane(t.point(p), t.direction(n)),
        }
    }
}

impl DesignKind {
    pub fn sort(&self) -> Sort {
        match self {
            DesignKind::Length { .. } | DesignKind::Distance { .. } | DesignKind::Extent { .. } => {
                Sort::Length
            }
            DesignKind::Angle { .. } => Sort::Angle,
            _ => Sort::Round,
        }
    }

    /// The same of a part placed by `t`.
    pub fn moved(self, t: &Transform) -> DesignKind {
        let p = |v: DVec3| t.point(v);
        let d = |v: DVec3| t.direction(v);
        match self {
            DesignKind::Length { a, b } => DesignKind::Length { a: p(a), b: p(b) },
            DesignKind::Distance { a, b, dir } => DesignKind::Distance {
                a: a.moved(t),
                b: b.moved(t),
                dir: d(dir),
            },
            DesignKind::Round {
                center,
                normal,
                radius,
                diameter,
            } => DesignKind::Round {
                center: p(center),
                normal: d(normal),
                radius,
                diameter,
            },
            DesignKind::Angle { a, b } => DesignKind::Angle {
                a: (p(a.0), p(a.1)),
                b: (p(b.0), p(b.1)),
            },
            DesignKind::Extent { base, dir } => DesignKind::Extent {
                base: p(base),
                dir: d(dir),
            },
            DesignKind::Turned { axis, radius, at } => DesignKind::Turned {
                axis: d(axis),
                radius,
                at: at.map(p),
            },
            DesignKind::Ring {
                center,
                axis,
                major,
                minor,
            } => DesignKind::Ring {
                center: p(center),
                axis: d(axis),
                major,
                minor,
            },
            DesignKind::Chamfer { a, b, along } => DesignKind::Chamfer {
                a: p(a),
                b: p(b),
                along: d(along),
            },
            DesignKind::Cone { axis, rims } => DesignKind::Cone {
                axis: d(axis),
                rims: rims.map(|(c, r)| (p(c), r)),
            },
        }
    }
}

impl DesignDim {
    pub fn new(name: String, from: Source, kind: DesignKind, value: f64) -> DesignDim {
        DesignDim {
            name,
            kind,
            value,
            from,
            also: Vec::new(),
            tolerance: StoredTolerance::None,
            holds: false,
        }
    }

    /// What the drawing says: a profile turned about an axis shows its
    /// diameter.
    pub fn shown(&self) -> f64 {
        match self.kind {
            DesignKind::Turned { .. } => 2.0 * self.value,
            _ => self.value,
        }
    }

    /// The dimension of a part `part` that is placed by `t` in a product.
    pub fn in_product(mut self, part: &str, t: &Transform) -> DesignDim {
        self.name = format!("{part}\\{}", self.name);
        self.from = Source::Part;
        self.kind = self.kind.moved(t);
        for k in &mut self.also {
            *k = k.moved(t);
        }
        self
    }
}

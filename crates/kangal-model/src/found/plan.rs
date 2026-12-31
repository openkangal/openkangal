// SPDX-License-Identifier: AGPL-3.0-or-later
//! What feature faces are (docs/design/found-features.md): the sizes read from
//! them, the ways to make them again that are tried, and their row in the list.

use super::{reason, One, Size, SAME};
use crate::doc::{Chamfer, FeatureId, Hole, HoleBottom, HoleType, Limit, LimitType};
use crate::naming::FaceName;
use glam::DVec3;
use kangal_kernel::brep::{Edge, EdgeId, FaceId, Solid};
use kangal_kernel::curve::Curve;
use kangal_kernel::detail::{
    read_bore, read_cut, read_prism, Bore, BoreShape, Cut, Detail, Kind, Prism,
};
use kangal_kernel::tess::tessellate;
use std::f64::consts::TAU;

/// Lengths are rounded to this part of a millimetre when the solid stays the
/// same with it.
const PER: f64 = 1e4;

/// Angles are rounded to a thousandth of a degree.
const TURN: f64 = std::f64::consts::PI / 180_000.0;

/// A curve of an outline, in space.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(super) enum Stroke {
    Line([DVec3; 2]),
    Circle(DVec3, f64),
    /// Its middle and its ends, counter-clockwise about the normal.
    Arc(DVec3, [DVec3; 2]),
}

/// How to make a feature again. Faces and edges are told by points on them:
/// their names are those of the body it is made on.
#[derive(Clone, Debug, PartialEq)]
pub enum Plan {
    #[doc(hidden)]
    Hole {
        /// All but its sketch.
        hole: Box<Hole>,
        /// Is the face it starts on curved?
        is_curved: bool,
        /// Out of the material.
        normal: DVec3,
        places: Vec<DVec3>,
    },
    #[doc(hidden)]
    Round { edges: Vec<DVec3>, radius: f64 },
    #[doc(hidden)]
    Chamfer {
        edges: Vec<DVec3>,
        /// All but its edges.
        chamfer: Box<Chamfer>,
    },
    #[doc(hidden)]
    Outline(Outline),
}

/// A pad or a pocket.
#[derive(Clone, Debug, PartialEq)]
pub struct Outline {
    pub(super) strokes: Vec<Stroke>,
    pub(super) normal: DVec3,
    /// On the face it stands on.
    pub(super) at: DVec3,
    pub(super) is_raised: bool,
    pub(super) limit: Limit,
}

/// What was read from the faces.
pub(super) enum Read {
    Bores(Vec<Bore>),
    Prism(Prism),
    Round(f64),
    Cut(Cut),
}

/// The kind and the sizes of `group`, details of `solid` that are alike.
pub(super) fn read(solid: &Solid, group: &[Detail]) -> Result<Read, &'static str> {
    let first = group.first().ok_or("found_shape")?;
    match first.kind {
        Kind::Hole => {
            let bores = group.iter().map(|d| read_bore(solid, &d.faces));
            let bores = bores.collect::<Result<_, _>>().map_err(reason)?;
            Ok(Read::Bores(bores))
        }
        Kind::Sunk | Kind::Raised => {
            let prism = read_prism(solid, &first.faces).map_err(reason)?;
            Ok(Read::Prism(prism))
        }
        Kind::Round => Ok(Read::Round(first.size)),
        Kind::Chamfer => {
            let face = *first.faces.first().ok_or("found_shape")?;
            let cut = read_cut(solid, &tessellate(solid), face);
            cut.map(Read::Cut).ok_or("found_shape")
        }
        Kind::Sliver => Err("found_shape"),
    }
}

/// Do two holes differ in nothing but their place on one face?
pub(super) fn are_alike(solid: &Solid, a: &Detail, b: &Detail) -> bool {
    let (Ok(a), Ok(b)) = (read_bore(solid, &a.faces), read_bore(solid, &b.faces)) else {
        return false;
    };
    let sizes = |b: &Bore| {
        [
            b.diameter,
            b.head_diameter,
            b.head_depth,
            b.head_angle,
            b.taper,
            b.depth.unwrap_or(-1.0),
            b.tip.unwrap_or(-1.0),
        ]
    };
    let near = |(a, b): (f64, f64)| (a - b).abs() < SAME;
    a.shape == b.shape
        && a.host == b.host
        && solid.faces[a.host].plane().is_some()
        && a.dir.dot(b.dir) > 0.0
        && sizes(&a).into_iter().zip(sizes(&b)).all(near)
}

/// What `make` gives with rounded lengths and angles, then with those read.
fn ways(make: &dyn Fn(&dyn Fn(f64) -> f64, &dyn Fn(f64) -> f64) -> Vec<Plan>) -> Vec<Plan> {
    // By division, so that 10 comes out as 10.
    let mut all = make(&|v| (v * PER).round() / PER, &|v| (v / TURN).round() * TURN);
    for plan in make(&|v| v, &|v| v) {
        if !all.contains(&plan) {
            all.push(plan);
        }
    }
    all
}

/// The ways to make it that are tried, rounded sizes first. `solid`: with it;
/// `rest`: without; `from`: which face of `solid` each face of `rest` is.
pub(super) fn plans(
    solid: &Solid,
    rest: &Solid,
    from: &[FaceId],
    read: Read,
) -> Result<Vec<Plan>, &'static str> {
    Ok(match read {
        Read::Bores(bores) => {
            let first = *bores.first().ok_or("found_shape")?;
            let is_curved = solid.faces[first.host].plane().is_none();
            ways(&|length, angle| {
                let limits = match first.depth {
                    Some(d) => vec![Limit::dimension(length(d))],
                    // Through everything, or only through the wall it is in.
                    None => vec![up_to(LimitType::UpToLast), up_to(LimitType::UpToNext)],
                };
                let one = |limit| Plan::Hole {
                    hole: Box::new(hole(&first, limit, length, angle)),
                    is_curved,
                    normal: -first.dir,
                    places: bores.iter().map(|b| b.at).collect(),
                };
                limits.into_iter().map(one).collect()
            })
        }
        Read::Prism(prism) => {
            let strokes = prism.edges.iter();
            let strokes = strokes.map(|e| stroke(solid, &solid.edges[*e], prism.normal));
            let strokes: Vec<Stroke> = strokes.collect::<Option<_>>().ok_or("found_outline")?;
            let edge = &solid.edges[prism.edges[0]];
            let outline = |limit| {
                Plan::Outline(Outline {
                    strokes: strokes.clone(),
                    normal: prism.normal,
                    at: edge.eval(0.5 * (edge.t0 + edge.t1)),
                    is_raised: prism.is_raised,
                    limit,
                })
            };
            ways(&|length, _| match prism.height {
                Some(h) => vec![outline(Limit::dimension(length(h)))],
                None => vec![
                    outline(up_to(LimitType::UpToLast)),
                    outline(up_to(LimitType::UpToNext)),
                ],
            })
        }
        Read::Round(radius) => {
            let edges = new_edges(solid, rest, from)?;
            ways(&|length, _| {
                vec![Plan::Round {
                    edges: edges.clone(),
                    radius: length(radius),
                }]
            })
        }
        Read::Cut(cut) => {
            let edges = new_edges(solid, rest, from)?;
            ways(&|length, angle| {
                let one = |l: f64, a: f64, reversed| Plan::Chamfer {
                    edges: edges.clone(),
                    chamfer: Box::new(Chamfer {
                        length1: length(l),
                        angle: angle(a),
                        reversed,
                        ..Chamfer::new(Vec::new())
                    }),
                };
                let [l, a] = cut.other;
                vec![
                    one(cut.length, cut.angle, false),
                    one(cut.length, cut.angle, true),
                    one(l, a, false),
                    one(l, a, true),
                ]
            })
        }
    })
}

fn up_to(kind: LimitType) -> Limit {
    Limit {
        kind,
        ..Limit::dimension(10.0)
    }
}

fn hole(
    bore: &Bore,
    limit: Limit,
    length: &dyn Fn(f64) -> f64,
    angle: &dyn Fn(f64) -> f64,
) -> Hole {
    let mut out = Hole::new(FeatureId(0));
    out.kind = match bore.shape {
        BoreShape::Simple => HoleType::Simple,
        BoreShape::Tapered => HoleType::Tapered,
        BoreShape::Counterbored => HoleType::Counterbored,
        BoreShape::Countersunk => HoleType::Countersunk,
        BoreShape::Counterdrilled => HoleType::Counterdrilled,
    };
    out.diameter = length(bore.diameter);
    out.limit = limit;
    if let Some(tip) = bore.tip {
        out.bottom = HoleBottom::V;
        out.bottom_angle = angle(tip);
    }
    if bore.shape == BoreShape::Tapered {
        out.taper = angle(bore.taper);
    }
    if out.kind.has_head_diameter() {
        out.head_diameter = length(bore.head_diameter);
    }
    if out.kind.has_head_depth() {
        out.head_depth = length(bore.head_depth);
    }
    if out.kind.has_head_angle() {
        out.head_angle = angle(bore.head_angle);
    }
    out
}

/// Edge `e` of an outline; `None` for a curve that is not drawn again.
fn stroke(solid: &Solid, e: &Edge, normal: DVec3) -> Option<Stroke> {
    let ends = [solid.vertices[e.start], solid.vertices[e.end]];
    match &e.curve {
        Curve::Line(_) => Some(Stroke::Line(ends)),
        Curve::Circle(c) if e.start == e.end || e.t1 - e.t0 > TAU - 1e-9 => {
            Some(Stroke::Circle(c.center, c.radius))
        }
        Curve::Circle(c) if c.normal().dot(normal) > 0.0 => Some(Stroke::Arc(c.center, ends)),
        Curve::Circle(c) => Some(Stroke::Arc(c.center, [ends[1], ends[0]])),
        _ => None,
    }
}

/// The middles of the edges of `rest` that `solid` does not have: where the
/// faces beside a round or a chamfer meet without it. An edge that only grew
/// longer is none of them.
fn new_edges(solid: &Solid, rest: &Solid, from: &[FaceId]) -> Result<Vec<DVec3>, &'static str> {
    let of = |s: &Solid, name: &dyn Fn(FaceId) -> FaceId| {
        let mut out = vec![Vec::new(); s.edges.len()];
        for (f, face) in s.faces.iter().enumerate() {
            for c in face.loops.iter().flatten() {
                out[c.edge].push(name(f));
            }
        }
        out.iter_mut().for_each(|p| p.sort_unstable());
        out
    };
    let (old, new) = (of(solid, &|f| f), of(rest, &|f| from[f]));
    let middle = |e: &Edge| e.eval(0.5 * (e.t0 + e.t1));
    let is_old = |k: EdgeId| {
        let one = |j: EdgeId| {
            old[j] == new[k] && rest.edges[k].curve.distance(middle(&solid.edges[j])) < 1e-5
        };
        (0..solid.edges.len()).any(one)
    };
    let fresh = (0..rest.edges.len()).filter(|&k| !rest.edges[k].seam && !is_old(k));
    let out: Vec<DVec3> = fresh.map(|k| middle(&rest.edges[k])).collect();
    match out.is_empty() {
        true => Err("found_no_edge"),
        false => Ok(out),
    }
}

/// The row of `group`, details of `solid` that are alike.
pub(super) fn row(
    solid: &Solid,
    group: &[Detail],
    faces: Vec<FaceName>,
    stays: Option<&'static str>,
) -> One {
    let mut sizes = Vec::new();
    let mut push = |key, value, is_angle| {
        sizes.push(Size {
            key,
            value,
            is_angle,
        })
    };
    let kind = group.first().map_or(Kind::Sliver, |d| d.kind);
    let size = group.first().map_or(0.0, |d| d.size);
    let what = match (kind, read(solid, group)) {
        (_, Ok(Read::Bores(bores))) => {
            let b = &bores[0];
            push("found_diameter", b.diameter, false);
            match b.depth {
                Some(depth) => push("found_deep", depth, false),
                None => push("found_through", 0.0, false),
            }
            if b.head_diameter > 0.0 {
                push("found_head", b.head_diameter, false);
            }
            if b.head_depth > 0.0 {
                push("found_deep", b.head_depth, false);
            }
            if b.head_angle > 0.0 {
                push("found_cone", b.head_angle, true);
            }
            if b.taper > 0.0 {
                push("found_lean", b.taper, true);
            }
            if let Some(tip) = b.tip {
                push("found_tip", tip, true);
            }
            match b.shape {
                BoreShape::Simple => "found_hole",
                BoreShape::Tapered => "found_tapered",
                BoreShape::Counterbored => "found_counterbored",
                BoreShape::Countersunk => "found_countersunk",
                BoreShape::Counterdrilled => "found_counterdrilled",
            }
        }
        (_, Ok(Read::Prism(p))) => {
            match (p.height, p.is_raised) {
                (Some(h), true) => push("found_high", h, false),
                (Some(h), false) => push("found_deep", h, false),
                (None, _) => push("found_through", 0.0, false),
            }
            match (p.is_raised, p.height) {
                (true, _) => "found_boss",
                (false, Some(_)) => "found_pocket",
                (false, None) => "found_opening",
            }
        }
        (_, Ok(Read::Round(r))) => {
            push("found_radius", r, false);
            "found_round"
        }
        (_, Ok(Read::Cut(c))) => {
            push("found_length", c.length, false);
            push("found_angle", c.angle, true);
            "found_chamfer"
        }
        (kind, Err(_)) => {
            push("found_wide", size, false);
            match kind {
                Kind::Hole => "found_hole",
                Kind::Raised => "found_boss",
                Kind::Round => "found_round",
                Kind::Chamfer => "found_chamfer",
                Kind::Sunk | Kind::Sliver => "found_pocket",
            }
        }
    };
    One {
        what,
        count: group.len(),
        sizes,
        faces,
        stays,
    }
}

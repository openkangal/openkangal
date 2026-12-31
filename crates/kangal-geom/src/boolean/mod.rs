// SPDX-License-Identifier: AGPL-3.0-or-later
//! Boolean operations on solids: [`unite`], [`subtract`], [`intersect`]
//! (docs/design/booleans.md).
//!
//! Classical boundary-representation pipeline:
//!
//! 1. **Imprint** ([`imprint`]): intersect the edges of each solid with the
//!    faces of the other and every pair of faces; split edges at the new
//!    vertices and faces along the new edges (coincident faces imprint each
//!    other's boundary).
//! 2. **Classify** every face piece as inside, outside, or on (same or
//!    opposite orientation) the other solid: coincident pieces by their
//!    partner face, the others by ray casting, propagated across edges that
//!    do not touch the other solid.
//! 3. **Select** by the operation and flip the pieces of B in a subtraction.
//! 4. **Assemble** ([`assemble`]): pair edges around non-manifold edges and
//!    split non-manifold vertices (touching results become separate lumps),
//!    merge faces on the same surface and edges on the same curve, build
//!    shells and lumps (voids to the lump around them), check the result.
//!
//! The result is either empty ([`BooleanResult::Empty`]) or a solid that
//! passes [`check_solid`], with the history of every face and edge
//! ([`History`]). Everything else is a [`BooleanError`].

mod agree;
mod apart;
mod asked;
mod assemble;
pub mod cells;
pub mod chart;
mod classify;
mod crossings;
pub(crate) mod deep;
#[cfg(test)]
mod fuzz;
mod graph;
mod imprint;
#[cfg(test)]
mod marched_tests;
mod open_edges;
pub mod regions;
pub mod split;
#[cfg(test)]
mod tests;
#[cfg(test)]
mod tests_apart;
#[cfg(test)]
mod tests_eight;
#[cfg(test)]
mod tests_end_to_end;
#[cfg(test)]
mod tests_near_line;
#[cfg(test)]
mod tests_nearly;
#[cfg(test)]
mod tests_open_edges;
#[cfg(test)]
mod tests_regions;
#[cfg(test)]
mod tests_rows;
#[cfg(test)]
mod tests_seam_corner;
#[cfg(test)]
mod tests_tangent;
#[cfg(test)]
mod tests_touching_rim;
mod within;
mod workspace;

use crate::brep::{EdgeId, FaceId, Solid};
use crate::check::{check_solid, Defect};
use crate::intersect::{Coincidence, IsectError};
use crate::surface::Surface;
pub use asked::Asked;
use chart::{metric, FaceChart, Where};
use imprint::{imprint, Input, PieceFace};
use std::fmt;

/// Which input an element comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub enum Operand {
    A,
    B,
}

/// A face of an input.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct FaceRef {
    pub operand: Operand,
    pub face: FaceId,
}

/// An edge of an input.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash, PartialOrd, Ord)]
pub struct EdgeRef {
    pub operand: Operand,
    pub edge: EdgeId,
}

/// Where a result face comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub struct FaceOrigin {
    /// The input face the result face lies on. For merged faces, the first
    /// of them by (operand, index): A before B.
    pub source: FaceRef,
    /// Further input faces on the same surface that were merged into this
    /// face (e.g. the coplanar tops of two united boxes). Empty otherwise.
    pub merged: Vec<FaceRef>,
    /// The face is only a part of `source` (the imprint cut `source`).
    pub split: bool,
    /// The face's orientation is the opposite of `source`'s (faces of B in a
    /// subtraction).
    pub flipped: bool,
}

/// Where a result edge comes from.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum EdgeOrigin {
    /// An input edge, whole.
    Copied(EdgeRef),
    /// A piece of an input edge (it was split by the imprint).
    Piece(EdgeRef),
    /// A new edge where face `a` of A meets face `b` of B (or a piece of it).
    Intersection { a: FaceId, b: FaceId },
    /// Edges on one curve joined by the simplification, in order along the
    /// result edge.
    Merged(Vec<EdgeOrigin>),
}

/// For every face and edge of the result, where it comes from (indices as
/// in the result solid).
#[derive(Clone, Debug, PartialEq, Eq, Default)]
pub struct History {
    pub faces: Vec<FaceOrigin>,
    pub edges: Vec<EdgeOrigin>,
}

/// The outcome of a boolean operation.
#[derive(Clone, Debug, PartialEq)]
pub enum BooleanResult {
    /// No material is left (e.g. `A − A`, the intersection of disjoint
    /// solids).
    Empty,
    /// A valid solid (passes [`check_solid`]), possibly of several lumps.
    Solid { solid: Solid, history: History },
}

impl BooleanResult {
    pub fn solid(&self) -> Option<&Solid> {
        match self {
            BooleanResult::Empty => None,
            BooleanResult::Solid { solid, .. } => Some(solid),
        }
    }
}

/// Why a boolean failed. Every error names the input elements involved.
#[derive(Clone, Debug, PartialEq)]
pub enum BooleanError {
    /// An input does not pass [`check_solid`].
    InvalidInput {
        operand: Operand,
        defects: Vec<Defect>,
    },
    /// The intersection of an edge with a face could not be computed or
    /// decided.
    EdgeFace {
        edge: EdgeRef,
        face: FaceRef,
        error: IsectError,
    },
    /// The intersection of face `a` of A with face `b` of B could not be
    /// computed or decided (e.g. [`IsectError::Uncertain`]).
    FaceFace {
        a: FaceId,
        b: FaceId,
        error: IsectError,
    },
    /// A configuration the booleans do not handle yet.
    Unsupported {
        a: FaceId,
        b: FaceId,
        what: &'static str,
    },
    /// A face could not be split along its intersection edges.
    Imprint { face: FaceRef, what: &'static str },
    /// A face piece could not be classified as inside or outside.
    Classification { face: FaceRef, what: &'static str },
    /// The selected faces do not form closed shells.
    Assembly { what: &'static str },
    /// Face `a` of A and face `b` of B touch tangentially along a curve
    /// inside both, and both stay in the result: it would touch itself
    /// there (a wall of no thickness, two solids touching along a line).
    Touching { a: FaceId, b: FaceId },
    /// The assembled solid fails [`check_solid`] (a bug or a configuration
    /// outside the tolerances); it is not returned.
    InvalidResult(Vec<Defect>),
    /// The caller stopped the operation ([`crate::interrupt`]).
    Stopped,
}

impl fmt::Display for Operand {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            Operand::A => "the first body",
            Operand::B => "the second body",
        })
    }
}

impl fmt::Display for BooleanError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            BooleanError::InvalidInput { operand, defects } => {
                let why = crate::check::said(defects);
                write!(f, "{operand} cannot be used: {why}")
            }
            BooleanError::EdgeFace { edge, face, error } => write!(
                f,
                "edge {} of {} against face {} of {}: {error}",
                edge.edge, edge.operand, face.face, face.operand
            ),
            BooleanError::FaceFace { a, b, error } => {
                write!(f, "face {a} of {} against face {b} of {}: {error}", Operand::A, Operand::B)
            }
            BooleanError::Unsupported { a, b, what } => {
                write!(f, "face {a} of {} against face {b} of {}: {what}", Operand::A, Operand::B)
            }
            BooleanError::Imprint { face, what } => {
                write!(f, "face {} of {}: {what}", face.face, face.operand)
            }
            BooleanError::Classification { face, what } => {
                write!(f, "face {} of {}: {what}", face.face, face.operand)
            }
            BooleanError::Assembly { what } => write!(f, "assembling the result: {what}"),
            BooleanError::Touching { a, b } => write!(
                f,
                "face {a} of {} and face {b} of {} touch along a line or curve: the result would have a wall of no thickness", Operand::A, Operand::B
            ),
            BooleanError::InvalidResult(d) => {
                write!(f, "the result does not hold together: {}", crate::check::said(d))
            }
            BooleanError::Stopped => write!(f, "stopped"),
        }
    }
}

impl std::error::Error for BooleanError {}

/// The three operations.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Operation {
    Unite,
    Subtract,
    Intersect,
}

/// `a ∪ b`.
pub fn unite(a: &Solid, b: &Solid) -> Result<BooleanResult, BooleanError> {
    boolean(Operation::Unite, a, b)
}

/// `a ∪ b` keeping the faces of `a` and `b` that lie on one surface as
/// separate faces: the simplification joins neither them nor the edges
/// between them. For results whose faces belong to different records
/// (sheet metal: the side faces of walls and bends lie in one plane, and
/// each keeps its own face and the bend limit between them, so that
/// every face is shown on its own).
pub fn unite_unmerged(a: &Solid, b: &Solid) -> Result<BooleanResult, BooleanError> {
    crate::diag::refused(
        module_path!(),
        "boolean",
        boolean_in(Operation::Unite, a, b, Merge::No),
    )
}

/// `a − b` with the faces kept apart as [`unite_unmerged`] does.
pub fn subtract_unmerged(a: &Solid, b: &Solid) -> Result<BooleanResult, BooleanError> {
    crate::diag::refused(
        module_path!(),
        "boolean",
        boolean_in(Operation::Subtract, a, b, Merge::No),
    )
}

/// Whether the result's adjacent faces on one surface are joined.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Merge {
    Yes,
    No,
}

/// `a − b`.
pub fn subtract(a: &Solid, b: &Solid) -> Result<BooleanResult, BooleanError> {
    boolean(Operation::Subtract, a, b)
}

/// `a ∩ b`.
pub fn intersect(a: &Solid, b: &Solid) -> Result<BooleanResult, BooleanError> {
    boolean(Operation::Intersect, a, b)
}

/// Whether point `p` lies inside `solid` (strictly; a point on its
/// boundary may give either answer), by ray casting against its exact
/// faces as the booleans classify. `None` when the solid's faces cannot be
/// charted or no ray gave a trustworthy answer.
pub fn point_in_solid(solid: &Solid, p: glam::DVec3) -> Option<bool> {
    Asked::new(solid)?.contains(p)
}

/// Position of a face piece relative to the other solid.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Class {
    In,
    Out,
    /// On a face of the other solid with the same outward normal.
    OnSame,
    /// On a face of the other solid with the opposite outward normal.
    OnOpposite,
}

/// Whether a piece of `op` with class `c` is kept, and whether flipped.
fn select(operation: Operation, op: Operand, c: Class) -> Option<bool> {
    use Class::*;
    use Operand::*;
    match (operation, op, c) {
        (Operation::Unite, A, Out | OnSame) | (Operation::Unite, B, Out) => Some(false),
        (Operation::Intersect, A, In | OnSame) | (Operation::Intersect, B, In) => Some(false),
        (Operation::Subtract, A, Out | OnOpposite) => Some(false),
        (Operation::Subtract, B, In) => Some(true),
        _ => None,
    }
}

/// `operation` applied to `a` and `b`.
///
/// The last results are kept ([`crate::recent`]): a dialog's preview, its
/// OK and the update after it ask for the same one.
pub fn boolean(operation: Operation, a: &Solid, b: &Solid) -> Result<BooleanResult, BooleanError> {
    let r = crate::recent::run("boolean", &[a, b], &operation, || {
        boolean_in(operation, a, b, Merge::Yes)
    });
    // Whatever a stop made of it, it is no result.
    let r = if crate::interrupt::stopped() {
        Err(BooleanError::Stopped)
    } else {
        r
    };
    crate::diag::refused(module_path!(), "boolean", r)
}

/// [`boolean`] without the log line of a refusal.
fn boolean_in(
    operation: Operation,
    a: &Solid,
    b: &Solid,
    merge: Merge,
) -> Result<BooleanResult, BooleanError> {
    for (operand, s) in [(Operand::A, a), (Operand::B, b)] {
        check_solid(s).map_err(|defects| BooleanError::InvalidInput { operand, defects })?;
    }
    let inputs = [Input::new(Operand::A, a)?, Input::new(Operand::B, b)?];
    let imp = imprint(&inputs)?;
    let (classes, unsure) = classify_pieces(&inputs, &imp)?;
    // What decides whether the result is compared with the bodies.
    let doubt = unsure || imp.nearly || !imp.crosses();
    let mut out = Vec::new();
    for (piece, class) in imp.pieces.iter().zip(&classes) {
        let Some(flip) = select(operation, piece.op, *class) else {
            continue;
        };
        out.push(assemble::OutFace {
            surface: piece.surface.clone(),
            reversed: piece.reversed != flip,
            loops: if flip {
                piece
                    .loops
                    .iter()
                    .map(|lp| {
                        lp.iter()
                            .rev()
                            .map(|ce| crate::brep::CoEdge {
                                edge: ce.edge,
                                reversed: !ce.reversed,
                            })
                            .collect()
                    })
                    .collect()
            } else {
                piece.loops.clone()
            },
            origin: FaceOrigin {
                source: FaceRef {
                    operand: piece.op,
                    face: piece.face,
                },
                merged: Vec::new(),
                split: piece.split,
                flipped: flip,
            },
        });
    }
    if out.is_empty() {
        agrees(operation, a, b, None)?;
        if doubt {
            holds(operation, &inputs, None)?;
        }
        return Ok(BooleanResult::Empty);
    }
    touching(operation, &imp, &classes)?;
    // Edges a few tolerances apart taken as one: a strip as thin as a sliver.
    let named = |error| match (&error, &imp.ws.loose) {
        (BooleanError::Assembly { .. }, Some(origins)) => {
            let [a, b] = imprint::sliver_faces(&inputs, origins);
            BooleanError::Touching { a, b }
        }
        _ => error,
    };
    let (solid, history) = assemble::assemble(&imp.ws, out, merge).map_err(named)?;
    check_solid(&solid).map_err(BooleanError::InvalidResult)?;
    agrees(operation, a, b, Some(&solid))?;
    if doubt {
        holds(operation, &inputs, Some(&solid))?;
    }
    Ok(BooleanResult::Solid { solid, history })
}

/// What `operation` makes of a point inside or outside each body.
fn wanted(operation: Operation, in_a: bool, in_b: bool) -> bool {
    match operation {
        Operation::Unite => in_a || in_b,
        Operation::Subtract => in_a && !in_b,
        Operation::Intersect => in_a && in_b,
    }
}

/// Where the faces of the bodies nearly coincide, where a piece's side was
/// taken from its neighbours alone, and where no face was found to cross
/// another, a missed intersection leaves a result that is a solid but not the
/// right one: it is compared with the bodies at points spread over them
/// (booleans.md §19).
fn holds(
    operation: Operation,
    inputs: &[Input; 2],
    result: Option<&Solid>,
) -> Result<(), BooleanError> {
    let [a, b] = inputs;
    let Some(common) = imprint::overlap(&a.bbox, &b.bbox) else {
        return Ok(());
    };
    let judge = result.map(agree::Judge::new).transpose()?;
    agree::spread_over(judge.as_ref(), &[a.bbox, b.bbox, common], |p| {
        let (in_a, in_b) = (agree::inside(a, p)?, agree::inside(b, p)?);
        Some(wanted(operation, in_a, in_b))
    })
}

/// For bodies with edges that have a gap: whether the result holds what the
/// operation makes of them ([`agree`]).
fn agrees(
    operation: Operation,
    a: &Solid,
    b: &Solid,
    result: Option<&Solid>,
) -> Result<(), BooleanError> {
    if !(agree::is_open(a) || agree::is_open(b)) {
        return Ok(());
    }
    let judges = [agree::Judge::new(a)?, agree::Judge::new(b)?];
    let boxes = [judges[0].bounds(), judges[1].bounds()];
    let common = imprint::overlap(&boxes[0], &boxes[1]);
    let boxes: Vec<_> = boxes.into_iter().chain(common).collect();
    agree::checked(result, &boxes, |p| {
        let in_a = judges[0].inside(p)?;
        let in_b = judges[1].inside(p)?;
        Some(wanted(operation, in_a, in_b))
    })
}

/// Refuses a result that would touch itself: a face of A and a face of B touch
/// tangentially along a curve inside both (a hole whose wall touches a bore,
/// two cylinders side by side) and the pieces of both faces there are kept. The
/// contact is no edge of either piece, so the result's faces would meet in
/// their interiors; the kernel never returns such a solid (booleans.md §15).
/// When one side is not kept (a drill touching the flat bottom of a hole from
/// inside the hole) nothing is wrong.
fn touching(
    operation: Operation,
    imp: &imprint::Imprint,
    classes: &[Class],
) -> Result<(), BooleanError> {
    for t in &imp.touching {
        // The face passes through the contact when its kept pieces cover
        // both sides of it: one piece around the point, or two that meet
        // at it (the contact curve was imprinted between them).
        let through = |op: Operand, face: FaceId| {
            let (mut inside, mut on) = (false, 0);
            for (p, c) in imp.pieces.iter().zip(classes) {
                if p.op != op || p.face != face || select(operation, op, *c).is_none() {
                    continue;
                }
                match piece_where(imp, p, t.point) {
                    Where::In => inside = true,
                    Where::On => on += 1,
                    _ => {}
                }
            }
            inside || on >= 2
        };
        if through(Operand::A, t.a) && through(Operand::B, t.b) {
            return Err(BooleanError::Touching { a: t.a, b: t.b });
        }
    }
    Ok(())
}

/// Where `p` lies on the piece.
fn piece_where(imp: &imprint::Imprint, piece: &PieceFace, p: glam::DVec3) -> Where {
    let face = crate::brep::Face {
        surface: piece.surface.clone(),
        reversed: piece.reversed,
        loops: piece.loops.clone(),
    };
    FaceChart::shared(&imp.ws.verts, &imp.ws.edges, &face)
        .map_or(Where::Out, |chart| chart.contains(p))
}

fn index(op: Operand) -> usize {
    match op {
        Operand::A => 0,
        Operand::B => 1,
    }
}

/// Most interior points of a piece tried by the rays (the first is the
/// best; the others only when no ray from it decides).
const SAMPLE_POINTS: usize = 6;

/// A point well inside a face piece, the piece's approximate area, and
/// further interior points ([`FaceChart::interior`]).
fn piece_point(
    imp: &imprint::Imprint,
    p: &PieceFace,
) -> Option<(glam::DVec3, f64, Vec<glam::DVec3>)> {
    let face = crate::brep::Face {
        surface: p.surface.clone(),
        reversed: p.reversed,
        loops: p.loops.clone(),
    };
    let chart = FaceChart::shared(&imp.ws.verts, &imp.ws.edges, &face).ok()?;
    let (lo, hi) = (chart.lo, chart.hi);
    let m = metric(&p.surface, (lo + hi) / 2.0);
    let uvs = chart.interior();
    let uv = *uvs.first()?;
    let area: f64 = chart
        .polys
        .iter()
        .map(|q| chart::area(q))
        .sum::<f64>()
        .abs()
        * m.x
        * m.y;
    let more = uvs
        .iter()
        .skip(1)
        .take(SAMPLE_POINTS - 1)
        .map(|uv| p.surface.eval(*uv))
        .collect();
    Some((p.surface.eval(uv), area, more))
}

/// `f` of every piece, on the machine's threads when there are enough of
/// them to be worth starting any.
fn each<T: Send>(n: usize, f: impl Fn(usize) -> T + Sync) -> Vec<T> {
    if n < 64 {
        (0..n).map(f).collect()
    } else {
        crate::parallel::map(n, f)
    }
}

/// The class of a piece that lies all within the tolerance of a face it
/// touches along edges: the strip between the rims of two tubes put end to
/// end that lean a little.
fn on_touching_faces(
    inputs: &[Input; 2],
    imp: &imprint::Imprint,
    points: &[(glam::DVec3, f64, Vec<glam::DVec3>)],
    class: &mut [Option<Class>],
) {
    for pair in &imp.along_edges {
        for (i, p) in imp.pieces.iter().enumerate() {
            let (own, other, g) = match p.op {
                Operand::A => (pair.a, &inputs[1], pair.b),
                Operand::B => (pair.b, &inputs[0], pair.a),
            };
            if p.face != own || class[i].is_some() {
                continue;
            }
            let face = &other.solid.faces[g];
            let near = |q: glam::DVec3| {
                crate::intersect::signed_distance(&face.surface, q).abs() <= crate::tol::LINEAR
            };
            let middle = |ce: &crate::brep::CoEdge| {
                let e = &imp.ws.edges[ce.edge];
                e.eval(0.5 * (e.t0 + e.t1))
            };
            let (at, _, more) = &points[i];
            let on = std::iter::once(at).chain(more).all(|&q| near(q))
                && p.loops.iter().flatten().all(|ce| near(middle(ce)))
                && other.charts[g].contains(*at) == Where::In;
            if on {
                let n = p.surface.normal(p.surface.project(*at));
                let m = face.normal(face.surface.project(*at));
                let same = n.dot(m) > 0.0;
                class[i] = Some(if same == p.reversed {
                    Class::OnOpposite
                } else {
                    Class::OnSame
                });
            }
        }
    }
}

/// The class of every piece, and whether one of them was taken from its
/// neighbours without a ray that confirms it.
fn classify_pieces(
    inputs: &[Input; 2],
    imp: &imprint::Imprint,
) -> Result<(Vec<Class>, bool), BooleanError> {
    let n = imp.pieces.len();
    let mut class: Vec<Option<Class>> = vec![None; n];
    let fref = |p: &PieceFace| FaceRef {
        operand: p.op,
        face: p.face,
    };
    // A piece of a face whose box misses the other solid's box is outside
    // that solid: no interior point and no ray needed. After a long run of
    // booleans on one body (a pattern's instances) most of its faces are
    // far from the next tool.
    let far: Vec<bool> = imp
        .pieces
        .iter()
        .map(|p| {
            let own = &inputs[index(p.op)];
            let other = &inputs[1 - index(p.op)];
            imprint::overlap(&own.boxes[p.face], &other.bbox).is_none()
        })
        .collect();
    let points = each(n, |i| {
        if far[i] || crate::interrupt::stopped() {
            return Some((glam::DVec3::ZERO, 0.0, Vec::new()));
        }
        piece_point(imp, &imp.pieces[i])
    });
    if crate::interrupt::stopped() {
        return Err(BooleanError::Stopped);
    }
    let points = points
        .into_iter()
        .zip(&imp.pieces)
        .map(|(x, p)| {
            x.ok_or(BooleanError::Classification {
                face: fref(p),
                what: "no interior point found",
            })
        })
        .collect::<Result<Vec<_>, _>>()?;
    // Coincident pieces.
    for (i, p) in imp.pieces.iter().enumerate() {
        let partners: Vec<_> = imp
            .coincident
            .iter()
            .filter_map(|c| match p.op {
                Operand::A if c.a == p.face => Some((c.b, c.kind)),
                Operand::B if c.b == p.face => Some((c.a, c.kind)),
                _ => None,
            })
            .collect();
        // A far piece has no partner: coincident faces share their area.
        if partners.is_empty() || far[i] {
            continue;
        }
        let q = points[i].0;
        let other = &inputs[1 - index(p.op)];
        for (g, kind) in partners {
            match other.charts[g].contains(q) {
                Where::In => {
                    let same = (kind == Coincidence::Same)
                        == (p.reversed == other.solid.faces[g].reversed);
                    class[i] = Some(if same {
                        Class::OnSame
                    } else {
                        Class::OnOpposite
                    });
                    break;
                }
                Where::Out => {}
                // A strip no wider than the tolerance.
                Where::On => {
                    let (a, b) = match p.op {
                        Operand::A => (p.face, g),
                        Operand::B => (g, p.face),
                    };
                    return Err(BooleanError::Touching { a, b });
                }
                Where::Near => {
                    return Err(BooleanError::Classification {
                        face: fref(p),
                        what: "coincident piece on the boundary of its partner face",
                    })
                }
            }
        }
    }
    on_touching_faces(inputs, imp, &points, &mut class);
    // The class changes only across the other solid's boundary, and after
    // the imprint that boundary consists of intersection edges and of edges
    // both solids use. Every other edge is "clean": the pieces on both sides
    // have the same class (this also classifies slivers no ray can).
    let mut users: Vec<Vec<usize>> = vec![Vec::new(); imp.ws.edges.len()];
    for (i, p) in imp.pieces.iter().enumerate() {
        for ce in p.loops.iter().flatten() {
            users[ce.edge].push(i);
        }
    }
    let clean: Vec<bool> = (0..imp.ws.edges.len())
        .map(|e| {
            !matches!(imp.ws.origins[e], EdgeOrigin::Intersection { .. })
                && users[e]
                    .windows(2)
                    .all(|w| imp.pieces[w[0]].op == imp.pieces[w[1]].op)
        })
        .collect();
    // Largest pieces first: their interior points are far from everything.
    // Far pieces are decided (and trusted) already.
    let mut by_ray = far.clone();
    for (c, &far) in class.iter_mut().zip(&far) {
        if far {
            *c = Some(Class::Out);
        }
    }
    let mut order: Vec<usize> = (0..n).collect();
    order.sort_by(|&a, &b| points[b].1.total_cmp(&points[a].1));
    // Propagate a class to the pieces of the same input reachable across
    // clean edges.
    let spread = |class: &mut Vec<Option<Class>>, i: usize, c: Class| {
        let mut stack = vec![i];
        while let Some(j) = stack.pop() {
            let pj = &imp.pieces[j];
            for ce in pj.loops.iter().flatten() {
                if !clean[ce.edge] {
                    continue;
                }
                for &k in &users[ce.edge] {
                    if class[k].is_none() && imp.pieces[k].op == pj.op {
                        class[k] = Some(c);
                        stack.push(k);
                    }
                }
            }
        }
    };
    for i in (0..n).filter(|&i| far[i]) {
        spread(&mut class, i, Class::Out);
    }
    let mut pending = true;
    while pending {
        pending = false;
        for &i in &order {
            if class[i].is_some() {
                continue;
            }
            if crate::interrupt::stopped() {
                return Err(BooleanError::Stopped);
            }
            let p = &imp.pieces[i];
            let other = &inputs[1 - index(p.op)];
            let charts: Vec<&FaceChart> = other.charts.iter().map(|c| &**c).collect();
            // The best interior point first; the others when it lies where
            // no ray decides (on the other solid's boundary at a tangent
            // contact).
            let Some(inside) = std::iter::once(&points[i].0)
                .chain(&points[i].2)
                .find_map(|&q| classify::point_in(&charts, &other.boxes, &other.bbox, q))
            else {
                continue;
            };
            let c = if inside { Class::In } else { Class::Out };
            class[i] = Some(c);
            by_ray[i] = true;
            pending = true;
            spread(&mut class, i, c);
        }
    }
    // Cross-check: a propagated class that a trustworthy ray contradicts
    // means a missed intersection; fail rather than return a wrong solid.
    let missed = each(n, |i| {
        let Some(c @ (Class::In | Class::Out)) = class[i] else {
            return Some(false);
        };
        if by_ray[i] || crate::interrupt::stopped() {
            return Some(false);
        }
        let other = &inputs[1 - index(imp.pieces[i].op)];
        let charts: Vec<&FaceChart> = other.charts.iter().map(|c| &**c).collect();
        classify::point_in(&charts, &other.boxes, &other.bbox, points[i].0)
            .map(|inside| inside != (c == Class::In))
    });
    if crate::interrupt::stopped() {
        return Err(BooleanError::Stopped);
    }
    if let Some(i) = missed.iter().position(|&m| m == Some(true)) {
        return Err(BooleanError::Classification {
            face: fref(&imp.pieces[i]),
            what: "inconsistent classification (an intersection was missed)",
        });
    }
    let unsure = missed.contains(&None);
    let class: Result<Vec<Class>, BooleanError> = class
        .into_iter()
        .zip(&imp.pieces)
        .map(|(c, p)| {
            c.ok_or(BooleanError::Classification {
                face: fref(p),
                what: "no ray gave a decision (grazing or boundary hits in every direction)",
            })
        })
        .collect();
    Ok((class?, unsure))
}

/// Same surface (for merging faces).
pub(crate) fn same_surface(a: &Surface, b: &Surface) -> Option<Coincidence> {
    if std::mem::discriminant(a) != std::mem::discriminant(b) {
        return None;
    }
    crate::intersect::coincident(a, b)
}

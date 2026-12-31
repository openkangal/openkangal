// SPDX-License-Identifier: AGPL-3.0-or-later
//! The expensive checks of [`crate::check::check_solid_deep`]
//! (docs/design/booleans.md §9).
//!
//! For every pair of faces whose boxes overlap, the surfaces are intersected
//! and the intersection curves sampled:
//!
//! - faces of **one shell** must not meet inside both of them (they may only
//!   meet along their shared edges and vertices): a sample strictly inside
//!   both is `FacesCross`;
//! - shells of **one lump** (outer shell and voids) must not meet at all: a
//!   sample inside or on both faces is `ShellsTouch`;
//! - shells of **different lumps** must not cross (a sample strictly inside
//!   both faces); touching along an edge or at a point is allowed (that is
//!   how booleans return solids that touch: separate lumps);
//! - faces on the **same surface** overlap when an interior point of one is
//!   inside the other.
//!
//! Then every lump's outer shell must lie outside every other lump
//! (`LumpsOverlap`, by ray casting an interior point) and every void inside
//! its own outer shell (`VoidOutside`).
//!
//! Two faces of one shell of which one is free-form are looked at first by
//! their triangles (`apart.rs`): faces that plainly run past each other are
//! not intersected.
//!
//! The curve test samples (64 points per curve and range): a crossing
//! shorter than the spacing can be missed. Marched curves are sampled on
//! their skeleton, polished onto both surfaces. Isolated touching points are
//! reported for different shells.

use super::apart::{apart, costly, Cover};
use super::chart::{FaceChart, Where};
use super::classify::point_in;
use super::imprint::{line_window, overlap};
use crate::brep::{Edge, Face, FaceId, ShellId, Solid};
use crate::bvh::Bvh;
use crate::check::Defect;
use crate::curve::Curve;
use crate::intersect::{
    refine_point, surface_surface, Aabb, IsectGeom, IsectPoint, PointKind, SurfaceSurface,
};
use crate::kept::Kept;
use crate::parallel::{map_if, worth_threads};
use crate::recent::Digest;
use crate::tess::{face_triangles, Triangles};
use crate::tol;
use crate::uv::{edge_samples, UvError};
use glam::DVec3;
use std::hash::Hash;
use std::sync::{Arc, OnceLock};

const SAMPLES: usize = 64;

/// Two faces whose common edge has a gap may cross beside it: at the angles
/// that count as crossing (a sine of 0.1), within so many gaps.
const GAPS: f64 = 10.0;

/// Fewer pairs than this are not worth a thread.
const FEW_PAIRS: usize = 16;

/// Pairs of faces that do not meet where they must not, by the digests of
/// both and how they belong together.
static GOOD_PAIRS: Kept<()> = Kept::new(1 << 18);

/// How the shells of two faces belong together.
#[derive(Clone, Copy, PartialEq, Eq, Hash)]
struct Kinship {
    same_shell: bool,
    same_lump: bool,
}

impl Kinship {
    /// Whether the faces may not have a point that lies so on them.
    fn forbids(self, on_a: Where, on_b: Where) -> bool {
        if self.same_lump && !self.same_shell {
            on_a != Where::Out && on_b != Where::Out
        } else {
            on_a == Where::In && on_b == Where::In
        }
    }
}

/// The faces of a solid, ready to be laid against each other.
struct Faces {
    charts: Vec<Arc<FaceChart>>,
    tris: Vec<Result<Triangles, UvError>>,
    boxes: Vec<Aabb>,
    digests: Vec<u128>,
}

impl Faces {
    fn new(s: &Solid) -> Option<Faces> {
        let charts = map_if(worth_threads(s), s.faces.len(), |f| {
            FaceChart::shared(&s.vertices, &s.edges, &s.faces[f]).ok()
        });
        let tris = face_triangles(s, &edge_samples(s, 32), 32);
        let digest = |face: &Face| {
            let mut d = Digest::new();
            d.placed_face(&s.vertices, &s.edges, face);
            d.key()
        };
        Some(Faces {
            charts: charts.into_iter().collect::<Option<_>>()?,
            boxes: tris.iter().map(box_around).collect(),
            tris,
            digests: s.faces.iter().map(digest).collect(),
        })
    }

    fn cover(&self, f: FaceId) -> Option<Cover<'_>> {
        let tris = self.tris[f].as_ref().ok()?;
        Some(Cover::new(&self.charts[f], tris))
    }

    /// The digest of a pair and its kinship.
    fn pair(&self, f: FaceId, g: FaceId, kin: Kinship) -> u128 {
        let mut d = Digest::new();
        (self.digests[f], self.digests[g], kin).hash(&mut d);
        d.key()
    }

    /// Whether an interior point of one of two faces on one surface is
    /// inside the other.
    fn overlap_on_surface(&self, f: FaceId, g: FaceId) -> bool {
        let inside = |a: &FaceChart, b: &FaceChart| {
            let point = a.interior().first().map(|&uv| a.surface.eval(uv));
            point.is_some_and(|p| b.contains(p) == Where::In)
        };
        let (a, b) = (&self.charts[f], &self.charts[g]);
        inside(a, b) || inside(b, a)
    }

    /// Whether faces `f` and `g` meet where they must not.
    /// Not within some gaps of an edge (`open`) along which the two are known
    /// not to meet exactly.
    fn cross(&self, f: FaceId, g: FaceId, kin: Kinship, open: &[&Edge]) -> bool {
        let Some(region) = overlap(&self.boxes[f], &self.boxes[g]) else {
            return false;
        };
        let (cf, cg) = (&self.charts[f], &self.charts[g]);
        match surface_surface(&cf.surface, &cg.surface, &region) {
            Err(_) => false,
            Ok(SurfaceSurface::Coincident(_)) => self.overlap_on_surface(f, g),
            Ok(SurfaceSurface::Curves { curves, points }) => {
                let beside = |p: DVec3| {
                    open.iter().any(|e| {
                        e.eval(e.curve.project_in(p, e.t0, e.t1)).distance(p) <= GAPS * e.gap
                    })
                };
                let bad = |p: DVec3| kin.forbids(cf.contains(p), cg.contains(p)) && !beside(p);
                let touch = |p: &IsectPoint| p.kind == PointKind::Isolated && bad(p.point);
                (curves.iter()).any(|c| points_along(&c.geom, &region).into_iter().any(bad))
                    || (kin.same_lump && !kin.same_shell && points.iter().any(touch))
            }
        }
    }
}

/// The edges with a gap that faces `f` and `g` share.
fn shared_open(s: &Solid, f: FaceId, g: FaceId) -> Vec<&Edge> {
    let uses = |f: FaceId| s.faces[f].loops.iter().flatten().map(|ce| ce.edge);
    uses(f)
        .filter(|&e| s.edges[e].gap > 0.0 && uses(g).any(|x| x == e))
        .map(|e| &s.edges[e])
        .collect()
}

/// A box round the surface over the triangles.
fn box_around(tris: &Result<Triangles, UvError>) -> Aabb {
    let (lo, hi) = (tris.iter().flat_map(|t| t.iter()).flatten()).fold(
        (DVec3::splat(f64::INFINITY), DVec3::splat(f64::NEG_INFINITY)),
        |(lo, hi), &p| (lo.min(p), hi.max(p)),
    );
    let m = 0.01 * (hi - lo).length() + 10.0 * tol::LINEAR;
    Aabb::new(lo - DVec3::splat(m), hi + DVec3::splat(m))
}

/// Points along an intersection inside `region`.
fn points_along(geom: &IsectGeom, region: &Aabb) -> Vec<DVec3> {
    match geom {
        IsectGeom::Exact { curve, range } => {
            let window = match curve {
                Curve::Line(l) => line_window(l.origin, l.dir, region)
                    .map(|w| [w[0].max(range[0]), w[1].min(range[1])]),
                _ => Some(*range),
            };
            let Some([lo, hi]) = window.filter(|[lo, hi]| lo < hi) else {
                return Vec::new();
            };
            (0..SAMPLES)
                .map(|k| curve.eval(lo + (hi - lo) * (k as f64 + 0.5) / SAMPLES as f64))
                .collect()
        }
        // Skeleton points are on both surfaces only to about `LINEAR / 100`;
        // where the surfaces are nearly tangent (sine φ) that leaves them
        // `LINEAR / (100 φ)` off the true curve, beyond the `On` test of the
        // charts: polish them.
        IsectGeom::Marched(m) => (m.points.iter())
            .map(|&p| refine_point(&m.a, &m.b, p, None).unwrap_or(p))
            .collect(),
    }
}

/// Defects beyond [`crate::check::check_solid`] (which must pass first).
pub(crate) fn deep_defects(s: &Solid) -> Vec<Defect> {
    deep_defects_near(s, None)
}

/// [`deep_defects`] with the face pairs limited to those where at least
/// one face is marked in `touched` (`None`: every pair). An operation that
/// changed only some faces of a valid solid (a draft) checks only the pairs
/// that can have changed: two faces whose surfaces and boundaries are as
/// they were cannot meet in a new way. Lumps and voids are always checked.
pub(crate) fn deep_defects_near(s: &Solid, touched: Option<&[bool]>) -> Vec<Defect> {
    let mut d = Vec::new();
    let Some(faces) = Faces::new(s) else {
        return d;
    };
    let (charts, boxes) = (&faces.charts, &faces.boxes);
    let mut shell_of = vec![0; s.faces.len()];
    for (i, sh) in s.shells.iter().enumerate() {
        for &f in &sh.faces {
            shell_of[f] = i;
        }
    }
    let mut lump_of = vec![0; s.shells.len()];
    for (l, lump) in s.lumps.iter().enumerate() {
        for &sh in &lump.shells {
            lump_of[sh] = l;
        }
    }
    let kinship = |f: FaceId, g: FaceId| Kinship {
        same_shell: shell_of[f] == shell_of[g],
        same_lump: lump_of[shell_of[f]] == lump_of[shell_of[g]],
    };
    // The face boxes in a tree: each face meets only the later faces whose
    // boxes reach its own, in increasing order as the full loop did.
    let tree = Bvh::new(&boxes.iter().map(|b| (b.min, b.max)).collect::<Vec<_>>());
    let near = |f: usize, g: usize| touched.is_none_or(|t| t[f] || t[g]);
    let pairs: Vec<(FaceId, FaceId)> = (0..s.faces.len())
        .flat_map(|f| {
            let later = tree.overlapping(boxes[f].min, boxes[f].max);
            later.into_iter().map(move |g| (f, g))
        })
        .filter(|&(f, g)| g > f && near(f, g))
        .filter(|&(f, g)| GOOD_PAIRS.get(faces.pair(f, g, kinship(f, g))).is_none())
        .collect();
    let covers: Vec<OnceLock<Option<Cover>>> = s.faces.iter().map(|_| OnceLock::new()).collect();
    let cover = |k: usize| covers[k].get_or_init(|| faces.cover(k)).as_ref();
    let crossing = map_if(pairs.len() > FEW_PAIRS, pairs.len(), |k| {
        crate::interrupt::stop_here();
        let ((f, g), kin) = (pairs[k], kinship(pairs[k].0, pairs[k].1));
        let looks_apart = kin.same_shell
            && costly(&s.faces[f].surface, &s.faces[g].surface)
            && matches!((cover(f), cover(g)), (Some(a), Some(b)) if apart(a, b));
        let open = shared_open(s, f, g);
        let cross = !looks_apart && faces.cross(f, g, kin, &open);
        if !cross {
            GOOD_PAIRS.put(faces.pair(f, g, kin), (), 1);
        }
        cross
    });
    for (&(f, g), _) in pairs.iter().zip(crossing).filter(|(_, cross)| *cross) {
        let (a, b) = (shell_of[f].min(shell_of[g]), shell_of[f].max(shell_of[g]));
        if a == b {
            d.push(Defect::FacesCross { a: f, b: g });
        } else if !d.contains(&Defect::ShellsTouch { a, b }) {
            d.push(Defect::ShellsTouch { a, b });
        }
    }
    // Containment of lumps and voids.
    let shell_point = |sh: ShellId| -> Option<DVec3> {
        let f = s.shells[sh].faces[0];
        let c = &charts[f];
        c.interior().first().map(|&uv| c.surface.eval(uv))
    };
    let inside_shell = |sh: ShellId, p: DVec3| -> Option<bool> {
        let fs = &s.shells[sh].faces;
        let cs: Vec<&FaceChart> = fs.iter().map(|&f| &*charts[f]).collect();
        let bs: Vec<Aabb> = fs.iter().map(|&f| boxes[f]).collect();
        let bbox = bs
            .iter()
            .copied()
            .reduce(|a, b| Aabb::new(a.min.min(b.min), a.max.max(b.max)))?;
        point_in(&cs, &bs, &bbox, p)
    };
    let in_lump = |l: usize, p: DVec3| -> Option<bool> {
        let shells = &s.lumps[l].shells;
        if !inside_shell(shells[0], p)? {
            return Some(false);
        }
        for &v in &shells[1..] {
            if inside_shell(v, p)? {
                return Some(false);
            }
        }
        Some(true)
    };
    for (i, lump) in s.lumps.iter().enumerate() {
        let Some(p) = shell_point(lump.shells[0]) else {
            continue;
        };
        for j in 0..s.lumps.len() {
            if j != i && in_lump(j, p) == Some(true) {
                d.push(Defect::LumpsOverlap {
                    a: i.min(j),
                    b: i.max(j),
                });
            }
        }
        for &v in &lump.shells[1..] {
            if let Some(q) = shell_point(v) {
                if inside_shell(lump.shells[0], q) == Some(false) {
                    d.push(Defect::VoidOutside { shell: v });
                }
            }
        }
    }
    d.dedup();
    d
}

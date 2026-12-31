// SPDX-License-Identifier: AGPL-3.0-or-later
//! Remove Face and Replace Face: faces taken out of a solid and the gap
//! healed by the neighbouring faces extended, or faces replaced by a
//! surface (docs/design/remove-face.md).
//!
//! The defeaturing tools. The result is the solid as if the faces had
//! never been made: a boss, a pocket, a hole or a round taken away, the
//! faces around them carried on over the place they held.
//!
//! **Strips first.** A round or chamfer along an edge (a chain of them)
//! is a strip between two faces: [`crate::shell::remove_faces`] collapses
//! it topologically and refits the two neighbours where they meet. When a
//! connected group of faces is a strip, that is the result.
//!
//! **Gaps by volume.** Any other group (a boss with its top and rounds, a
//! pocket, a hole, a corner blend) is healed with booleans. Let `R` be the
//! group, `N` the faces that share an edge with it, `Hn` the material side
//! of the surface of `n ∈ N`, and `L` a box around `R` with a margin.
//!
//! - Where `R` lies inside every `Hn` (a round on a convex edge, a pocket
//!   or a hole), the healed solid fills `R`'s gap: the lumps of
//!   `L ∩ ⋂Hn − S` that hold a piece of `R` and touch no face of `L` are
//!   added to `S`.
//! - Where `R` lies outside every `Hn` (a boss, a rib, a round in a concave
//!   corner), the lumps of `S ∩ L ∩ ⋂¬Hn` that hold a piece of `R` and touch
//!   no face of `L` are taken away.
//! - A group that is neither is tried both ways.
//!
//! A lump that touches `L` is not closed by the neighbours: the faces
//! cannot be removed, and such a group is refused. Groups are healed
//! one after the other.
//!
//! **Replace Face** is the same with a sheet: the gap between the faces
//! and the sheet, inside the neighbours' half-spaces, is filled where the
//! sheet lies outside the solid and cut where it lies inside.
//!
//! Half-spaces: a plane by a split with a large square ([`plane_cutter`]);
//! a cylinder, cone, sphere or torus by its finite solid (the one of
//! Up to Surface, [`crate::up_to`]). Free-form neighbours are refused.

#[cfg(test)]
mod tests;

mod run_on;
pub use run_on::replace_faces_run_on;

use crate::boolean::split::{plane_cutter, split, Keep, SplitError};
use crate::boolean::{boolean, BooleanError, BooleanResult, History, Operand, Operation};
use crate::brep::{BodyKind, FaceId, Solid};
use crate::check::{check_solid, Defect};
use crate::geom::Frame;
use crate::intersect::signed_distance;
use crate::primitive::{make_box, make_cone, make_cylinder, make_sphere, make_torus};
use crate::surface::Surface;
use crate::tess::tessellate;
use crate::tol;
use glam::DVec3;
use std::fmt;

/// Where a face of the healed solid comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HealedFace {
    /// A face of the input (`modified` when its boundary changed: an
    /// extended neighbour, a face split or merged).
    Input { face: FaceId, modified: bool },
    /// A new face on the surface of the input face `neighbour`, carried on
    /// over the gap (not joined to the neighbour itself).
    Extended { neighbour: FaceId },
    /// A piece of face `face` of the replacing sheet.
    Replacing { face: FaceId },
}

/// The healed solid. Passes [`check_solid`].
#[derive(Clone, Debug, PartialEq)]
pub struct Healed {
    pub solid: Solid,
    /// Where every face of `solid` comes from (same indices).
    pub faces: Vec<HealedFace>,
    /// Input faces that were not asked for and are gone too (a hole in a
    /// removed boss's top, faces inside the healed gap).
    pub also_removed: Vec<FaceId>,
}

/// Why faces could not be removed or replaced. Variants name input faces.
#[derive(Clone, Debug, PartialEq)]
pub enum DefeatureError {
    NoFaces,
    UnknownFace(FaceId),
    /// Every face of a lump was asked for: nothing would be left to heal
    /// with.
    AllFaces,
    /// The replacing element is not a sheet.
    SheetKind,
    InvalidInput(Vec<Defect>),
    /// A neighbour on a surface whose half-space cannot be made (free-form).
    UnsupportedSurface {
        face: FaceId,
        what: &'static str,
    },
    /// The neighbours, extended, do not close over the faces.
    DoesNotClose {
        faces: Vec<FaceId>,
    },
    /// The replacing sheet does not cover the faces.
    NotCovered {
        faces: Vec<FaceId>,
    },
    /// Faces were asked for and are still there after the heal.
    Kept {
        faces: Vec<FaceId>,
    },
    Boolean(BooleanError),
    InvalidResult(Vec<Defect>),
}

impl From<BooleanError> for DefeatureError {
    fn from(e: BooleanError) -> Self {
        DefeatureError::Boolean(e)
    }
}

impl fmt::Display for DefeatureError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            DefeatureError::NoFaces => write!(f, "no faces"),
            DefeatureError::UnknownFace(face) => write!(f, "face {face} is not in the solid"),
            DefeatureError::AllFaces => write!(f, "every face of the solid is selected"),
            DefeatureError::SheetKind => write!(f, "the replacing element is not a surface"),
            DefeatureError::InvalidInput(d) => write!(f, "invalid input ({} defects)", d.len()),
            DefeatureError::UnsupportedSurface { face, what } => {
                write!(f, "face {face}: {what} cannot be extended")
            }
            DefeatureError::DoesNotClose { faces } => {
                write!(
                    f,
                    "the neighbours of faces {faces:?} do not close over them"
                )
            }
            DefeatureError::NotCovered { faces } => {
                write!(f, "the surface does not cover faces {faces:?}")
            }
            DefeatureError::Kept { faces } => write!(f, "faces {faces:?} could not be removed"),
            DefeatureError::Boolean(e) => write!(f, "{e}"),
            DefeatureError::InvalidResult(d) => {
                write!(f, "the result is not a valid solid ({} defects)", d.len())
            }
        }
    }
}

impl std::error::Error for DefeatureError {}

/// `solid` without the faces `remove`: each connected group healed by its
/// neighbours extended (module documentation). Passes [`check_solid`].
pub fn remove_faces(solid: &Solid, remove: &[FaceId]) -> Result<Healed, DefeatureError> {
    crate::diag::refused(
        module_path!(),
        "remove_faces",
        remove_in(&with_flat_planes(solid), remove),
    )
}

/// `solid` with the faces `faces` replaced by the sheet `sheet`: the
/// neighbours of the faces run up to the sheet. The material lies on the
/// side of the sheet the faces' inside lies on, or the other with
/// `reverse` (the orientation arrow). Passes [`check_solid`].
pub fn replace_faces(
    solid: &Solid,
    faces: &[FaceId],
    sheet: &Solid,
    reverse: bool,
) -> Result<Healed, DefeatureError> {
    crate::diag::refused(
        module_path!(),
        "replace_faces",
        replace_in(&with_flat_planes(solid), faces, sheet, reverse),
    )
}

/// What [`remove_lumps`] leaves: the solid of the kept lumps, and for
/// every face of it the face of the input it is.
#[derive(Clone, Debug)]
pub struct Lumps {
    pub solid: Solid,
    pub faces: Vec<FaceId>,
}

/// `solid` without the lumps that hold a face of `remove`; with faces in
/// `keep`, also without the lumps that hold none of them (Remove
/// Lump: faces to remove, faces to keep). A lump named in both is refused
/// (`Kept`), and so is removing every lump (`AllFaces`).
pub fn remove_lumps(
    solid: &Solid,
    remove: &[FaceId],
    keep: &[FaceId],
) -> Result<Lumps, DefeatureError> {
    if remove.is_empty() && keep.is_empty() {
        return Err(DefeatureError::NoFaces);
    }
    if let Some(&f) = remove.iter().chain(keep).find(|&&f| f >= solid.faces.len()) {
        return Err(DefeatureError::UnknownFace(f));
    }
    if solid.kind() != Some(BodyKind::Solid) {
        return Err(DefeatureError::SheetKind);
    }
    let lump_of = |f: FaceId| {
        solid.lumps.iter().position(|l| {
            l.shells
                .iter()
                .any(|&sh| solid.shells[sh].faces.contains(&f))
        })
    };
    let gone: Vec<usize> = remove.iter().filter_map(|&f| lump_of(f)).collect();
    let wanted: Vec<usize> = keep.iter().filter_map(|&f| lump_of(f)).collect();
    let both: Vec<FaceId> = keep
        .iter()
        .copied()
        .filter(|&f| lump_of(f).is_some_and(|l| gone.contains(&l)))
        .collect();
    if !both.is_empty() {
        return Err(DefeatureError::Kept { faces: both });
    }
    let kept: Vec<usize> = (0..solid.lumps.len())
        .filter(|l| !gone.contains(l) && (wanted.is_empty() || wanted.contains(l)))
        .collect();
    if kept.is_empty() {
        return Err(DefeatureError::AllFaces);
    }
    let (out, faces) = crate::up_to::lumps_of(solid, &kept);
    check_solid(&out).map_err(DefeatureError::InvalidResult)?;
    Ok(Lumps { solid: out, faces })
}

/// The side of `sheet` the material of `solid` lies on when `faces` are
/// replaced by it (before any reverse): the side opposite to the faces'
/// outward normals, as seen from the sheet.
pub fn material_side(solid: &Solid, faces: &[FaceId], sheet: &Solid) -> Option<Keep> {
    let samples = samples(solid, faces);
    let mut vote = 0.0;
    for (p, n) in samples {
        // The sheet's normal at the point nearest to the face sample.
        let (best, _) = sheet.faces.iter().fold((None, f64::MAX), |(b, d), face| {
            let (uv, q) = face.surface.closest(p);
            let dist = p.distance(q);
            if q.is_finite() && dist < d {
                let mut sn = face.surface.normal(uv);
                if face.reversed {
                    sn = -sn;
                }
                (Some(sn), dist)
            } else {
                (b, d)
            }
        });
        if let Some(sn) = best {
            vote += sn.dot(n);
        }
    }
    if vote.abs() <= tol::ANGULAR {
        None
    } else if vote > 0.0 {
        // The sheet faces out where the faces do: the material behind it.
        Some(Keep::Back)
    } else {
        Some(Keep::Front)
    }
}

// ---------------------------------------------------------------------------
// Tagged solids: every face knows which wall or input face it lies on.

/// What a face of an intermediate solid lies on.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Tag {
    /// A face of the solid being healed (index in that solid).
    Input(FaceId),
    /// The surface of wall `k` (a neighbour's surface or the sheet).
    Wall(usize),
    /// A face of the clipping box or a cap of a finite surface solid.
    Aux,
}

#[derive(Clone, Debug)]
struct Tagged {
    solid: Solid,
    /// For every face: what it lies on, and everything merged into it.
    tags: Vec<Vec<Tag>>,
}

impl Tagged {
    fn new(solid: Solid, tag: impl Fn(FaceId) -> Tag) -> Tagged {
        let tags = (0..solid.faces.len()).map(|f| vec![tag(f)]).collect();
        Tagged { solid, tags }
    }

    fn from_history(solid: Solid, history: &History, a: &Tagged, b: &Tagged) -> Tagged {
        let of = |op: Operand, f: FaceId| match op {
            Operand::A => a.tags[f].clone(),
            Operand::B => b.tags[f].clone(),
        };
        let tags = history
            .faces
            .iter()
            .map(|o| {
                let mut t = of(o.source.operand, o.source.face);
                for m in &o.merged {
                    t.extend(of(m.operand, m.face));
                }
                t
            })
            .collect();
        Tagged { solid, tags }
    }

    /// The faces of lump `l`.
    fn lump_faces(&self, l: usize) -> Vec<FaceId> {
        self.solid.lumps[l]
            .shells
            .iter()
            .flat_map(|&s| self.solid.shells[s].faces.iter().copied())
            .collect()
    }

    /// The lumps `keep` alone.
    fn lumps(&self, keep: &[usize]) -> Tagged {
        let (solid, map) = crate::up_to::lumps_of(&self.solid, keep);
        let tags = map.iter().map(|&f| self.tags[f].clone()).collect();
        Tagged { solid, tags }
    }
}

/// `a op b` with tags; `None` when nothing is left.
fn op(operation: Operation, a: &Tagged, b: &Tagged) -> Result<Option<Tagged>, BooleanError> {
    Ok(match boolean(operation, &a.solid, &b.solid)? {
        BooleanResult::Empty => None,
        BooleanResult::Solid { solid, history } => {
            Some(Tagged::from_history(solid, &history, a, b))
        }
    })
}

/// A wall: a surface whose one side is the material.
#[derive(Clone, Debug)]
enum Wall {
    /// The surface of a face; the material lies against the face's
    /// outward normal.
    Face { surface: Surface, reversed: bool },
    /// A sheet; the material lies on side `keep`.
    Sheet { sheet: Solid, keep: Keep },
}

/// `region` cut by wall `k`, keeping the material side (`material`) or the
/// other side. `None` when nothing is left.
fn clip(
    region: &Tagged,
    walls: &[Wall],
    k: usize,
    material: bool,
    owner: FaceId,
) -> Result<Option<Tagged>, DefeatureError> {
    match &walls[k] {
        Wall::Face { surface, reversed } => {
            // Outward normal of the face: the surface normal, turned when
            // the face is reversed. The material is behind it.
            let sign = if *reversed { -1.0 } else { 1.0 };
            match surface {
                Surface::Plane(pl) => {
                    let n = pl.normal() * sign;
                    let cutter = plane_cutter(pl.origin, n, &region.solid).ok_or(
                        DefeatureError::UnsupportedSurface {
                            face: owner,
                            what: "plane",
                        },
                    )?;
                    let keep = if material { Keep::Back } else { Keep::Front };
                    split_tagged(region, &cutter, keep, k, |p| {
                        let d = (p - pl.origin).dot(n);
                        if material {
                            d < 0.0
                        } else {
                            d > 0.0
                        }
                    })
                }
                Surface::Cylinder(_)
                | Surface::Cone(_)
                | Surface::Sphere(_)
                | Surface::Torus(_) => {
                    let finite = finite_solid(surface, &region.solid).ok_or(
                        DefeatureError::UnsupportedSurface {
                            face: owner,
                            what: "surface",
                        },
                    )?;
                    let finite = Tagged::new(finite.clone(), |f| {
                        if same_kind(&finite.faces[f].surface, surface) {
                            Tag::Wall(k)
                        } else {
                            Tag::Aux
                        }
                    });
                    // Inside the surface's solid is behind its normal: the
                    // material of a face that is not reversed.
                    let inside = material != *reversed;
                    let operation = if inside {
                        Operation::Intersect
                    } else {
                        Operation::Subtract
                    };
                    Ok(op(operation, region, &finite)?)
                }
                Surface::Extrusion(_) => Err(DefeatureError::UnsupportedSurface {
                    face: owner,
                    what: "extruded spline",
                }),
                Surface::Sweep(_) => Err(DefeatureError::UnsupportedSurface {
                    face: owner,
                    what: "fillet surface",
                }),
                Surface::Bspline(_) => Err(DefeatureError::UnsupportedSurface {
                    face: owner,
                    what: "free-form surface",
                }),
            }
        }
        Wall::Sheet { sheet, keep } => {
            let keep = if material { *keep } else { keep.other() };
            let side = |p: DVec3| crate::boolean::split::side_of(sheet, p) == Some(keep);
            split_tagged(region, sheet, keep, k, side)
        }
    }
}

/// `solid` with every flat B-spline face (the planes of a trimmed-surface
/// IGES or STEP file, a dead solid) on its plane: faces keep their ids,
/// edges and sides, and the heal's half-spaces and booleans meet planes.
fn with_flat_planes(solid: &Solid) -> std::borrow::Cow<'_, Solid> {
    if !solid
        .faces
        .iter()
        .any(|f| flat_bspline(&f.surface).is_some())
    {
        return std::borrow::Cow::Borrowed(solid);
    }
    let mut s = solid.clone();
    for f in &mut s.faces {
        if let Some(pl) = flat_bspline(&f.surface) {
            f.surface = Surface::Plane(pl);
        }
    }
    std::borrow::Cow::Owned(s)
}

/// The plane of a B-spline surface whose control points all lie on one
/// plane (the surface then lies on it), with the surface's normal.
fn flat_bspline(surface: &Surface) -> Option<crate::geom::Plane> {
    let Surface::Bspline(b) = surface else {
        return None;
    };
    let [[u0, u1], [v0, v1]] = b.domain();
    let mid = glam::DVec2::new(0.5 * (u0 + u1), 0.5 * (v0 + v1));
    let origin = b.eval(mid);
    let n = b.normal(mid).try_normalize()?;
    let size = b
        .points()
        .iter()
        .map(|p| p.distance(origin))
        .fold(1.0, f64::max);
    if b.points()
        .iter()
        .any(|p| (*p - origin).dot(n).abs() > tol::LINEAR.max(1e-9 * size))
    {
        return None;
    }
    let du = b.d1(mid)[0];
    let x = (du - n * du.dot(n)).try_normalize()?;
    Some(crate::geom::Plane {
        origin,
        x,
        y: n.cross(x),
    })
}

/// `region` split by `cutter`, side `keep`; the cutter's faces tagged wall
/// `k`. A cutter that misses the region keeps all of it or nothing, as
/// `kept` says of a point of it.
fn split_tagged(
    region: &Tagged,
    cutter: &Solid,
    keep: Keep,
    k: usize,
    kept: impl Fn(DVec3) -> bool,
) -> Result<Option<Tagged>, DefeatureError> {
    match split(&region.solid, cutter, keep) {
        Ok(s) => {
            let b = Tagged::new(cutter.clone(), |_| Tag::Wall(k));
            Ok(Some(Tagged::from_history(s.body, &s.history, region, &b)))
        }
        Err(SplitError::NoIntersection) => {
            let p = inner_point(&region.solid);
            Ok(p.filter(|p| kept(*p)).map(|_| region.clone()))
        }
        Err(SplitError::Empty) => Ok(None),
        Err(SplitError::NotThrough) => Err(DefeatureError::NotCovered { faces: Vec::new() }),
        Err(SplitError::Boolean(e)) => Err(DefeatureError::Boolean(e)),
        Err(_) => Err(DefeatureError::NotCovered { faces: Vec::new() }),
    }
}

/// A point inside `solid`: the centre of a triangle of its mesh moved a
/// little inwards.
fn inner_point(solid: &Solid) -> Option<DVec3> {
    let mesh = tessellate(solid);
    let (lo, hi) = mesh.bounds()?;
    let step = 1e-3 * (hi - lo).length();
    mesh.tris.iter().find_map(|t| {
        let c = (t.p[0] + t.p[1] + t.p[2]) / 3.0;
        let p = c - t.normal * step;
        crate::boolean::point_in_solid(solid, p)
            .unwrap_or(false)
            .then_some(p)
    })
}

fn same_kind(a: &Surface, b: &Surface) -> bool {
    std::mem::discriminant(a) == std::mem::discriminant(b)
}

/// The finite solid of a cylinder, cone, sphere or torus reaching past
/// every corner of the box around `around`.
fn finite_solid(surface: &Surface, around: &Solid) -> Option<Solid> {
    let (lo, hi) = bounds(around)?;
    let corners: Vec<DVec3> = (0..8)
        .map(|k| {
            DVec3::new(
                if k & 1 == 0 { lo.x } else { hi.x },
                if k & 2 == 0 { lo.y } else { hi.y },
                if k & 4 == 0 { lo.z } else { hi.z },
            )
        })
        .collect();
    let spread = 0.1 * (hi - lo).length() + 1.0;
    let along = |f: &Frame| {
        corners
            .iter()
            .map(|p| (*p - f.origin).dot(f.z))
            .fold((f64::MAX, f64::MIN), |(a, b), v| (a.min(v), b.max(v)))
    };
    match surface {
        Surface::Cylinder(c) => {
            let (v0, v1) = along(&c.frame);
            let (v0, v1) = (v0 - spread, v1 + spread);
            let frame = Frame {
                origin: c.frame.origin + c.frame.z * v0,
                ..c.frame
            };
            make_cylinder(&frame, c.radius, v1 - v0).ok()
        }
        Surface::Cone(c) => {
            let (v0, v1) = along(&c.frame);
            let (v0, v1) = (v0 - spread, v1 + spread);
            let apex = c.apex_v();
            let (v0, v1) = if c.half_angle > 0.0 {
                (v0.max(apex), v1)
            } else {
                (v0, v1.min(apex))
            };
            if v1 - v0 <= tol::LINEAR {
                return None;
            }
            let r = |v: f64| {
                let r = c.radius_at(v);
                if r <= 2.0 * tol::LINEAR {
                    0.0
                } else {
                    r
                }
            };
            let (v0, v1) = (
                if r(v0) == 0.0 { apex } else { v0 },
                if r(v1) == 0.0 { apex } else { v1 },
            );
            let frame = Frame {
                origin: c.frame.origin + c.frame.z * v0,
                ..c.frame
            };
            make_cone(&frame, r(v0), r(v1), v1 - v0).ok()
        }
        Surface::Sphere(s) => make_sphere(&s.frame, s.radius).ok(),
        Surface::Torus(t) => make_torus(&t.frame, t.major, t.minor).ok(),
        _ => None,
    }
}

/// The box around `solid`'s mesh (curved faces through their facets).
fn bounds(solid: &Solid) -> Option<(DVec3, DVec3)> {
    let mesh = tessellate(solid);
    let (lo, hi) = mesh.bounds()?;
    let pts = solid.vertices.iter();
    Some(pts.fold((lo, hi), |(l, h), p| (l.min(*p), h.max(*p))))
}

/// The box around faces `faces` of `solid`.
fn faces_bounds(solid: &Solid, faces: &[FaceId]) -> Option<(DVec3, DVec3)> {
    let mesh = tessellate(solid);
    let mut out: Option<(DVec3, DVec3)> = None;
    for t in mesh
        .tris
        .iter()
        .filter(|t| faces.contains(&(t.face as usize)))
    {
        for p in t.p {
            out = Some(match out {
                None => (p, p),
                Some((l, h)) => (l.min(p), h.max(p)),
            });
        }
    }
    for &f in faces {
        for ce in solid.faces[f].loops.iter().flatten() {
            let e = &solid.edges[ce.edge];
            for v in [e.start, e.end] {
                let p = solid.vertices[v];
                out = Some(match out {
                    None => (p, p),
                    Some((l, h)) => (l.min(p), h.max(p)),
                });
            }
        }
    }
    out
}

/// Interior sample points of `faces` with the faces' outward normals.
fn samples(solid: &Solid, faces: &[FaceId]) -> Vec<(DVec3, DVec3)> {
    let mesh = tessellate(solid);
    let mut out = Vec::new();
    for &f in faces {
        let face = &solid.faces[f];
        let tris: Vec<_> = mesh.tris.iter().filter(|t| t.face as usize == f).collect();
        // A handful spread over the face.
        let step = (tris.len() / 8).max(1);
        for t in tris.iter().step_by(step) {
            let c = (t.p[0] + t.p[1] + t.p[2]) / 3.0;
            let (uv, q) = face.surface.closest(c);
            if !q.is_finite() {
                continue;
            }
            let mut n = face.surface.normal(uv);
            if face.reversed {
                n = -n;
            }
            out.push((q, n));
        }
    }
    out
}

/// The box `[lo, hi]` as a solid, faces tagged [`Tag::Aux`].
fn box_solid(lo: DVec3, hi: DVec3) -> Option<Tagged> {
    let d = hi - lo;
    let frame = Frame {
        origin: lo,
        ..Frame::WORLD
    };
    let s = make_box(&frame, d.x, d.y, d.z).ok()?;
    Some(Tagged::new(s, |_| Tag::Aux))
}

/// The faces that share an edge with `group` and are not in it.
fn neighbours(solid: &Solid, group: &[FaceId]) -> Vec<FaceId> {
    let mut out = Vec::new();
    for &f in group {
        for ce in solid.faces[f].loops.iter().flatten() {
            for g in solid.edge_faces(ce.edge) {
                if !group.contains(&g) && !out.contains(&g) {
                    out.push(g);
                }
            }
        }
    }
    out
}

/// The connected groups of `faces` (sharing an edge).
fn groups(solid: &Solid, faces: &[FaceId]) -> Vec<Vec<FaceId>> {
    let mut left: Vec<FaceId> = faces.to_vec();
    let mut out = Vec::new();
    while let Some(first) = left.pop() {
        let mut group = vec![first];
        let mut k = 0;
        while k < group.len() {
            let f = group[k];
            let touching: Vec<FaceId> = solid.faces[f]
                .loops
                .iter()
                .flatten()
                .flat_map(|ce| solid.edge_faces(ce.edge))
                .collect();
            left.retain(|g| {
                if touching.contains(g) {
                    group.push(*g);
                    false
                } else {
                    true
                }
            });
            k += 1;
        }
        group.sort_unstable();
        out.push(group);
    }
    out.sort();
    out
}

/// Which way a group's gap goes.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum Gap {
    /// Inside every neighbour's half-space: material is added.
    Fill,
    /// Outside every one: material is taken away.
    Cut,
    Both,
}

fn gap_kind(solid: &Solid, group: &[FaceId], walls: &[Wall]) -> Gap {
    let mut inside = 0;
    let mut outside = 0;
    for (p, _) in samples(solid, group) {
        let mut all_in = true;
        let mut all_out = true;
        for w in walls {
            if let Wall::Face { surface, reversed } = w {
                let d = signed_distance(surface, p) * if *reversed { -1.0 } else { 1.0 };
                if d > -10.0 * tol::LINEAR {
                    all_in = false;
                }
                if d < 10.0 * tol::LINEAR {
                    all_out = false;
                }
            }
        }
        if all_in {
            inside += 1;
        } else if all_out {
            outside += 1;
        }
    }
    match (inside > 0, outside > 0) {
        (true, false) => Gap::Fill,
        (false, true) => Gap::Cut,
        _ => Gap::Both,
    }
}

/// Whether most of `points` lie on the material side of face wall `w`
/// (behind its outward normal); a sheet wall counts as material.
fn on_material_side(points: &[(DVec3, DVec3)], w: &Wall) -> bool {
    let Wall::Face { surface, reversed } = w else {
        return true;
    };
    let sign = if *reversed { -1.0 } else { 1.0 };
    let (mut inside, mut outside) = (0, 0);
    for (p, _) in points {
        let d = signed_distance(surface, *p) * sign;
        if d < -10.0 * tol::LINEAR {
            inside += 1;
        } else if d > 10.0 * tol::LINEAR {
            outside += 1;
        }
    }
    inside >= outside
}

/// The lumps of `x` that hold a piece of a face in `group` and no face of
/// the box: the gap closed by the walls.
fn gap_lumps(x: &Tagged, group: &[FaceId]) -> Option<Tagged> {
    let keep: Vec<usize> = (0..x.solid.lumps.len())
        .filter(|&l| {
            let faces = x.lump_faces(l);
            let tags = || faces.iter().flat_map(|&f| x.tags[f].iter());
            let holds = tags().any(|t| matches!(t, Tag::Input(f) if group.contains(f)));
            let open = tags().any(|t| *t == Tag::Aux);
            holds && !open
        })
        .collect();
    (!keep.is_empty()).then(|| x.lumps(&keep))
}

/// One group healed: `cur` with the gap of `group` filled or cut, the
/// walls given.
fn heal_group(
    cur: &Tagged,
    group: &[FaceId],
    walls: &[Wall],
    owners: &[FaceId],
    gap: Gap,
    extra: &[DVec3],
) -> Result<Tagged, DefeatureError> {
    let (mut lo, mut hi) = faces_bounds(&cur.solid, group).ok_or(DefeatureError::DoesNotClose {
        faces: group.to_vec(),
    })?;
    for p in extra {
        lo = lo.min(*p);
        hi = hi.max(*p);
    }
    let pad = DVec3::splat(0.5 * (hi - lo).max_element() + 1.0);
    let (lo, hi) = (lo - pad, hi + pad);
    let region = box_solid(lo, hi).ok_or(DefeatureError::DoesNotClose {
        faces: group.to_vec(),
    })?;
    let not_closed = || DefeatureError::DoesNotClose {
        faces: group.to_vec(),
    };
    let mut out = cur.clone();
    let mut changed = false;
    if matches!(gap, Gap::Fill | Gap::Both) {
        let mut p = Some(region.clone());
        for (k, &owner) in owners.iter().enumerate().take(walls.len()) {
            p = match p {
                Some(r) => clip(&r, walls, k, true, owner)?,
                None => None,
            };
        }
        if let Some(p) = p {
            if let Some(x) = op(Operation::Subtract, &p, &out)? {
                if let Some(g) = gap_lumps(&x, group) {
                    out = op(Operation::Unite, &out, &g)?.ok_or_else(not_closed)?;
                    changed = true;
                }
            }
        }
    }
    if matches!(gap, Gap::Cut | Gap::Both) {
        let mut q = Some(region);
        for (k, &owner) in owners.iter().enumerate().take(walls.len()) {
            q = match q {
                Some(r) => clip(&r, walls, k, false, owner)?,
                None => None,
            };
        }
        if let Some(q) = q {
            // The group's faces as they are in `out` now.
            if let Some(x) = op(Operation::Intersect, &out, &q)? {
                if let Some(g) = gap_lumps(&x, group) {
                    out = op(Operation::Subtract, &out, &g)?.ok_or(DefeatureError::AllFaces)?;
                    changed = true;
                }
            }
        }
    }
    if !changed {
        return Err(not_closed());
    }
    Ok(out)
}

/// Check every id and the input.
fn checked_input(solid: &Solid, faces: &[FaceId]) -> Result<(), DefeatureError> {
    if faces.is_empty() {
        return Err(DefeatureError::NoFaces);
    }
    if let Some(&f) = faces.iter().find(|&&f| f >= solid.faces.len()) {
        return Err(DefeatureError::UnknownFace(f));
    }
    check_solid(solid).map_err(DefeatureError::InvalidInput)?;
    Ok(())
}

/// The healed solid with provenance against the original input.
struct Run {
    cur: Tagged,
    /// For every face of `cur`: where it comes from in the original input.
    origin: Vec<HealedFace>,
}

impl Run {
    fn new(solid: &Solid) -> Run {
        Run {
            cur: Tagged::new(solid.clone(), Tag::Input),
            origin: (0..solid.faces.len())
                .map(|face| HealedFace::Input {
                    face,
                    modified: false,
                })
                .collect(),
        }
    }

    /// The current faces that are the original faces `faces`.
    fn current(&self, faces: &[FaceId]) -> Vec<FaceId> {
        (0..self.origin.len())
            .filter(|&i| matches!(self.origin[i], HealedFace::Input { face, .. } if faces.contains(&face)))
            .collect()
    }

    /// `healed` (from `cur`, tagged by current faces and the walls) made
    /// current.
    fn adopt(&mut self, healed: Tagged, walls: &[Option<FaceId>]) {
        let origin = healed
            .tags
            .iter()
            .map(|tags| {
                let first = tags[0];
                let modified = tags.len() > 1;
                match first {
                    Tag::Input(f) => match self.origin[f] {
                        HealedFace::Input { face, modified: m } => HealedFace::Input {
                            face,
                            modified: m || modified,
                        },
                        other => other,
                    },
                    Tag::Wall(k) => match walls[k] {
                        Some(n) => match self.origin[n] {
                            HealedFace::Input { face, .. } => {
                                HealedFace::Extended { neighbour: face }
                            }
                            other => other,
                        },
                        None => HealedFace::Replacing { face: 0 },
                    },
                    Tag::Aux => HealedFace::Extended {
                        neighbour: usize::MAX,
                    },
                }
            })
            .collect();
        let tags = (0..healed.solid.faces.len())
            .map(|f| vec![Tag::Input(f)])
            .collect();
        self.cur = Tagged {
            solid: healed.solid,
            tags,
        };
        self.origin = origin;
    }

    /// Marks the current faces that were one of `beside` before the last step;
    /// `from`: which face each of them was.
    fn changed(&mut self, from: &[FaceId], beside: &[FaceId]) {
        for (origin, was) in self.origin.iter_mut().zip(from) {
            if let HealedFace::Input { modified, .. } = origin {
                *modified |= beside.contains(was);
            }
        }
    }

    /// The result, checked: no asked face left, no box face, valid.
    fn finish(self, input: &Solid, asked: &[FaceId]) -> Result<Healed, DefeatureError> {
        let mut kept: Vec<FaceId> = self
            .origin
            .iter()
            .filter_map(|o| match o {
                HealedFace::Input { face, .. } if asked.contains(face) => Some(*face),
                _ => None,
            })
            .collect();
        kept.sort_unstable();
        kept.dedup();
        if !kept.is_empty() {
            return Err(DefeatureError::Kept { faces: kept });
        }
        if self
            .origin
            .iter()
            .any(|o| matches!(o, HealedFace::Extended { neighbour } if *neighbour == usize::MAX))
        {
            return Err(DefeatureError::DoesNotClose {
                faces: asked.to_vec(),
            });
        }
        check_solid(&self.cur.solid).map_err(DefeatureError::InvalidResult)?;
        if self.cur.solid.kind() != Some(BodyKind::Solid) {
            return Err(DefeatureError::AllFaces);
        }
        let present: Vec<FaceId> = self
            .origin
            .iter()
            .filter_map(|o| match o {
                HealedFace::Input { face, .. } => Some(*face),
                HealedFace::Extended { neighbour } => Some(*neighbour),
                HealedFace::Replacing { .. } => None,
            })
            .collect();
        let also_removed = (0..input.faces.len())
            .filter(|f| !asked.contains(f) && !present.contains(f))
            .collect();
        Ok(Healed {
            solid: self.cur.solid,
            faces: self.origin,
            also_removed,
        })
    }
}

fn remove_in(solid: &Solid, remove: &[FaceId]) -> Result<Healed, DefeatureError> {
    checked_input(solid, remove)?;
    let mut asked = remove.to_vec();
    asked.sort_unstable();
    asked.dedup();
    if asked.len() >= solid.faces.len() {
        return Err(DefeatureError::AllFaces);
    }
    let mut run = Run::new(solid);
    for group in groups(solid, &asked) {
        // A strip (a round or chamfer chain): collapsed exactly.
        let cur_group = run.current(&group);
        if cur_group.is_empty() {
            continue;
        }
        let beside = neighbours(&run.cur.solid, &cur_group);
        if let Ok(r) = crate::shell::remove_faces(&run.cur.solid, &cur_group) {
            if check_solid(&r.solid).is_ok() {
                let healed = Tagged {
                    tags: r.faces.iter().map(|&f| vec![Tag::Input(f)]).collect(),
                    solid: r.solid,
                };
                run.adopt(healed, &[]);
                // They ran on over the gap, or lost the loop the faces stood in.
                run.changed(&r.faces, &beside);
                continue;
            }
        }
        let nb = beside;
        if nb.is_empty() {
            return Err(DefeatureError::AllFaces);
        }
        let walls: Vec<Wall> = nb
            .iter()
            .map(|&n| Wall::Face {
                surface: run.cur.solid.faces[n].surface.clone(),
                reversed: run.cur.solid.faces[n].reversed,
            })
            .collect();
        let gap = gap_kind(&run.cur.solid, &cur_group, &walls);
        let healed = heal_group(&run.cur, &cur_group, &walls, &nb, gap, &[])?;
        let wall_owner: Vec<Option<FaceId>> = nb.iter().map(|&n| Some(n)).collect();
        run.adopt(healed, &wall_owner);
    }
    let healed = run.finish(solid, &asked)?;
    Ok(healed)
}

fn replace_in(
    solid: &Solid,
    faces: &[FaceId],
    sheet: &Solid,
    reverse: bool,
) -> Result<Healed, DefeatureError> {
    checked_input(solid, faces)?;
    if sheet.kind() != Some(BodyKind::Sheet) {
        return Err(DefeatureError::SheetKind);
    }
    let mut asked = faces.to_vec();
    asked.sort_unstable();
    asked.dedup();
    if asked.len() >= solid.faces.len() {
        return Err(DefeatureError::AllFaces);
    }
    let keep = material_side(solid, &asked, sheet).ok_or(DefeatureError::NotCovered {
        faces: asked.clone(),
    })?;
    let keep = if reverse { keep.other() } else { keep };
    let mut run = Run::new(solid);
    // The sheet's points near the faces widen the box: the gap reaches to
    // the sheet.
    let (flo, fhi) = faces_bounds(solid, &asked).ok_or(DefeatureError::NoFaces)?;
    let reach = 0.5 * (fhi - flo).max_element();
    let extra: Vec<DVec3> = tessellate(sheet)
        .tris
        .iter()
        .flat_map(|t| t.p)
        .filter(|p| {
            let c = p.clamp(flo, fhi);
            p.distance(c) <= reach.max(1.0) * 4.0
        })
        .collect();
    for group in groups(solid, &asked) {
        let cur_group = run.current(&group);
        if cur_group.is_empty() {
            continue;
        }
        let nb = neighbours(&run.cur.solid, &cur_group);
        if nb.is_empty() {
            return Err(DefeatureError::AllFaces);
        }
        let mut walls: Vec<Wall> = nb
            .iter()
            .map(|&n| Wall::Face {
                surface: run.cur.solid.faces[n].surface.clone(),
                reversed: run.cur.solid.faces[n].reversed,
            })
            .collect();
        walls.push(Wall::Sheet {
            sheet: sheet.clone(),
            keep,
        });
        let mut owners = nb.clone();
        owners.push(usize::MAX);
        let healed =
            heal_replace(&run.cur, &cur_group, &walls, &owners, &extra).map_err(|e| match e {
                DefeatureError::NotCovered { .. } => DefeatureError::NotCovered {
                    faces: asked.clone(),
                },
                e => e,
            })?;
        let mut wall_owner: Vec<Option<FaceId>> = nb.iter().map(|&n| Some(n)).collect();
        wall_owner.push(None);
        run.adopt(healed, &wall_owner);
    }
    let mut healed = run.finish(solid, &asked)?;
    // Faces on the sheet: their sheet face by position.
    let mesh = tessellate(&healed.solid);
    for (i, o) in healed.faces.iter_mut().enumerate() {
        if let HealedFace::Replacing { face } = o {
            let c = mesh
                .tris
                .iter()
                .find(|t| t.face as usize == i)
                .map(|t| (t.p[0] + t.p[1] + t.p[2]) / 3.0);
            if let Some(c) = c {
                *face = (0..sheet.faces.len())
                    .min_by(|&a, &b| {
                        let d = |f: usize| c.distance(sheet.faces[f].surface.closest(c).1);
                        d(a).total_cmp(&d(b))
                    })
                    .unwrap_or(0);
            }
        }
    }
    if !healed
        .faces
        .iter()
        .any(|o| matches!(o, HealedFace::Replacing { .. }))
    {
        return Err(DefeatureError::NotCovered { faces: asked });
    }
    Ok(healed)
}

/// Replace: the gap between the faces and the sheet filled where the sheet
/// lies outside, cut where it lies inside.
fn heal_replace(
    cur: &Tagged,
    group: &[FaceId],
    walls: &[Wall],
    owners: &[FaceId],
    extra: &[DVec3],
) -> Result<Tagged, DefeatureError> {
    let (mut lo, mut hi) = faces_bounds(&cur.solid, group).ok_or(DefeatureError::NoFaces)?;
    for p in extra {
        lo = lo.min(*p);
        hi = hi.max(*p);
    }
    let pad = DVec3::splat(0.1 * (hi - lo).max_element() + 1.0);
    let region = box_solid(lo - pad, hi + pad).ok_or(DefeatureError::NoFaces)?;
    let sheet = walls.len() - 1;
    // The column over the faces: on the side of every neighbour the faces
    // lie on. That is the material side across a convex edge (the walls
    // of a block under its top) and the other side across a concave one
    // (the upright of an L bracket beside its foot's top).
    let points = samples(&cur.solid, group);
    let mut column = Some(region);
    for k in 0..sheet {
        let material = on_material_side(&points, &walls[k]);
        column = match column {
            Some(r) => clip(&r, walls, k, material, owners[k])?,
            None => None,
        };
    }
    let column = column.ok_or(DefeatureError::NotCovered { faces: Vec::new() })?;
    let below = clip(&column, walls, sheet, true, usize::MAX)?;
    let above = clip(&column, walls, sheet, false, usize::MAX)?;
    let mut out = cur.clone();
    let mut changed = false;
    if let Some(below) = below {
        if let Some(x) = op(Operation::Subtract, &below, &out)? {
            if let Some(g) = gap_lumps(&x, group) {
                out = op(Operation::Unite, &out, &g)?.ok_or(DefeatureError::AllFaces)?;
                changed = true;
            }
        }
    }
    if let Some(above) = above {
        if let Some(x) = op(Operation::Intersect, &out, &above)? {
            if let Some(g) = gap_lumps(&x, group) {
                out = op(Operation::Subtract, &out, &g)?.ok_or(DefeatureError::AllFaces)?;
                changed = true;
            }
        }
    }
    if !changed {
        return Err(DefeatureError::NotCovered { faces: Vec::new() });
    }
    Ok(out)
}

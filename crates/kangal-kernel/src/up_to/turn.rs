// SPDX-License-Identifier: AGPL-3.0-or-later
//! Up to a surface, or up to the next face, for a profile that turns about
//! an axis: the kernel side of a Shaft or Groove with a limit
//! (docs/design/revolve.md §8).
//!
//! Every point of the profile runs on a circle about the axis. A surface
//! stops it where the circle first crosses it. The caller turns the profile
//! past the last of these places and before the first place where any point
//! meets the surface again ([`TurnLimit::far`]); within that turn each
//! circle crosses once, so the part of the tool on the start's side of the
//! surface is the answer ([`TurnLimit::trim`]). A plane through the axis is
//! met by all points at one angle and needs no cut ([`TurnStop::At`]).
//!
//! What was not foreseen shows in the result and is refused: a piece of the
//! far end left (a point that is not stopped), a piece away from the start
//! (a point stopped twice).

use super::{finite_solid, half_space, lumps_of, TrimFace, Trimmed, UpToError};
use crate::boolean::{intersect, subtract, BooleanResult, FaceOrigin, Operand};
use crate::brep::{FaceId, Solid};
use crate::check::check_solid;
use crate::geom::Plane;
use crate::intersect::signed_distance;
use crate::surface::Surface;
use crate::tess::tessellate;
use crate::tol;
use glam::{DQuat, DVec3};
use std::f64::consts::TAU;

/// Steps of a full turn in which crossings are looked for.
const STEPS: f64 = 720.0;
/// The least turn (radians) between the last crossing and the next one.
const CLEAR: f64 = 1e-5;

/// A turn about the line through `origin` along the unit vector `dir`,
/// right-handed when `sense` is 1 and the other way when it is -1.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Turn {
    pub origin: DVec3,
    pub dir: DVec3,
    pub sense: f64,
    /// The largest angle there is room for (radians).
    pub most: f64,
}

impl Turn {
    /// `p` after turning by `angle`.
    pub fn point(&self, p: DVec3, angle: f64) -> DVec3 {
        let turn = DQuat::from_axis_angle(self.dir, self.sense * angle);
        self.origin + turn * (p - self.origin)
    }

    fn radius(&self, p: DVec3) -> f64 {
        (p - self.origin).cross(self.dir).length()
    }

    /// The way a point at `p` moves.
    fn way(&self, p: DVec3) -> DVec3 {
        let along = self.dir.cross(p - self.origin) * self.sense;
        along.normalize_or_zero()
    }

    /// The angles below `most` at which `p` crosses `surface`, at most two.
    fn crossings(&self, surface: &Surface, p: DVec3) -> Vec<f64> {
        let side = |angle: f64| signed_distance(surface, self.point(p, angle)) > 0.0;
        let count = (self.most / TAU * STEPS).ceil().max(1.0) as usize;
        let mut out = Vec::new();
        let (mut before, mut was) = (0.0, side(0.0));
        for k in 1..=count {
            let angle = self.most * k as f64 / count as f64;
            let is = side(angle);
            if is != was {
                out.push(bisected(before, angle, |a| side(a) == is));
                if out.len() == 2 {
                    break;
                }
            }
            (before, was) = (angle, is);
        }
        out
    }
}

/// Where `past` begins to hold between `from` and `to`.
fn bisected(mut from: f64, mut to: f64, past: impl Fn(f64) -> bool) -> f64 {
    for _ in 0..60 {
        let middle = 0.5 * (from + to);
        if past(middle) {
            to = middle;
        } else {
            from = middle;
        }
    }
    0.5 * (from + to)
}

/// How a surface stops a turning profile.
#[derive(Clone, Debug, PartialEq)]
pub enum TurnStop {
    /// Every point at this angle: a plane through the axis.
    At(f64),
    Trim(TurnLimit),
}

/// A surface that stops the points of a profile at different angles.
#[derive(Clone, Debug, PartialEq)]
pub struct TurnLimit {
    surface: Surface,
    /// The profile starts where the surface's distance is negative.
    inside: bool,
    last: f64,
    far: f64,
}

impl TurnLimit {
    /// The angle by which the last point is stopped.
    pub fn last(&self) -> f64 {
        self.last
    }

    /// How far the tool given to [`Self::trim`] must turn.
    pub fn far(&self) -> f64 {
        self.far
    }
}

/// Where `surface` stops the profile with the boundary points `outline`.
pub fn turn_stop(surface: &Surface, turn: &Turn, outline: &[DVec3]) -> Result<TurnStop, UpToError> {
    match surface {
        Surface::Plane(_)
        | Surface::Cylinder(_)
        | Surface::Cone(_)
        | Surface::Sphere(_)
        | Surface::Torus(_) => {}
        Surface::Extrusion(_) => return Err(UpToError::Unsupported("extruded spline")),
        Surface::Sweep(_) => return Err(UpToError::Unsupported("fillet or chamfer surface")),
        Surface::Bspline(_) => return Err(UpToError::Unsupported("free-form surface")),
    }
    let turning: Vec<DVec3> = outline
        .iter()
        .copied()
        .filter(|p| turn.radius(*p) > tol::LINEAR)
        .collect();
    if turning.is_empty() || !(turn.most > 0.0) {
        return Err(UpToError::BadInput("profile"));
    }
    let through_axis = matches!(surface, Surface::Plane(p)
        if p.normal().dot(turn.dir).abs() <= tol::ANGULAR
            && signed_distance(surface, turn.origin).abs() <= tol::LINEAR);
    let start = |p: &DVec3| signed_distance(surface, *p);
    // A point on the axis stays: it must be on the start's side for good.
    let on_side: &[DVec3] = if through_axis { &turning } else { outline };
    let inside = if on_side.iter().all(|p| start(p) < -tol::LINEAR) {
        true
    } else if on_side.iter().all(|p| start(p) > tol::LINEAR) {
        false
    } else {
        return Err(UpToError::Crosses);
    };
    let (mut last, mut again) = (0.0f64, turn.most);
    for p in &turning {
        let met = turn.crossings(surface, *p);
        let first = *met.first().ok_or(UpToError::NotCovered)?;
        last = last.max(first);
        again = again.min(met.get(1).copied().unwrap_or(turn.most));
    }
    if through_axis {
        return Ok(TurnStop::At(last));
    }
    if again - last <= 2.0 * CLEAR {
        return Err(UpToError::Again);
    }
    Ok(TurnStop::Trim(TurnLimit {
        surface: surface.clone(),
        inside,
        last,
        far: 0.5 * (last + again),
    }))
}

/// The ends of a turned tool: the faces where it starts and where it stops.
#[derive(Clone, Copy, Debug)]
pub struct Ends<'a> {
    pub start: &'a [FaceId],
    pub far: &'a [FaceId],
}

impl TurnLimit {
    /// `tool`, the profile turned by [`Self::far`], cut where its points are
    /// stopped. Passes [`check_solid`].
    pub fn trim(&self, tool: &Solid, ends: Ends) -> Result<Trimmed, UpToError> {
        check_solid(tool).map_err(UpToError::InvalidInput)?;
        let (lo, hi) = tessellate(tool)
            .bounds()
            .ok_or(UpToError::BadInput("empty tool"))?;
        let corners = super::box_corners(lo, hi);
        let (other, cut) = match &self.surface {
            Surface::Plane(p) => {
                let near = facing(p, self.inside);
                let half = half_space(&near, &corners);
                let cut = intersect(tool, &half)?;
                (half, cut)
            }
            surface => {
                let s = finite_solid(surface, &corners)?;
                let cut = if self.inside {
                    intersect(tool, &s)?
                } else {
                    subtract(tool, &s)?
                };
                (s, cut)
            }
        };
        let limit = |f: FaceId| match (&self.surface, &other.faces[f].surface) {
            (Surface::Plane(p), Surface::Plane(q)) => {
                (q.origin - p.origin).dot(p.normal()).abs() <= tol::LINEAR
                    && q.normal().cross(p.normal()).length() <= tol::ANGULAR
            }
            (_, Surface::Plane(_)) => false,
            _ => true,
        };
        let BooleanResult::Solid { solid, history } = cut else {
            return Err(UpToError::Crosses);
        };
        let kept: Vec<usize> = (0..solid.lumps.len()).collect();
        if !kept
            .iter()
            .all(|&l| starts(&solid, &history.faces, l, ends.start))
        {
            return Err(UpToError::Again);
        }
        traced(solid, &history.faces, ends.far, limit)
    }
}

/// The plane `p` with its normal away from the side the profile starts on
/// (`inside`: behind it).
fn facing(p: &Plane, inside: bool) -> Plane {
    if inside {
        return *p;
    }
    Plane {
        x: p.y,
        y: p.x,
        ..*p
    }
}

/// Does lump `l` have a piece of one of the start faces of the tool?
fn starts(solid: &Solid, origins: &[FaceOrigin], l: usize, start: &[FaceId]) -> bool {
    let mut faces = solid.lumps[l]
        .shells
        .iter()
        .flat_map(|&s| &solid.shells[s].faces);
    faces.any(|&f| {
        let source = origins[f].source;
        source.operand == Operand::A && start.contains(&source.face)
    })
}

/// `solid` with the origin of every face, refused when a piece of the far
/// end is left, or a face of the other operand that is no limit.
fn traced(
    solid: Solid,
    origins: &[FaceOrigin],
    far: &[FaceId],
    limit: impl Fn(FaceId) -> bool,
) -> Result<Trimmed, UpToError> {
    let mut faces = Vec::with_capacity(solid.faces.len());
    for origin in origins {
        let source = origin.source;
        faces.push(match source.operand {
            Operand::A if far.contains(&source.face) => return Err(UpToError::NotCovered),
            Operand::A => TrimFace::Tool(source.face),
            Operand::B if limit(source.face) => TrimFace::Limit,
            Operand::B => return Err(UpToError::NotCovered),
        });
    }
    if !faces.contains(&TrimFace::Limit) {
        return Err(UpToError::NotCovered);
    }
    check_solid(&solid).map_err(UpToError::InvalidResult)?;
    Ok(Trimmed { solid, faces })
}

/// `tool`, the profile turned as far as there is room, up to the next face
/// of `body` each point meets: into the material for a tool that is added
/// (`adds`), out of it for one that is removed.
pub fn up_to_next(
    tool: &Solid,
    ends: Ends,
    body: &Solid,
    turn: &Turn,
    adds: bool,
) -> Result<Trimmed, UpToError> {
    check_solid(tool).map_err(UpToError::InvalidInput)?;
    let cut = if adds {
        subtract(tool, body)?
    } else {
        intersect(tool, body)?
    };
    let BooleanResult::Solid { solid, history } = cut else {
        return Err(UpToError::Crosses);
    };
    let near: Vec<usize> = (0..solid.lumps.len())
        .filter(|&l| starts(&solid, &history.faces, l, ends.start))
        .collect();
    if near.is_empty() {
        return Err(UpToError::Crosses);
    }
    let (kept, of) = lumps_of(&solid, &near);
    let from_body = |f: usize| history.faces[of[f]].source.operand == Operand::B;
    if meets_again(&kept, turn, from_body) {
        return Err(UpToError::Again);
    }
    let origins: Vec<FaceOrigin> = of.iter().map(|&f| history.faces[f].clone()).collect();
    traced(kept, &origins, ends.far, |_| true)
}

/// Does a turning point enter the piece `kept` through a face of the body?
/// Then it left the piece before, and the piece reaches it round something
/// that stopped it.
fn meets_again(kept: &Solid, turn: &Turn, from_body: impl Fn(usize) -> bool) -> bool {
    tessellate(kept).tris.iter().any(|t| {
        let face = t.face as usize;
        if !from_body(face) {
            return false;
        }
        let f = &kept.faces[face];
        let uv = f.surface.project((t.p[0] + t.p[1] + t.p[2]) / 3.0);
        f.normal(uv).dot(turn.way(f.surface.eval(uv))) < -1e-4
    })
}

#[cfg(test)]
#[path = "tests_turn.rs"]
mod tests;

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Round pipes: their radii, the faces of their bore, and the line of a solid
//! that is a run of pipe with bends.
//!
//! A run has faces of cylinders and of rings about one line, two of each piece
//! with the same two radii, and two flat ends. From the first end each piece
//! goes on where the one before it ended.

use super::shape::BarShape;
use super::stretch::{Run, Stretch, Turn};
use glam::DVec3;
use kangal_geom::brep::{FaceId, Solid};
use kangal_geom::geom::Mesh;
use kangal_geom::surface::Surface;
use kangal_shell::Profile;
use std::f64::consts::TAU;

/// Radii and places that differ by this part of the pipe's radius are the same.
const SAME: f64 = 1e-4;
/// Directions that differ by this much are the same.
const TURNED: f64 = 1e-4;

/// A round pipe.
#[derive(Clone, Debug, PartialEq)]
pub struct Tube {
    /// Radii, mm.
    pub outer: f64,
    pub inner: f64,
    /// The faces what is inside lies on.
    pub bore: Vec<FaceId>,
}

/// Two radii and nothing else: the outer and the inner one, and the faces of the
/// inner.
fn two_radii(round: &[(FaceId, f64)]) -> Option<Tube> {
    let outer = round.iter().map(|r| r.1).reduce(f64::max)?;
    let inner = round.iter().map(|r| r.1).reduce(f64::min)?;
    let same = |a: f64, b: f64| (a - b).abs() < SAME * outer;
    let fits = round.iter().all(|r| same(r.1, outer) || same(r.1, inner));
    if !fits || same(outer, inner) || inner <= 0.0 {
        return None;
    }
    let bore = round.iter().filter(|r| same(r.1, inner));
    Some(Tube {
        outer,
        inner,
        bore: bore.map(|r| r.0).collect(),
    })
}

/// The pipe a straight bar along `d` from `first` is, if it is one.
pub(super) fn tube_of(
    solid: &Solid,
    ends: &[Vec<FaceId>; 2],
    first: DVec3,
    d: DVec3,
) -> Option<Tube> {
    let mut round = Vec::new();
    for (n, face) in solid.faces.iter().enumerate() {
        if ends.iter().any(|end| end.contains(&n)) {
            continue;
        }
        let Surface::Cylinder(c) = &face.surface else {
            return None;
        };
        let off = first - c.frame.origin;
        let is_about = off.reject_from(c.frame.z).length() < 10.0 * SAME * c.radius;
        if !is_about || c.frame.z.cross(d).length() > TURNED {
            return None;
        }
        round.push((n, c.radius));
    }
    two_radii(&round)
}

/// The corners of the triangles of some faces.
fn corners<'a>(skin: &'a Mesh, faces: &'a [FaceId]) -> impl Iterator<Item = DVec3> + 'a {
    let own = skin
        .tris
        .iter()
        .filter(|t| faces.contains(&(t.face as usize)));
    own.flat_map(|t| t.p)
}

/// What is left of the outer skin while the line is followed.
struct Pieces<'a> {
    solid: &'a Solid,
    skin: &'a Mesh,
    /// The faces of the outer skin not used yet.
    left: Vec<FaceId>,
    /// How far apart the same places may be, mm.
    near: f64,
}

impl Pieces<'_> {
    /// `from` moved onto the line of the piece it is the beginning of.
    fn onto(&self, from: DVec3) -> DVec3 {
        let own = self
            .left
            .iter()
            .filter_map(|f| match &self.solid.faces[*f].surface {
                Surface::Cylinder(c) => {
                    let off = from - c.frame.origin;
                    Some(c.frame.origin + off.project_onto(c.frame.z))
                }
                Surface::Torus(t) => {
                    let arm = (from - t.frame.origin).reject_from(t.frame.z);
                    Some(t.frame.origin + arm.normalize_or_zero() * t.major)
                }
                _ => None,
            });
        let nearest = own.min_by(|a, b| a.distance(from).total_cmp(&b.distance(from)));
        nearest
            .filter(|p| p.distance(from) < self.near)
            .unwrap_or(from)
    }

    /// Takes the piece that goes on at `from` along `d`.
    fn next(&mut self, from: DVec3, d: DVec3) -> Option<Stretch> {
        let first = self.left.iter().find_map(|f| self.on(*f, from, d))?;
        let own: Vec<FaceId> = (self.left.iter().copied())
            .filter(|f| self.on(*f, from, d) == Some(first))
            .collect();
        // Two straight pieces on one line are told apart by their reach.
        let reach = |f: FaceId| {
            let far = corners(self.skin, std::slice::from_ref(&f)).map(|p| first.part(from, d, p));
            far.fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), v| {
                (l.min(v), h.max(v))
            })
        };
        let slack = first.slack(self.near);
        let mut end = 0.0f64;
        let mut used: Vec<FaceId> = Vec::new();
        loop {
            let before = used.len();
            for f in &own {
                let (low, high) = reach(*f);
                if !used.contains(f) && low < end + slack && high > end - slack {
                    used.push(*f);
                    end = end.max(high);
                }
            }
            if used.len() == before {
                break;
            }
        }
        if end <= slack {
            return None;
        }
        self.left.retain(|f| !used.contains(f));
        Some(first.stretch(from, d, end))
    }

    /// The way of the face `f` when it goes on at `from` along `d`.
    fn on(&self, f: FaceId, from: DVec3, d: DVec3) -> Option<Goes> {
        match &self.solid.faces[f].surface {
            Surface::Cylinder(c) => {
                let off = (from - c.frame.origin).reject_from(c.frame.z).length();
                let is_on = off < self.near && c.frame.z.cross(d).length() < TURNED;
                is_on.then_some(Goes::Straight)
            }
            Surface::Torus(t) => {
                let arm = from - t.frame.origin;
                let is_on = arm.dot(t.frame.z).abs() < self.near
                    && (arm.length() - t.major).abs() < self.near;
                let way = t.frame.z.cross(arm).normalize_or_zero();
                if !is_on || way.cross(d).length() > TURNED {
                    return None;
                }
                let axis = if way.dot(d) > 0.0 {
                    t.frame.z
                } else {
                    -t.frame.z
                };
                Some(Goes::Around {
                    centre: t.frame.origin,
                    axis,
                })
            }
            _ => None,
        }
    }
}

/// How a piece goes on.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Goes {
    Straight,
    Around { centre: DVec3, axis: DVec3 },
}

impl Goes {
    /// How far `p` is along it: mm, or radians.
    fn part(&self, from: DVec3, d: DVec3, p: DVec3) -> f64 {
        match self {
            Goes::Straight => (p - from).dot(d),
            Goes::Around { centre, axis } => {
                let start = (from - *centre).normalize();
                let arm = p - *centre;
                let angle = arm.dot(axis.cross(start)).atan2(arm.dot(start));
                // A little before the start is not once around.
                match angle.rem_euclid(TAU) {
                    a if a > TAU - 0.01 => a - TAU,
                    a => a,
                }
            }
        }
    }

    fn slack(&self, near: f64) -> f64 {
        match self {
            Goes::Straight => near,
            Goes::Around { .. } => 1e-3,
        }
    }

    fn stretch(&self, from: DVec3, d: DVec3, far: f64) -> Stretch {
        match self {
            Goes::Straight => Stretch::straight(from, from + d * far),
            Goes::Around { centre, axis } => {
                let turn = Turn {
                    centre: *centre,
                    axis: *axis,
                    angle: far,
                };
                let mut out = Stretch {
                    from,
                    to: from,
                    turn: Some(turn),
                };
                out.to = out.at(1.0);
                out
            }
        }
    }
}

/// The run of pipe `solid`, whose surface is `skin`, is, bends and all.
pub(super) fn run_of(solid: &Solid, skin: &Mesh) -> Option<BarShape> {
    let (mut flat, mut round) = (Vec::new(), Vec::new());
    for (n, face) in solid.faces.iter().enumerate() {
        match &face.surface {
            Surface::Plane(_) => flat.push(n),
            Surface::Cylinder(c) => round.push((n, c.radius)),
            Surface::Torus(t) => round.push((n, t.minor)),
            _ => return None,
        }
    }
    let [low, high] = <[FaceId; 2]>::try_from(flat).ok()?;
    let tube = two_radii(&round)?;
    // An end is a ring about the line: its middle is that of the box of its rim
    // in its own plane.
    let end = |f: FaceId| -> Option<(DVec3, DVec3)> {
        let plane = solid.faces[f].plane()?;
        let [mut least, mut most] = [[f64::INFINITY; 2], [f64::NEG_INFINITY; 2]];
        for p in corners(skin, &[f]) {
            let own = [plane.x, plane.y].map(|axis| (p - plane.origin).dot(axis));
            for k in 0..2 {
                least[k] = least[k].min(own[k]);
                most[k] = most[k].max(own[k]);
            }
        }
        let [x, y] = [0, 1].map(|k| 0.5 * (least[k] + most[k]));
        let middle = plane.origin + plane.x * x + plane.y * y;
        Some((middle, plane.x.cross(plane.y).normalize()))
    };
    let [(from, out), (to, last)] = [end(low)?, end(high)?];
    // The box of a rim drawn with straight pieces is off by a hundredth.
    let near = 0.02 * tube.outer;
    let bore = &tube.bore;
    let mut pieces = Pieces {
        solid,
        skin,
        left: (round.iter().map(|r| r.0))
            .filter(|f| !bore.contains(f))
            .collect(),
        near,
    };
    let from = pieces.onto(from);
    let mut way = Vec::new();
    let (mut at, mut d) = (from, -out);
    while !pieces.left.is_empty() {
        let own = pieces.next(at, d)?;
        (at, d) = (own.to, own.along(1.0));
        way.push(own);
    }
    if at.distance(to) > 2.0 * near || d.dot(last) < 0.999 {
        return None;
    }
    let section = Profile::Tube {
        diameter: 2.0 * tube.outer,
        wall: tube.outer - tube.inner,
    };
    let section = section.section().ok()?;
    let run = Run(way);
    let way = run.way(&section);
    Some(BarShape {
        ends: [from, at],
        end_faces: [vec![low], vec![high]],
        up: way.ups[0],
        section,
        offset: [0.0; 2],
        notes: Vec::new(),
        way,
        tube: Some(tube),
        run: Some(run),
        skin: skin.clone(),
    })
}

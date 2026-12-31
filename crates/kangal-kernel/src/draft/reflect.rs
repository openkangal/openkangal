// SPDX-License-Identifier: AGPL-3.0-or-later
//! Draft from a reflect line (docs/design/draft_angle.md §1.5): the wall
//! that runs into a round turns about the round until it makes the draft
//! angle with the pulling direction. It stays tangent to the round, which it
//! now leaves at the place where the round itself has that angle, its
//! reflect line: the line that seen along the tilted direction is the edge
//! of the round.

use super::{tangent_at, DraftError, Motion, Profile};
use crate::brep::{FaceId, Solid};
use crate::curve::{Circle, Curve, Line};
use crate::geom::{Frame, Plane};
use crate::intersect::signed_distance;
use crate::surface::{Cone, Surface};
use crate::tol;
use glam::{DVec2, DVec3};
use std::f64::consts::TAU;

/// A face whose normal makes a smaller cosine than this with the pulling
/// direction is a wall; the others are floors and tops.
const WALL: f64 = 0.7;

/// Where a turned wall leaves its round.
#[derive(Clone, Debug)]
pub(super) struct Contact {
    pub wall: FaceId,
    pub round: FaceId,
    curve: Curve,
}

/// A wall turned about a round.
pub(super) struct Turned {
    pub surface: Surface,
    pub motion: Motion,
    pub contact: Contact,
}

/// The walls that run into the faces `rounds` smoothly, each with its round.
pub(super) fn walls(
    solid: &Solid,
    rounds: &[FaceId],
    pull: DVec3,
) -> Result<Vec<(FaceId, FaceId)>, DraftError> {
    let mut out: Vec<(FaceId, FaceId)> = Vec::new();
    for &round in rounds {
        let before = out.len();
        for ce in solid.faces[round].loops.iter().flatten() {
            let edge = &solid.edges[ce.edge];
            if edge.seam {
                continue;
            }
            let p = edge.eval(0.5 * (edge.t0 + edge.t1));
            for wall in solid.edge_faces(ce.edge) {
                let face = &solid.faces[wall];
                let steep = face.normal(face.surface.project(p)).dot(pull).abs() < WALL;
                if rounds.contains(&wall) || !steep || !tangent_at(solid, round, wall, p) {
                    continue;
                }
                match out.iter().find(|x| x.0 == wall) {
                    None => out.push((wall, round)),
                    Some(&(_, other)) if other == round => {}
                    Some(&(_, other)) if one_round(solid, round, other) => {}
                    Some(&(_, other)) => {
                        return Err(DraftError::Unsupported {
                            faces: vec![wall, round, other],
                            what:
                                "the wall runs into two of the rounds: it can turn about one only",
                        })
                    }
                }
            }
        }
        if out.len() == before && !out.iter().any(|x| one_round(solid, x.1, round)) {
            return Err(DraftError::UnsupportedSurface {
                face: round,
                what: "no wall runs smoothly into it, so it has no reflect line to draft from",
            });
        }
    }
    Ok(out)
}

/// Whether two faces are pieces of one round.
fn one_round(solid: &Solid, a: FaceId, b: FaceId) -> bool {
    let line = |f: FaceId| match &solid.faces[f].surface {
        Surface::Cylinder(c) => Some((c.frame.origin, c.frame.z, c.radius)),
        _ => None,
    };
    match (line(a), line(b)) {
        (Some((o, z, r)), Some((p, w, s))) => {
            z.cross(w).length() <= 1e-9
                && (p - o).cross(z).length() <= tol::LINEAR
                && (r - s).abs() <= tol::LINEAR
        }
        _ => a == b,
    }
}

/// `wall` turned about `round` to make `angle` with the unit direction
/// `pull`.
pub(super) fn turned(
    solid: &Solid,
    (wall, round): (FaceId, FaceId),
    angle: f64,
    pull: DVec3,
) -> Result<Turned, DraftError> {
    let made = match (&solid.faces[wall].surface, &solid.faces[round].surface) {
        (Surface::Plane(_), Surface::Cylinder(_)) => plane(solid, wall, round, angle, pull)?,
        (Surface::Cylinder(_) | Surface::Cone(_), Surface::Torus(_) | Surface::Sphere(_)) => {
            cone(solid, wall, round, angle, pull)
        }
        _ => None,
    };
    let (surface, motion, curve) = made.ok_or(DraftError::UnsupportedSurface {
        face: round,
        what: "a wall turns about a straight round beside a flat wall, or about a round turned round the pulling direction",
    })?;
    Ok(Turned {
        surface,
        motion,
        contact: Contact { wall, round, curve },
    })
}

type Made = (Surface, Motion, Curve);

/// A flat wall about the cylinder of a straight round.
fn plane(
    solid: &Solid,
    wall: FaceId,
    round: FaceId,
    angle: f64,
    pull: DVec3,
) -> Result<Option<Made>, DraftError> {
    let Surface::Cylinder(c) = &solid.faces[round].surface else {
        return Ok(None);
    };
    let Some(p) = solid.faces[wall].plane() else {
        return Ok(None);
    };
    let (n, axis) = (p.normal().normalize(), c.frame.z);
    // The normal square to the round's axis that makes the angle with the
    // pulling direction, the one nearest to the wall's.
    let across = pull.reject_from_normalized(axis);
    let reach = across.length();
    if reach <= tol::ANGULAR || (angle.sin() / reach).abs() >= 1.0 {
        return Err(DraftError::Unreachable { face: wall });
    }
    let s = angle.sin() / reach;
    let (a, b) = (across / reach, axis.cross(across / reach));
    let side = if n.dot(b) < 0.0 { -1.0 } else { 1.0 };
    let new = a * s + b * (side * (1.0 - s * s).sqrt());
    let out = if solid.faces[round].reversed {
        -1.0
    } else {
        1.0
    };
    let touch = c.frame.origin + new * (out * c.radius);
    let sigma = if solid.faces[wall].reversed {
        -1.0
    } else {
        1.0
    };
    let surface = Surface::Plane(Plane {
        origin: touch,
        x: axis,
        y: (new * sigma).cross(axis),
    });
    let motion = Motion::Turn {
        point: c.frame.origin,
        axis,
        angle: axis.dot(n.cross(new)).atan2(n.dot(new)),
    };
    let line = Curve::Line(Line {
        origin: touch,
        dir: axis,
    });
    Ok(Some((surface, motion, line)))
}

/// A wall about the pulling direction, about the tube of a round of the same
/// axis.
fn cone(solid: &Solid, wall: FaceId, round: FaceId, angle: f64, pull: DVec3) -> Option<Made> {
    let (frame, major, minor) = match &solid.faces[round].surface {
        Surface::Torus(t) => (t.frame, t.major, t.minor),
        Surface::Sphere(s) => (s.frame, 0.0, s.radius),
        _ => return None,
    };
    let own = match &solid.faces[wall].surface {
        Surface::Cylinder(c) => c.frame,
        Surface::Cone(c) => c.frame,
        _ => return None,
    };
    let o = frame.origin;
    if own.z.cross(pull).length() > 1e-9 {
        return None;
    }
    let before = Profile::of(&solid.faces[wall].surface, o, pull)?;
    // The wall's outward normal in the meridian plane: out of the axis or
    // towards it, and up by the sine of the angle.
    let sigma = if solid.faces[wall].reversed {
        -1.0
    } else {
        1.0
    };
    let new = DVec2::new(sigma * angle.cos(), angle.sin());
    let out = if solid.faces[round].reversed {
        -1.0
    } else {
        1.0
    };
    let touch = DVec2::new(major, 0.0) + new * (out * minor);
    if touch.x <= 10.0 * tol::LINEAR {
        return None;
    }
    let up = own.z.dot(pull).signum();
    let center = o + pull * touch.y;
    let to = -sigma * up * angle;
    let surface = Surface::Cone(Cone {
        frame: Frame {
            origin: center,
            ..own
        },
        radius: touch.x,
        half_angle: to,
    });
    let motion = Motion::Revolve {
        center,
        z: own.z,
        radius: touch.x,
        from: (before.dir.x * up).atan2(before.dir.y),
        to,
    };
    let circle = Curve::Circle(Circle {
        center,
        x: own.x,
        y: own.y,
        radius: touch.x,
    });
    Some((surface, motion, circle))
}

impl Contact {
    /// The new place of a vertex between the wall, its round and the faces
    /// `others`, near `guess`: on the line where the two touch. `None`: the
    /// others do not cross it there.
    pub fn place(&self, guess: DVec3, others: &[FaceId], surfaces: &[Surface]) -> Option<DVec3> {
        let start = self.curve.project(guess);
        let missed = |x: DVec3| {
            let off = others
                .iter()
                .map(|&f| signed_distance(&surfaces[f], x).abs());
            off.fold(0.0, f64::max)
        };
        if missed(self.curve.eval(start)) <= 1e-2 * tol::LINEAR {
            return Some(self.curve.eval(start));
        }
        let h = match &self.curve {
            Curve::Circle(c) => 1e-6 * TAU / c.radius.max(1.0),
            _ => 1e-6,
        };
        // Along the line to the face that crosses it most squarely.
        let slope = |f: FaceId, t: f64| {
            let g = |t: f64| signed_distance(&surfaces[f], self.curve.eval(t));
            (g(t + h) - g(t - h)) / (2.0 * h)
        };
        let most =
            |a: &&FaceId, b: &&FaceId| slope(**a, start).abs().total_cmp(&slope(**b, start).abs());
        let &across = others.iter().max_by(most)?;
        let mut t = start;
        for _ in 0..60 {
            let off = signed_distance(&surfaces[across], self.curve.eval(t));
            if off.abs() <= 1e-3 * tol::LINEAR {
                break;
            }
            t -= off / slope(across, t);
            if !t.is_finite() {
                return None;
            }
        }
        let x = self.curve.eval(t);
        (missed(x) <= 0.1 * tol::LINEAR).then_some(x)
    }
}

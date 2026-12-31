// SPDX-License-Identifier: AGPL-3.0-or-later
//! Skins whose corners close: a stack of layers that shrinks more through its
//! thickness than along it turns its bends further, without any stress
//! (docs/design/composites.md, "Corners that close").
//!
//! With E1 the factor along the skin and E3 the one through it a bend of the
//! turn f and the radius r becomes one of f E1 / E3 and r E3, and lengths become
//! E1 times as long. This is exact, for skins that are bent one way only. The
//! faces are flat ones and round ones that hang together along lines; one of them
//! is held, and the others are turned with it, outwards.

use crate::brep::{Edge, FaceId, Solid};
use crate::check::{check_body, Defect};
use crate::curve::{Circle, Curve, Line};
use crate::deform::{mapped_edge, DeformError};
use crate::geom::{Frame, Plane};
use crate::surface::{Cylinder, Surface};
use crate::tol;
use glam::{DQuat, DVec3};
use std::collections::VecDeque;
use std::f64::consts::{PI, TAU};
use std::fmt;

/// By what factors a skin changes.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Change {
    /// Lengths along the skin.
    pub along: f64,
    /// Lengths through it, so also radii.
    pub through: f64,
    /// The turns of bends.
    pub turn: f64,
}

impl Change {
    /// From strains along and through the skin that come one after the other,
    /// such as that of the heat and that of the resin.
    pub fn of(shares: &[[f64; 2]]) -> Change {
        let product = |k: usize| shares.iter().map(|s| 1.0 + s[k]).product::<f64>();
        let (along, through) = (product(0), product(1));
        Change {
            along,
            through,
            turn: along / through,
        }
    }

    /// With a turn that was measured: a right angle turned further by `by`,
    /// radians.
    pub fn measured(self, by: f64) -> Change {
        Change {
            turn: 1.0 + by / (0.5 * PI),
            ..self
        }
    }

    /// What has to be there for this change to give what is wanted.
    pub fn inverse(self) -> Change {
        Change {
            along: 1.0 / self.along,
            through: 1.0 / self.through,
            turn: 1.0 / self.turn,
        }
    }

    /// And everything `factor` times as large.
    pub fn scaled(self, factor: f64) -> Change {
        Change {
            along: self.along * factor,
            through: self.through * factor,
            ..self
        }
    }

    fn valid(&self) -> bool {
        let sound = |v: f64| v.is_finite() && v > 0.0;
        sound(self.along) && sound(self.through) && sound(self.turn)
    }
}

/// Why a skin cannot be changed so.
#[derive(Clone, Debug, PartialEq)]
pub enum ClosingError {
    BadValue,
    /// The face is neither flat nor round.
    Shape {
        face: FaceId,
    },
    /// A bend goes all the way round, or meets another one across: it cannot
    /// turn without stress.
    NotFree {
        faces: Vec<FaceId>,
    },
    Edge(DeformError),
    InvalidResult(Vec<Defect>),
}

impl fmt::Display for ClosingError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ClosingError::BadValue => write!(f, "a value cannot be used"),
            ClosingError::Shape { face } => {
                write!(f, "face {face} is neither flat nor a part of a cylinder")
            }
            ClosingError::NotFree { faces } => write!(
                f,
                "the bends at faces {faces:?} do not run through from border to border: they \
                 cannot turn freely, and stress stays in the part"
            ),
            ClosingError::Edge(e) => e.fmt(f),
            ClosingError::InvalidResult(d) => write!(f, "{}", crate::check::said(d)),
        }
    }
}

impl std::error::Error for ClosingError {}

/// Where a place of a face goes, and how directions turn there.
#[derive(Clone, Copy, Debug)]
enum Motion {
    /// Turned about `from`, which goes to `to`, and made larger.
    Flat { from: DVec3, to: DVec3, turn: DQuat },
    /// Of a cylinder: its frames before and after; the angles from `x` are
    /// taken nearest to `middle`.
    Round { from: Frame, to: Frame, middle: f64 },
}

/// The angle of `p` about the axis of `f`, from its `x`, nearest to `middle`.
fn angle(f: &Frame, p: DVec3, middle: f64) -> f64 {
    let off = p - f.origin;
    let a = off.dot(f.y).atan2(off.dot(f.x));
    a - TAU * ((a - middle) / TAU).round()
}

impl Motion {
    fn point(&self, p: DVec3, by: &Change) -> DVec3 {
        match self {
            Motion::Flat { from, to, turn } => *to + *turn * (p - *from) * by.along,
            Motion::Round { from, to, middle } => {
                let off = p - from.origin;
                let height = off.dot(from.z);
                let radius = off.reject_from(from.z).length();
                let (s, c) = (angle(from, p, *middle) * by.turn).sin_cos();
                to.origin
                    + to.z * (height * by.along)
                    + (to.x * c + to.y * s) * (radius * by.through)
            }
        }
    }

    fn turned(&self, p: DVec3, by: &Change) -> DQuat {
        match self {
            Motion::Flat { turn, .. } => *turn,
            Motion::Round { from, to, middle } => {
                let a = angle(from, p, *middle);
                let axes = |f: &Frame| glam::DMat3::from_cols(f.x, f.y, f.z);
                let own = axes(to) * axes(from).transpose();
                // What the bend turns further up to there.
                DQuat::from_axis_angle(to.z, a * (by.turn - 1.0)) * DQuat::from_mat3(&own)
            }
        }
    }
}

fn uses(sheet: &Solid) -> Vec<Vec<FaceId>> {
    let mut out = vec![Vec::new(); sheet.edges.len()];
    for (f, face) in sheet.faces.iter().enumerate() {
        for c in face.loops.iter().flatten() {
            if !out[c.edge].contains(&f) {
                out[c.edge].push(f);
            }
        }
    }
    out
}

/// Places on an edge.
fn along(e: &Edge, n: usize) -> impl Iterator<Item = DVec3> + '_ {
    (0..=n).map(move |k| e.eval(e.t0 + (e.t1 - e.t0) * k as f64 / n as f64))
}

/// The range of angles a round face covers from the `x` of its frame, its
/// middle and half its width. `None`: it goes all the way round.
fn range(sheet: &Solid, face: FaceId, frame: &Frame) -> Option<(f64, f64)> {
    let edges = sheet.faces[face].loops.iter().flatten();
    let mut all: Vec<f64> = edges
        .flat_map(|c| along(&sheet.edges[c.edge], 32).collect::<Vec<_>>())
        .map(|p| angle(frame, p, 0.0).rem_euclid(TAU))
        .collect();
    all.sort_by(f64::total_cmp);
    // The largest gap between them is where the face is not.
    let first = *all.first()?;
    let next = all.iter().skip(1).copied().chain([first + TAU]);
    let gap = all.iter().zip(next).map(|(a, b)| (b - a, *a, b));
    let (wide, a, b) = gap.max_by(|x, y| x.0.total_cmp(&y.0))?;
    // Steps of an edge once round are a 32nd of it.
    (wide > 1.5 * TAU / 32.0).then(|| (0.5 * (a + b) + PI, PI - 0.5 * wide))
}

/// How a face moves when the place `p` of it goes to `to`, turned by `turn`.
fn motion(
    sheet: &Solid,
    face: FaceId,
    p: DVec3,
    to: DVec3,
    turn: DQuat,
    by: &Change,
) -> Result<Motion, ClosingError> {
    match &sheet.faces[face].surface {
        Surface::Plane(_) => Ok(Motion::Flat { from: p, to, turn }),
        Surface::Cylinder(c) => {
            let k = c.frame.z;
            let foot = c.frame.origin + k * (p - c.frame.origin).dot(k);
            let free = || ClosingError::NotFree { faces: vec![face] };
            let from = Frame::new(foot, k, p - foot).ok_or_else(free)?;
            let (middle, _) = range(sheet, face, &from).ok_or_else(free)?;
            // The place itself has the angle 0.
            let middle = middle - TAU * (middle / TAU).round();
            let axis = turn * from.x;
            let origin = to - axis * (p.distance(foot) * by.through);
            let to = Frame::new(origin, turn * k, axis).ok_or(ClosingError::BadValue)?;
            Ok(Motion::Round { from, to, middle })
        }
        _ => Err(ClosingError::Shape { face }),
    }
}

/// The outward normal of a face at a place.
fn normal(sheet: &Solid, face: FaceId, p: DVec3) -> DVec3 {
    let own = &sheet.faces[face];
    own.normal(own.surface.project(p)).normalize_or_zero()
}

/// The motions of all faces that hang together with `held`, which stays about a
/// place in its middle.
fn motions(sheet: &Solid, held: FaceId, by: &Change) -> Result<Vec<Motion>, ClosingError> {
    let uses = uses(sheet);
    let rim: Vec<DVec3> = (sheet.faces[held].loops.iter().flatten())
        .flat_map(|c| along(&sheet.edges[c.edge], 8).collect::<Vec<_>>())
        .collect();
    let mean = rim.iter().sum::<DVec3>() / rim.len().max(1) as f64;
    let middle = sheet.faces[held].surface.closest(mean).1;
    let mut out: Vec<Option<Motion>> = vec![None; sheet.faces.len()];
    out[held] = Some(motion(sheet, held, middle, middle, DQuat::IDENTITY, by)?);
    let mut next = VecDeque::from([held]);
    while let Some(a) = next.pop_front() {
        let Some(own) = out[a] else {
            continue;
        };
        for (e, faces) in uses.iter().enumerate() {
            let other = faces.iter().find(|f| **f != a);
            let Some(&b) = other.filter(|_| faces.len() == 2 && faces.contains(&a)) else {
                continue;
            };
            let edge = &sheet.edges[e];
            if out[b].is_some() || !matches!(edge.curve, Curve::Line(_)) {
                continue;
            }
            let p = edge.eval(0.5 * (edge.t0 + edge.t1));
            let dir = (edge.eval(edge.t1) - edge.eval(edge.t0)).normalize_or_zero();
            let (na, nb) = (normal(sheet, a, p), normal(sheet, b, p));
            // A sharp edge is a bend without a radius.
            let sharp = dir.dot(na.cross(nb)).atan2(na.dot(nb));
            let turn = own.turned(p, by);
            let turn = DQuat::from_axis_angle(turn * dir, sharp * (by.turn - 1.0)) * turn;
            out[b] = Some(motion(sheet, b, p, own.point(p, by), turn, by)?);
            next.push_back(b);
        }
    }
    let left: Vec<FaceId> = (0..out.len()).filter(|f| out[*f].is_none()).collect();
    let all: Option<Vec<Motion>> = out.into_iter().collect();
    let all = all.ok_or(ClosingError::NotFree { faces: left })?;
    // Every edge has to go to one place with both of its faces.
    for (e, faces) in uses.iter().enumerate() {
        for w in faces.windows(2) {
            let apart = along(&sheet.edges[e], 8).map(|p| {
                let [a, b] = [w[0], w[1]].map(|f| all[f].point(p, by));
                a.distance(b)
            });
            if apart.fold(0.0, f64::max) > tol::LINEAR {
                return Err(ClosingError::NotFree { faces: w.to_vec() });
            }
        }
    }
    Ok(all)
}

fn surface(s: &Surface, own: &Motion, by: &Change) -> Surface {
    match (s, own) {
        (Surface::Plane(p), Motion::Flat { turn, .. }) => Surface::Plane(Plane {
            origin: own.point(p.origin, by),
            x: *turn * p.x,
            y: *turn * p.y,
        }),
        (Surface::Cylinder(c), Motion::Round { to, .. }) => Surface::Cylinder(Cylinder {
            frame: *to,
            radius: c.radius * by.through,
        }),
        _ => s.clone(),
    }
}

/// An edge with the motion of one of its faces: lines and arcs stay such.
fn edge(e: &Edge, own: &Motion, by: &Change) -> Result<Edge, ClosingError> {
    let (a, b) = (own.point(e.eval(e.t0), by), own.point(e.eval(e.t1), by));
    // The lines on a cylinder run along it.
    if matches!(e.curve, Curve::Line(_)) {
        return Ok(Edge {
            curve: Curve::Line(Line::through(a, b)),
            t0: 0.0,
            t1: a.distance(b),
            ..e.clone()
        });
    }
    match (&e.curve, own) {
        (Curve::Circle(c), Motion::Flat { turn, .. }) => Ok(Edge {
            curve: Curve::Circle(Circle {
                center: own.point(c.center, by),
                x: *turn * c.x,
                y: *turn * c.y,
                radius: c.radius * by.along,
            }),
            ..e.clone()
        }),
        (Curve::Circle(c), Motion::Round { from, to, .. })
            if c.normal().cross(from.z).length() < 1e-9 =>
        {
            let height = (c.center - from.origin).dot(from.z);
            let center = to.origin + to.z * (height * by.along);
            let x = (a - center).normalize_or_zero();
            let way = c.normal().dot(from.z).signum();
            Ok(Edge {
                curve: Curve::Circle(Circle {
                    center,
                    x,
                    y: (to.z * way).cross(x),
                    radius: c.radius * by.through,
                }),
                t0: 0.0,
                t1: (e.t1 - e.t0) * by.turn,
                ..e.clone()
            })
        }
        _ => {
            let curve = mapped_edge(e, &|p| own.point(p, by)).map_err(ClosingError::Edge)?;
            Ok(Edge { curve, ..e.clone() })
        }
    }
}

/// `sheet` after the change `by`, the face `held` staying where it is. Vertex,
/// edge and face `i` are those of `sheet`.
pub fn changed(sheet: &Solid, by: &Change, held: FaceId) -> Result<Solid, ClosingError> {
    if !by.valid() || held >= sheet.faces.len() {
        return Err(ClosingError::BadValue);
    }
    let all = motions(sheet, held, by)?;
    let mut out = sheet.clone();
    for (face, own) in out.faces.iter_mut().zip(&all) {
        face.surface = surface(&face.surface, own, by);
    }
    for (e, faces) in uses(sheet).iter().enumerate() {
        let Some(&f) = faces.first() else {
            continue;
        };
        let old = &sheet.edges[e];
        out.edges[e] = edge(old, &all[f], by)?;
        out.vertices[old.start] = all[f].point(sheet.vertices[old.start], by);
        out.vertices[old.end] = all[f].point(sheet.vertices[old.end], by);
    }
    check_body(&out).map_err(ClosingError::InvalidResult)?;
    Ok(out)
}

/// The largest angle a round face of `sheet` turns by, or a sharp edge, radians;
/// 0 without any.
pub fn largest_turn(sheet: &Solid) -> f64 {
    let round = (0..sheet.faces.len()).filter_map(|f| match &sheet.faces[f].surface {
        Surface::Cylinder(c) => range(sheet, f, &c.frame).map(|r| 2.0 * r.1),
        _ => None,
    });
    let sharp = uses(sheet)
        .into_iter()
        .enumerate()
        .filter_map(|(e, faces)| {
            let [a, b] = faces[..] else {
                return None;
            };
            let edge = &sheet.edges[e];
            let p = edge.eval(0.5 * (edge.t0 + edge.t1));
            let (na, nb) = (normal(sheet, a, p), normal(sheet, b, p));
            Some(na.angle_between(nb)).filter(|a| a.is_finite())
        });
    round.chain(sharp).fold(0.0, f64::max)
}

#[cfg(test)]
#[path = "closing_tests.rs"]
mod tests;

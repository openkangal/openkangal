// SPDX-License-Identifier: AGPL-3.0-or-later
//! Surface Pattern: a surface or curve repeated in rows, round an axis, at
//! points or along a curve, one result (docs/design/surface-options.md §9a).

use super::*;
use glam::{DMat3, DQuat, DVec3};
use kangal_kernel::brep::{BodyKind, Solid};
use kangal_kernel::transform::Transform;
use serde::{Deserialize, Serialize};
use std::f64::consts::{FRAC_PI_6, TAU};

/// The most copies of one pattern.
pub const MAX_COPIES: u32 = 2000;

/// The ways of a pattern that are neither rows nor round an axis.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub enum PatternBy {
    /// A copy at each of `points`.
    Points,
    /// Copies along `curve`.
    Curve,
}

/// `element` repeated: the element itself is the first of the copies.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct SurfacePattern {
    /// A surface or a curve of a geometrical set, or a sketch.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub element: Option<Reference>,
    /// Round an axis; else in rows.
    #[serde(default)]
    pub round: bool,
    /// The direction of a row, or the axis.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction: Option<Reference>,
    /// The other way of the direction or the turn.
    #[serde(default)]
    pub reversed: bool,
    /// How many, the element counted; parameter `Instances`.
    pub count: u32,
    /// mm; parameter `Spacing` (rows).
    pub spacing: f64,
    /// Radians; parameter `Angle` (round), unless `whole_turn`.
    pub angle: f64,
    /// Round: spread evenly over the whole turn.
    #[serde(default)]
    pub whole_turn: bool,
    /// A second direction of rows; absent: one row.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub direction2: Option<Reference>,
    /// Parameters `Instances2` and `Spacing2`.
    pub count2: u32,
    pub spacing2: f64,
    /// Every other row moved by half a step.
    #[serde(default)]
    pub staggered: bool,
    /// At points or along a curve; absent: as `round` says.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub by: Option<PatternBy>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub points: Vec<Reference>,
    /// The point of the element that comes to lie on each of `points`;
    /// absent: the first of them, where the element itself stands.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub anchor: Option<Reference>,
    /// The element goes with the point that runs along the curve from its
    /// start (`reversed`: its end), by `spacing`, or with `whole_turn`
    /// spread evenly over all of it.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub curve: Option<Reference>,
    /// Along a curve: the copies turn as it does.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub turning: bool,
    /// Copies left out, by their number (the element is 1).
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub left_out: Vec<u32>,
}

impl SurfacePattern {
    /// Its references, in the order of the boxes.
    pub fn references(&self) -> impl Iterator<Item = &Reference> {
        [&self.element, &self.direction, &self.direction2]
            .into_iter()
            .flatten()
            .chain(&self.points)
            .chain([&self.anchor, &self.curve].into_iter().flatten())
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        [&mut self.element, &mut self.direction, &mut self.direction2]
            .into_iter()
            .flatten()
            .chain(&mut self.points)
            .chain([&mut self.anchor, &mut self.curve].into_iter().flatten())
    }

    /// Copy `n` left out, or taken in again; the element itself stays.
    pub fn toggle(&mut self, n: u32) {
        if n < 2 {
            return;
        }
        match self.left_out.iter().position(|&x| x == n) {
            Some(i) => {
                self.left_out.remove(i);
            }
            None => {
                self.left_out.push(n);
                self.left_out.sort_unstable();
            }
        }
    }
}

impl Default for SurfacePattern {
    fn default() -> SurfacePattern {
        SurfacePattern {
            element: None,
            round: false,
            direction: None,
            reversed: false,
            count: 3,
            spacing: 20.0,
            angle: FRAC_PI_6,
            whole_turn: false,
            direction2: None,
            count2: 3,
            spacing2: 20.0,
            staggered: false,
            by: None,
            points: Vec::new(),
            anchor: None,
            curve: None,
            turning: false,
            left_out: Vec::new(),
        }
    }
}

/// The motions to each of the points; the element's own place first.
fn to_points(
    doc: &Document,
    built: &Build,
    def: &SurfacePattern,
    body_of: BodyOf,
) -> Result<Vec<Transform>, Failure> {
    let mut points = Vec::new();
    for r in &def.points {
        let mut geo = Geo::default();
        wf::gather(doc, built, body_of, r, &mut geo)?;
        if geo.points.is_empty() || !geo.curves.is_empty() || geo.has_surfaces() {
            return Err("err_ref_not_point".into());
        }
        points.extend(geo.points);
    }
    let anchor = match &def.anchor {
        Some(r) => wf::point(doc, built, body_of, r)?,
        None => *points.first().ok_or("err_gsd_missing")?,
    };
    let mut moves = vec![DVec3::ZERO];
    for p in points {
        // Two at one place would hide each other.
        if moves.iter().all(|m| m.distance(p - anchor) > 1e-6) {
            moves.push(p - anchor);
        }
    }
    if moves.len() > MAX_COPIES as usize {
        return Err("err_pattern_many".into());
    }
    Ok(moves.into_iter().map(Transform::translation).collect())
}

/// Steps per copy in which the turn of a curve is followed: from one tangent
/// to the next by the shortest way, so that a copy does not roll about it.
const TURN_STEPS: usize = 16;

/// The motions along the curve; the element's own place first.
fn along_curve(
    doc: &Document,
    built: &Build,
    def: &SurfacePattern,
    body_of: BodyOf,
) -> Result<Vec<Transform>, Failure> {
    let r = def.curve.as_ref().ok_or("err_gsd_missing")?;
    let chain = crate::law::Chain::gather(doc, built, body_of, r)?;
    let (long, n) = (chain.length(), def.count.max(1));
    if n > MAX_COPIES {
        return Err("err_pattern_many".into());
    }
    let step = match (def.whole_turn, chain.closed()) {
        _ if n == 1 => 0.0,
        (true, true) => long / f64::from(n),
        (true, false) => long / f64::from(n - 1),
        (false, _) => def.spacing,
    };
    let last = step * f64::from(n - 1);
    if n > 1 && step < 1e-6 {
        return Err("err_surface_pattern_spacing".into());
    }
    if last > long * (1.0 + 1e-9) {
        return Err("err_pattern_curve_short".into());
    }
    let at = |s: f64| {
        let (p, d, _) = chain.at(if def.reversed { long - s } else { s });
        (p, d.normalize_or_zero())
    };
    let (start, mut tangent) = at(0.0);
    let mut turn = DQuat::IDENTITY;
    let mut out = Vec::with_capacity(n as usize);
    for k in 0..n {
        if def.turning && k > 0 {
            for j in 1..=TURN_STEPS {
                let part = f64::from(k - 1) + j as f64 / TURN_STEPS as f64;
                let next = at(step * part).1;
                turn = (DQuat::from_rotation_arc(tangent, next) * turn).normalize();
                tangent = next;
            }
        }
        let p = at(step * f64::from(k)).0;
        let motion = Transform::from_parts(DMat3::from_quat(turn), p - turn * start);
        out.push(motion.ok_or("err_gsd_failed")?);
    }
    Ok(out)
}

/// Where the copies go, the element's own place first; those left out are
/// among them.
fn places(
    doc: &Document,
    built: &Build,
    def: &SurfacePattern,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Vec<Transform>, Failure> {
    match def.by {
        Some(PatternBy::Points) => return to_points(doc, built, def, body_of),
        Some(PatternBy::Curve) => return along_curve(doc, built, def, body_of),
        None => {}
    }
    let n = def.count.max(1);
    let rows = if def.round || def.direction2.is_none() {
        1
    } else {
        def.count2.max(1)
    };
    if n.saturating_mul(rows) > MAX_COPIES {
        return Err("err_pattern_many".into());
    }
    let r = def.direction.as_ref().ok_or("err_gsd_missing")?;
    let sign = if def.reversed { -1.0 } else { 1.0 };
    if def.round {
        let step = if def.whole_turn {
            TAU / f64::from(n)
        } else {
            def.angle
        };
        // Copies on the element itself would hide each other.
        if n > 1 && (step.abs() < 1e-9 || (step * f64::from(n - 1)).abs() >= TAU - 1e-9) {
            return Err("err_pattern_turn".into());
        }
        let body = match r {
            Reference::Sub(_) => r.features().last().and_then(|&f| body_of(f)),
            _ => None,
        };
        let me = doc.feature(feature).map(|f| f.id);
        let (origin, dir) = crate::transformation::resolve(doc, built, body.as_deref(), me, r)?
            .axis()
            .ok_or("err_pattern_axis")?;
        return (0..n)
            .map(|k| {
                Transform::rotation(origin, dir, sign * step * f64::from(k))
                    .ok_or_else(|| "err_pattern_axis".into())
            })
            .collect();
    }
    let along = |r: &Reference| crate::gsd_surface::direction(doc, built, body_of, feature, r);
    let a = along(r)? * (sign * def.spacing);
    let b = match &def.direction2 {
        Some(r) if rows > 1 => along(r)? * def.spacing2,
        _ => DVec3::ZERO,
    };
    if (n > 1 && a.length() < 1e-6)
        || (rows > 1 && (b.length() < 1e-6 || a.cross(b).length() < 1e-6 * a.length() * b.length()))
    {
        return Err("err_surface_pattern_spacing".into());
    }
    Ok((0..rows)
        .flat_map(|j| {
            let half = if def.staggered && j % 2 == 1 {
                0.5
            } else {
                0.0
            };
            (0..n)
                .map(move |i| Transform::translation(a * (f64::from(i) + half) + b * f64::from(j)))
        })
        .collect())
}

/// The middle of each copy with its number, those left out too: what a user
/// clicks to leave one out.
pub fn pattern_middles(
    doc: &Document,
    built: &Build,
    def: &SurfacePattern,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Vec<(u32, DVec3)>, Failure> {
    let r = def.element.as_ref().ok_or("err_gsd_missing")?;
    let body = crate::operations::input(doc, built, r, body_of)?;
    let ends = &body.solid.vertices;
    let lo = ends.iter().fold(DVec3::INFINITY, |a, &p| a.min(p));
    let hi = ends.iter().fold(DVec3::NEG_INFINITY, |a, &p| a.max(p));
    if ends.is_empty() {
        return Ok(Vec::new());
    }
    let middle = 0.5 * (lo + hi);
    Ok((1u32..)
        .zip(places(doc, built, def, feature, body_of)?)
        .map(|(n, t)| (n, t.point(middle)))
        .collect())
}

pub fn surface_pattern(
    doc: &Document,
    built: &Build,
    def: &SurfacePattern,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    let r = def.element.as_ref().ok_or("err_gsd_missing")?;
    let body = crate::operations::input(doc, built, r, body_of)?;
    let places: Vec<(u32, Transform)> = (1u32..)
        .zip(places(doc, built, def, feature, body_of)?)
        .filter(|(n, _)| *n == 1 || !def.left_out.contains(n))
        .collect();
    if body.solid.kind() == Some(BodyKind::Wire) {
        let pieces: Vec<Piece> = places
            .iter()
            .flat_map(|(_, t)| {
                let moved = body.solid.transformed(t);
                moved
                    .edges
                    .into_iter()
                    .map(|e| (e.curve, [e.t0, e.t1]))
                    .collect::<Vec<Piece>>()
            })
            .collect();
        return wf::wire_body(feature, &pieces);
    }
    let copies: Vec<Solid> = places
        .iter()
        .map(|(_, t)| body.solid.transformed(t))
        .collect();
    let names = crate::operations::copied(
        (places.iter()).flat_map(|&(k, _)| body.faces.iter().map(move |n| (*n, k))),
        feature,
    );
    let refs: Vec<&Solid> = copies.iter().collect();
    Ok(Body::new(Solid::side_by_side(&refs), names))
}

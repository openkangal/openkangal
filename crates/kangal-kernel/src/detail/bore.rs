// SPDX-License-Identifier: AGPL-3.0-or-later
//! A round hole read from its mouth (docs/design/found-features.md, "Holes"):
//! the pieces of its wall in order along its axis, and which kind of hole with
//! which sizes they make. What is none of these kinds is refused with the
//! reason, never pressed into one.

use super::Odd;
use crate::brep::{FaceId, Solid};
use crate::surface::Surface;
use glam::DVec3;
use std::f64::consts::PI;

/// Lengths this near to each other are one, mm.
const SAME: f64 = 1e-5;

/// The axis is square to the face it starts on when it leans less, radians.
const SQUARE: f64 = 1e-5;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BoreShape {
    Simple,
    Tapered,
    Counterbored,
    Countersunk,
    Counterdrilled,
}

/// A hole as its sizes say it; lengths in mm, angles in radians and full.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bore {
    /// The face it starts on.
    pub host: FaceId,
    /// Where its axis meets that face carried on over the hole.
    pub at: DVec3,
    /// Into the material.
    pub dir: DVec3,
    pub shape: BoreShape,
    pub diameter: f64,
    /// Zero without a head, as the next two.
    pub head_diameter: f64,
    pub head_depth: f64,
    pub head_angle: f64,
    /// Tapered: the angle between the wall and the axis.
    pub taper: f64,
    /// To the end of the wall; `None`: through.
    pub depth: Option<f64>,
    /// The angle of a pointed bottom.
    pub tip: Option<f64>,
}

/// A piece of the wall, by the distance along the axis.
#[derive(Clone, Copy, Debug)]
enum Piece {
    Floor {
        at: f64,
        inner: f64,
    },
    Wall {
        r: f64,
        from: f64,
        to: f64,
    },
    Cone {
        r0: f64,
        slope: f64,
        from: f64,
        to: f64,
    },
}

impl Piece {
    fn middle(&self) -> f64 {
        match *self {
            Piece::Floor { at, .. } => at,
            Piece::Wall { from, to, .. } | Piece::Cone { from, to, .. } => 0.5 * (from + to),
        }
    }

    /// The same seen from the other end.
    fn turned(self) -> Piece {
        match self {
            Piece::Floor { at, inner } => Piece::Floor { at: -at, inner },
            Piece::Wall { r, from, to } => Piece::Wall {
                r,
                from: -to,
                to: -from,
            },
            Piece::Cone {
                r0,
                slope,
                from,
                to,
            } => Piece::Cone {
                r0,
                slope: -slope,
                from: -to,
                to: -from,
            },
        }
    }

    /// Does nothing lie behind it (`last`) or before it?
    fn closes(&self, last: bool) -> bool {
        match *self {
            Piece::Floor { inner, .. } => inner < SAME,
            Piece::Wall { .. } => false,
            Piece::Cone {
                r0,
                slope,
                from,
                to,
            } => (r0 + slope * if last { to } else { from }).abs() < SAME,
        }
    }
}

/// The axis and the pieces along it.
struct Row {
    origin: DVec3,
    dir: DVec3,
    pieces: Vec<Piece>,
}

/// Which hole the faces `faces` of `solid` are.
pub fn read_bore(solid: &Solid, faces: &[FaceId]) -> Result<Bore, Odd> {
    let row = row(solid, faces)?;
    let shut = |last: bool| {
        let end = if last {
            row.pieces.last()
        } else {
            row.pieces.first()
        };
        end.is_some_and(|p| p.closes(last))
    };
    let back = || Row {
        origin: row.origin,
        dir: -row.dir,
        pieces: row.pieces.iter().rev().map(|p| p.turned()).collect(),
    };
    match (shut(false), shut(true)) {
        (true, true) => Err(Odd::Shape),
        (false, true) => along(solid, faces, &row, false),
        (true, false) => along(solid, faces, &back(), false),
        // From the end with the head, or with the wider mouth.
        (false, false) => {
            let one = along(solid, faces, &row, true);
            let other = along(solid, faces, &back(), true);
            match (one, other) {
                (Ok(a), Ok(b)) if b.shape != BoreShape::Simple && a.shape == BoreShape::Simple => {
                    Ok(b)
                }
                (Err(_), other) => other,
                (one, _) => one,
            }
        }
    }
}

/// From where to where face `f` reaches along the axis, and how near and how
/// far its border is from it.
fn reach(solid: &Solid, f: FaceId, origin: DVec3, dir: DVec3) -> ([f64; 2], [f64; 2]) {
    let mut along = [f64::MAX, f64::MIN];
    let mut beside = [f64::MAX, f64::MIN];
    for c in solid.faces[f].loops.iter().flatten() {
        let e = &solid.edges[c.edge];
        for k in 0..=32 {
            let p = e.eval(e.t0 + (e.t1 - e.t0) * f64::from(k) / 32.0) - origin;
            let (t, r) = (p.dot(dir), p.reject_from_normalized(dir).length());
            along = [along[0].min(t), along[1].max(t)];
            beside = [beside[0].min(r), beside[1].max(r)];
        }
    }
    (along, beside)
}

fn row(solid: &Solid, faces: &[FaceId]) -> Result<Row, Odd> {
    let axis = |f: &FaceId| match &solid.faces[*f].surface {
        Surface::Cylinder(c) => Some((c.frame.origin, c.frame.z)),
        Surface::Cone(c) => Some((c.frame.origin, c.frame.z)),
        _ => None,
    };
    let (origin, dir) = faces.iter().find_map(axis).ok_or(Odd::Shape)?;
    let on = |o: DVec3, z: DVec3| {
        (o - origin).reject_from_normalized(dir).length() < SAME && z.cross(dir).length() < SAME
    };
    let mut pieces: Vec<Piece> = Vec::new();
    for &f in faces {
        let (t, r) = reach(solid, f, origin, dir);
        let one = match &solid.faces[f].surface {
            Surface::Plane(p) if p.normal().cross(dir).length() < SAME => Piece::Floor {
                at: t[0],
                // A whole disc has its rim alone; a half one passes the axis.
                inner: if r[1] - r[0] < SAME { 0.0 } else { r[0] },
            },
            Surface::Cylinder(c) if on(c.frame.origin, c.frame.z) => Piece::Wall {
                r: c.radius,
                from: t[0],
                to: t[1],
            },
            Surface::Cone(c) if on(c.frame.origin, c.frame.z) => {
                let slope = c.half_angle.tan() * c.frame.z.dot(dir).signum();
                let r0 = c.radius - slope * (c.frame.origin - origin).dot(dir);
                let (mut from, mut to) = (t[0], t[1]);
                if to - from < SAME {
                    // Only its rim is an edge: it runs to its point.
                    let point = -r0 / slope;
                    (from, to) = (from.min(point), to.max(point));
                }
                Piece::Cone {
                    r0,
                    slope,
                    from,
                    to,
                }
            }
            _ => return Err(Odd::Shape),
        };
        join(&mut pieces, one)?;
    }
    pieces.sort_by(|a, b| a.middle().total_cmp(&b.middle()));
    Ok(Row {
        origin,
        dir,
        pieces,
    })
}

/// Adds `one`, joined to the piece of the same surface that is there: files
/// often cut a round wall into halves.
fn join(pieces: &mut Vec<Piece>, one: Piece) -> Result<(), Odd> {
    let near = |a: f64, b: f64| (a - b).abs() < SAME;
    let meets = |a: &mut [f64; 2], b: [f64; 2]| {
        let apart = a[0].max(b[0]) - a[1].min(b[1]);
        *a = [a[0].min(b[0]), a[1].max(b[1])];
        // Another opening passes between the two.
        if apart > SAME {
            Err(Odd::Crossed)
        } else {
            Ok(())
        }
    };
    for p in pieces.iter_mut() {
        match (p, one) {
            (Piece::Floor { at, inner }, Piece::Floor { at: b, inner: i }) if near(*at, b) => {
                *inner = inner.min(i);
                return Ok(());
            }
            (
                Piece::Wall { r, from, to },
                Piece::Wall {
                    r: b,
                    from: f,
                    to: t,
                },
            ) if near(*r, b) => {
                let mut range = [*from, *to];
                meets(&mut range, [f, t])?;
                [*from, *to] = range;
                return Ok(());
            }
            (
                Piece::Cone {
                    r0,
                    slope,
                    from,
                    to,
                },
                Piece::Cone {
                    r0: b,
                    slope: s,
                    from: f,
                    to: t,
                },
            ) if near(*r0, b) && near(*slope, s) => {
                let mut range = [*from, *to];
                meets(&mut range, [f, t])?;
                [*from, *to] = range;
                return Ok(());
            }
            _ => {}
        }
    }
    pieces.push(one);
    Ok(())
}

/// The face the hole starts on, and where its axis meets it.
fn mouth(solid: &Solid, faces: &[FaceId], row: &Row) -> Result<(FaceId, DVec3), Odd> {
    let is_in = |f: FaceId| faces.contains(&f);
    let mut first: Option<(f64, FaceId)> = None;
    let mut rims = vec![(false, None); solid.edges.len()];
    for (f, face) in solid.faces.iter().enumerate() {
        for c in face.loops.iter().flatten() {
            match is_in(f) {
                true => rims[c.edge].0 = true,
                false => rims[c.edge].1 = Some(f),
            }
        }
    }
    for (e, rim) in solid.edges.iter().zip(rims) {
        let (true, Some(f)) = rim else {
            continue;
        };
        let t = (e.eval(0.5 * (e.t0 + e.t1)) - row.origin).dot(row.dir);
        if first.is_none_or(|b| t < b.0) {
            first = Some((t, f));
        }
    }
    let (t, host) = first.ok_or(Odd::Shape)?;
    let face = &solid.faces[host];
    let mut at = row.origin + row.dir * t;
    for _ in 0..4 {
        let on = face.surface.closest(at).1;
        at = row.origin + row.dir * (on - row.origin).dot(row.dir);
    }
    let (uv, on) = face.surface.closest(at);
    let lean = face.normal(uv).dot(-row.dir).clamp(-1.0, 1.0).acos();
    if on.distance(at) > SAME || lean > SQUARE {
        return Err(Odd::Leans(lean));
    }
    Ok((host, at))
}

fn along(solid: &Solid, faces: &[FaceId], row: &Row, open: bool) -> Result<Bore, Odd> {
    let (host, at) = mouth(solid, faces, row)?;
    // Everything from the mouth.
    let zero = (at - row.origin).dot(row.dir);
    let mut out = Bore {
        host,
        at,
        dir: row.dir,
        shape: BoreShape::Simple,
        diameter: 0.0,
        head_diameter: 0.0,
        head_depth: 0.0,
        head_angle: 0.0,
        taper: 0.0,
        depth: None,
        tip: None,
    };
    let angle = |slope: f64| 2.0 * slope.abs().atan();
    let pieces = &row.pieces;
    let core = pieces.iter().rposition(|p| matches!(p, Piece::Wall { .. }));
    let after = match core {
        Some(i) => {
            let Piece::Wall { r, from, to } = pieces[i] else {
                return Err(Odd::Shape);
            };
            out.diameter = 2.0 * r;
            out.depth = (!open).then_some(to - zero);
            match pieces[..i] {
                [] => {}
                [Piece::Wall { r: head, .. }, Piece::Floor { at, inner }]
                    if head > r && (inner - r).abs() < SAME =>
                {
                    out.shape = BoreShape::Counterbored;
                    (out.head_diameter, out.head_depth) = (2.0 * head, at - zero);
                }
                [Piece::Cone { r0, slope, to, .. }] if slope < 0.0 && (to - from).abs() < SAME => {
                    out.shape = BoreShape::Countersunk;
                    out.head_diameter = 2.0 * (r0 + slope * zero);
                    out.head_angle = angle(slope);
                }
                [Piece::Wall { r: head, .. }, Piece::Cone {
                    slope, from: f, to, ..
                }] if slope < 0.0 && head > r && (to - from).abs() < SAME => {
                    out.shape = BoreShape::Counterdrilled;
                    (out.head_diameter, out.head_depth) = (2.0 * head, f - zero);
                    out.head_angle = angle(slope);
                }
                _ => return Err(Odd::Steps),
            }
            &pieces[i + 1..]
        }
        None => {
            let Some((&Piece::Cone { r0, slope, to, .. }, after)) = pieces.split_first() else {
                return Err(Odd::Shape);
            };
            if slope >= 0.0 {
                return Err(Odd::Steps);
            }
            out.shape = BoreShape::Tapered;
            out.diameter = 2.0 * (r0 + slope * zero);
            out.taper = slope.abs().atan();
            out.depth = (!open).then_some(to - zero);
            after
        }
    };
    match (after, open) {
        ([], true) => {}
        ([Piece::Floor { .. }], false) => {}
        ([Piece::Cone { slope, .. }], false) if *slope < 0.0 && angle(*slope) < PI - 1e-6 => {
            out.tip = Some(angle(*slope));
        }
        _ => return Err(Odd::Steps),
    }
    Ok(out)
}

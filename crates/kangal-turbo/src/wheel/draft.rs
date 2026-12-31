// SPDX-License-Identifier: AGPL-3.0-or-later
//! The wheel as triangles at once, for the time its values are being changed
//! (docs/design/bladed-wheel.md): turned bodies and the plain skins of the
//! blades, without root fillets and without the exact faces of [`super::build`].

use super::clear;
use super::{Outer, Turned, Wheel, WheelError};
use crate::blade::skin::Station;
use crate::blade::{Meridian, Skin, Tail, Wall};
use glam::{DVec2, DVec3};
use kangal_kernel::geom::Mesh;
use kangal_kernel::transform::Transform;
use std::f64::consts::{FRAC_PI_2, TAU};

/// Strips along a side, around half a nose, and across the span.
const SIDE: usize = 24;
const NOSE: usize = 5;
const ACROSS: usize = 6;
/// Strips along a curved wall and around a turned body.
const WALL: usize = 24;
const AROUND: usize = 96;

/// The wheel in triangles; refuses what can be seen without laying the
/// blades out.
pub fn draft(wheel: &Wheel) -> Result<Mesh, WheelError> {
    clear::check(wheel)?;
    let mut mesh = turned(&wheel.hub);
    let tip = match &wheel.outer {
        Outer::Tip(wall) => Some(wall),
        Outer::Ring(ring) => {
            append(&mut mesh, &turned(ring), |p| p);
            None
        }
    };
    let rows = wheel.rows.len();
    for (r, row) in wheel.rows.iter().enumerate() {
        if row.skin.noses() > 0.9 {
            return Err(WheelError::Noses);
        }
        fillet_fits(&row.skin, &wheel.hub.wall)?;
        let blade = blade(&row.skin, tip, wheel.rim)?;
        for index in 0..row.count {
            let angle = TAU * (index as f64 + r as f64 / rows as f64) / row.count as f64;
            let turn = Transform::rotation(DVec3::ZERO, DVec3::Z, angle).expect("the axis");
            append(&mut mesh, &blade, |p| turn.point(p));
        }
    }
    Ok(mesh)
}

/// Points of a wall's line from 0 to `end`.
fn along(line: &Meridian, end: f64) -> impl DoubleEndedIterator<Item = DVec2> + '_ {
    let strips = match line {
        Meridian::Line { .. } => 1,
        Meridian::Curve(_) => WALL,
    };
    (0..=strips).map(move |i| line.point(end * i as f64 / strips as f64))
}

/// A turned body: every line of its outline a face with a circle at its ends.
fn turned(body: &Turned) -> Mesh {
    let mut points: Vec<DVec2> = along(&body.wall.line, body.end).collect();
    let smooth = points.len() - 1;
    points.extend(&body.outline);
    if let Some((line, end)) = &body.cover {
        points.extend(along(line, *end).rev());
    }
    let next = |i: usize| points[(i + 1) % points.len()];
    let area: f64 = (0..points.len()).map(|i| points[i].perp_dot(next(i))).sum();
    let circle: Vec<DVec2> = (0..=AROUND)
        .map(|k| DVec2::from_angle(TAU * k as f64 / AROUND as f64))
        .collect();
    let at = |p: DVec2, c: DVec2| DVec3::new(p.x * c.x, p.x * c.y, p.y);
    let mut mesh = Mesh::default();
    for i in 0..points.len() {
        let (p, q) = (points[i], next(i));
        let (p, q) = if area > 0.0 { (p, q) } else { (q, p) };
        let face = (i + 1).saturating_sub(smooth) as u32;
        for c in circle.windows(2) {
            mesh.push_tri(at(p, c[0]), at(p, c[1]), at(q, c[1]), face);
            mesh.push_tri(at(p, c[0]), at(q, c[1]), at(q, c[0]), face);
        }
        if i == 0 || i >= smooth {
            let edge = |c: &[DVec2]| [at(points[i], c[0]), at(points[i], c[1])];
            mesh.edges.extend(circle.windows(2).map(edge));
            mesh.edge_of.extend(std::iter::repeat_n(face, AROUND));
        }
    }
    mesh
}

/// Adds the triangles and lines of `part`, its faces and edges numbered on.
fn append(mesh: &mut Mesh, part: &Mesh, at: impl Fn(DVec3) -> DVec3) {
    let face = mesh.tris.iter().map(|t| t.face + 1).max().unwrap_or(0);
    let edge = mesh.edge_of.iter().map(|e| e + 1).max().unwrap_or(0);
    for t in &part.tris {
        let [a, b, c] = t.p.map(&at);
        mesh.push_tri(a, b, c, face + t.face);
    }
    mesh.edges.extend(part.edges.iter().map(|e| e.map(&at)));
    mesh.edge_of.extend(part.edge_of.iter().map(|e| edge + e));
}

/// Whether the root fillet finds its place at the nose and half way along.
fn fillet_fits(skin: &Skin, hub: &Wall) -> Result<(), WheelError> {
    let half_way = |sign: f64| Station::Side { sign, way: 0.5 };
    for at in [Station::Nose(0.0), half_way(1.0), half_way(-1.0)] {
        beside(skin, hub, at, 0.05).ok_or(WheelError::Fillet)?;
    }
    Ok(())
}

/// The span at which the skin meets a wall, searched from the span `s`.
fn beside(skin: &Skin, wall: &Wall, at: Station, s: f64) -> Option<f64> {
    let p = skin.point(at, s);
    let t = wall.line.closest(DVec2::new(p.truncate().length(), p.z));
    wall.contact(skin, at, s, t).map(|c| c.s)
}

/// Stations once around the skin, the last half the mirror of the first.
fn round(skin: &Skin) -> Vec<Station> {
    let part = |i: usize, n: usize| i as f64 / n as f64;
    let mut half = Vec::new();
    if skin.shape().tail != Tail::Cut {
        half.extend((0..NOSE).map(|i| Station::Tail(FRAC_PI_2 * part(i, NOSE))));
    }
    half.extend((0..SIDE).map(|i| Station::Side {
        sign: 1.0,
        way: 1.0 - part(i, SIDE),
    }));
    half.extend((0..NOSE).map(|i| Station::Nose(FRAC_PI_2 * (1.0 - part(i, NOSE)))));
    let other = half.iter().rev().map(|at| match *at {
        Station::Side { way, .. } => Station::Side { sign: -1.0, way },
        Station::Nose(a) => Station::Nose(-a),
        Station::Tail(a) => Station::Tail(-a),
    });
    half.iter()
        .copied()
        .chain([Station::Nose(0.0)])
        .chain(other)
        .collect()
}

/// The way along a side at which it reaches the rim, at the span `s`.
fn way_to_rim(skin: &Skin, sign: f64, s: f64, rim: f64) -> f64 {
    let (mut lo, mut hi) = (0.5, 1.5);
    for _ in 0..30 {
        let way = 0.5 * (lo + hi);
        let p = skin.point(Station::Side { sign, way }, s);
        if p.truncate().length() < rim {
            lo = way;
        } else {
            hi = way;
        }
    }
    lo
}

/// One blade: face 0 is its skin, face 1 the cap of a free tip, face 2 its
/// end on the rim.
fn blade(skin: &Skin, tip: Option<&Wall>, rim: Option<f64>) -> Result<Mesh, WheelError> {
    let top_at = |at: Station| match tip {
        Some(wall) => beside(skin, wall, at, 0.95).ok_or(WheelError::Tip),
        None => Ok(1.0),
    };
    // Where every row of a side ends.
    let mut ends = [[1.0; ACROSS + 1]; 2];
    if let Some(rim) = rim {
        for (row, sign) in ends.iter_mut().zip([1.0, -1.0]) {
            let top = top_at(Station::Side { sign, way: 1.0 })?;
            for (j, end) in row.iter_mut().enumerate() {
                *end = way_to_rim(skin, sign, top * j as f64 / ACROSS as f64, rim);
            }
        }
    }
    let trimmed = |at: Station, j: usize| match at {
        Station::Side { sign, way } => Station::Side {
            sign,
            way: way * ends[usize::from(sign < 0.0)][j],
        },
        other => other,
    };
    let columns = round(skin)
        .into_iter()
        .map(|at| {
            let top = top_at(at)?;
            Ok((0..=ACROSS)
                .map(|j| skin.point(trimmed(at, j), top * j as f64 / ACROSS as f64))
                .collect())
        })
        .collect::<Result<Vec<Vec<DVec3>>, WheelError>>()?;
    let mut mesh = Mesh::default();
    let out = skin.round_points_out();
    let mut quad = |a: DVec3, b: DVec3, c: DVec3, d: DVec3, face: u32| {
        let [a, b, c, d] = if out { [a, b, c, d] } else { [a, d, c, b] };
        mesh.push_tri(a, b, c, face);
        mesh.push_tri(a, c, d, face);
    };
    for pair in columns.windows(2) {
        for j in 0..ACROSS {
            quad(pair[0][j], pair[1][j], pair[1][j + 1], pair[0][j + 1], 0);
        }
    }
    let last = columns.len() - 1;
    if tip.is_some() {
        for i in 0..last / 2 {
            let at = |k: usize| columns[k][ACROSS];
            quad(at(i), at(i + 1), at(last - i - 1), at(last - i), 1);
        }
    }
    if skin.shape().tail == Tail::Cut {
        let (a, b) = (&columns[last], &columns[0]);
        for j in 0..ACROSS {
            quad(a[j], b[j], b[j + 1], a[j + 1], 2);
        }
    }
    for j in [0, ACROSS] {
        for pair in columns.windows(2) {
            mesh.edges.push([pair[0][j], pair[1][j]]);
            mesh.edge_of.push(j as u32);
        }
    }
    Ok(mesh)
}

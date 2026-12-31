// SPDX-License-Identifier: AGPL-3.0-or-later
//! Laying a net between boundary curves.

use crate::net::{Net, NetError};
use glam::DVec3;

/// Ends closer than this part of a curve's length meet.
const MEET: f64 = 1e-6;

fn length(curve: &[DVec3]) -> f64 {
    curve.windows(2).map(|p| p[0].distance(p[1])).sum()
}

/// `count + 1` points along `curve`, evenly by length.
fn evenly(curve: &[DVec3], count: usize) -> Vec<DVec3> {
    let whole = length(curve);
    let mut out = Vec::with_capacity(count + 1);
    let (mut piece, mut before) = (0, 0.0);
    for n in 0..count {
        let want = whole * n as f64 / count as f64;
        let mut own = curve[piece].distance(curve[piece + 1]);
        while before + own < want && piece + 2 < curve.len() {
            before += own;
            piece += 1;
            own = curve[piece].distance(curve[piece + 1]);
        }
        let t = if own > 0.0 {
            ((want - before) / own).clamp(0.0, 1.0)
        } else {
            0.0
        };
        out.push(curve[piece].lerp(curve[piece + 1], t));
    }
    out.push(curve[curve.len() - 1]);
    out
}

impl Net {
    /// A net of `rows` rows between two curves with as many points each,
    /// both held. `round`: the curves are closed, without their first point
    /// again at the end.
    pub fn between(a: &[DVec3], b: &[DVec3], rows: usize, round: bool) -> Result<Net, NetError> {
        if a.len() != b.len() {
            return Err(NetError::Unequal);
        }
        if a.len() < if round { 3 } else { 2 } {
            return Err(NetError::ShortCurve);
        }
        if rows < 3 {
            return Err(NetError::Value("the number of rows"));
        }
        let points = (0..rows)
            .flat_map(|r| {
                let t = r as f64 / (rows - 1) as f64;
                a.iter().zip(b).map(move |(a, b)| a.lerp(*b, t))
            })
            .collect();
        Ok(Net::rows_of(points, [rows, a.len()], round, |r, _| {
            r == 0 || r + 1 == rows
        }))
    }

    /// A net inside four curves that follow each other end to end: the first
    /// and the third with the same number of points, the second and the
    /// fourth too. All four are held. The start is the surface of Coons
    /// (1967).
    pub fn inside(sides: [&[DVec3]; 4]) -> Result<Net, NetError> {
        let [bottom, right, top, left] = sides;
        if sides.iter().any(|s| s.len() < 3) {
            return Err(NetError::ShortCurve);
        }
        if bottom.len() != top.len() || right.len() != left.len() {
            return Err(NetError::Unequal);
        }
        for (n, side) in sides.iter().enumerate() {
            let next = sides[(n + 1) % 4];
            if side[side.len() - 1].distance(next[0]) > MEET * length(side) {
                return Err(NetError::Open);
            }
        }
        let (columns, rows) = (bottom.len(), right.len());
        let mut points = Vec::with_capacity(rows * columns);
        for r in 0..rows {
            let v = r as f64 / (rows - 1) as f64;
            for c in 0..columns {
                let u = c as f64 / (columns - 1) as f64;
                let up = bottom[c].lerp(top[columns - 1 - c], v);
                let across = left[rows - 1 - r].lerp(right[r], u);
                let corners = bottom[0].lerp(right[0], u).lerp(left[0].lerp(top[0], u), v);
                points.push(up + across - corners);
            }
        }
        Ok(Net::rows_of(points, [rows, columns], false, |r, c| {
            r == 0 || c == 0 || r + 1 == rows || c + 1 == columns
        }))
    }

    /// A net of `across` × `across` cells inside a closed curve (its first
    /// point not again at the end), which is held.
    pub fn within(curve: &[DVec3], across: usize) -> Result<Net, NetError> {
        if curve.len() < 4 {
            return Err(NetError::ShortCurve);
        }
        if across < 2 {
            return Err(NetError::Value("the number of cells"));
        }
        let mut closed = curve.to_vec();
        closed.push(curve[0]);
        let all = evenly(&closed, 4 * across);
        let side = |n: usize| &all[n * across..=(n + 1) * across];
        Net::inside([side(0), side(1), side(2), side(3)])
    }

    fn rows_of(
        points: Vec<DVec3>,
        rows: [usize; 2],
        round: bool,
        fixed: impl Fn(usize, usize) -> bool,
    ) -> Net {
        let [count, wide] = rows;
        let cells = if round { wide } else { wide - 1 };
        let at = |r: usize, c: usize| (r * wide + c % wide) as u32;
        let mut triangles = Vec::with_capacity(2 * cells * (count - 1));
        for r in 0..count - 1 {
            for c in 0..cells {
                let (a, b, d, e) = (at(r, c), at(r, c + 1), at(r + 1, c), at(r + 1, c + 1));
                // Diagonals to and fro, so that no direction is favoured.
                if (r + c) % 2 == 0 {
                    triangles.extend([[a, b, e], [a, e, d]]);
                } else {
                    triangles.extend([[a, b, d], [b, e, d]]);
                }
            }
        }
        Net {
            fixed: (0..points.len())
                .map(|n| fixed(n / wide, n % wide))
                .collect(),
            points,
            triangles,
            rows,
            round,
        }
    }
}

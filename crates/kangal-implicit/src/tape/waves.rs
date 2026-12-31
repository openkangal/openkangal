// SPDX-License-Identifier: AGPL-3.0-or-later
//! The sheets of the wave patterns (gyroid and its kin) as walls of one
//! thickness (docs/design/implicit-core.md, "Walls of wave patterns").
//!
//! The value of the function over its slope is no length: walls came out
//! thicker where the function is flat. So a place takes three steps along
//! the slope to the surface, and how far it went is the distance. Lengths
//! here are in phases (radians); a cell is `2π` of them.

use super::{Builder, UnOp};
use crate::dag::{CellGrading, TpmsKind};
use glam::DVec3;
use std::f64::consts::TAU;

/// Numbers of a pattern, in phases, measured on its surface and in its cell.
struct Slopes {
    /// The steepest anywhere, rounded up: the value over it is never more
    /// than the distance.
    steepest: f64,
    /// Steps are no longer than with this slope: 0.85 of the least one on
    /// the surface.
    least: f64,
    /// The value over the distance where the function turns (its middle):
    /// there the slope points nowhere.
    turning: f64,
    /// The least value over the distance anywhere, less a tenth.
    lowest: f64,
}

fn slopes(kind: TpmsKind) -> Slopes {
    let [steepest, least, turning, lowest] = match kind {
        TpmsKind::Gyroid => [1.7321, 1.2, 1.1, 0.89],
        TpmsKind::SchwarzP => [1.7321, 0.85, 0.74, 0.62],
        TpmsKind::Diamond => [1.7321, 1.2, 1.02, 0.82],
        TpmsKind::Iwp => [5.2, 2.87, 2.56, 1.54],
        TpmsKind::Neovius => [7.01, 0.85, 1.46, 0.88],
        TpmsKind::Frd => [7.05, 2.16, 2.37, 0.54],
    };
    Slopes {
        steepest,
        least,
        turning,
        lowest,
    }
}

/// A sheet of the wall `thickness`.
pub(super) fn sheet(
    b: &mut Builder,
    p: [u32; 3],
    kind: TpmsKind,
    cell: f64,
    thickness: f64,
) -> u32 {
    let k = TAU / cell;
    let u = p.map(|v| b.mulc(v, k));
    let (far, _) = away(b, u, kind);
    let far = b.mulc(far, 1.0 / k);
    b.subc(far, thickness * 0.5)
}

/// How far a place is from the surface, less than zero on the side where the
/// function is.
pub(super) fn side(b: &mut Builder, p: [u32; 3], kind: TpmsKind, cell: f64) -> u32 {
    let k = TAU / cell;
    let u = p.map(|v| b.mulc(v, k));
    let (far, value) = away(b, u, kind);
    // Within a millionth of a millionth of the surface the length is nothing.
    let sign = b.mulc(value, 1e12);
    let sign = b.minc(sign, 1.0);
    let sign = b.maxc(sign, -1.0);
    let far = b.mulc(far, 1.0 / k);
    b.mul(far, sign)
}

/// How far the phases `u` are from the surface, in phases, and the value of
/// the function there.
fn away(b: &mut Builder, u: [u32; 3], kind: TpmsKind) -> (u32, u32) {
    let own = slopes(kind);
    let least = b.c(own.least * own.least);
    let mut y = u;
    let mut first = None;
    for _ in 0..3 {
        let (value, slope) = value_and_slope(b, y, kind);
        let s = squares(b, slope);
        first.get_or_insert((value, s));
        let over = b.max(s, least);
        let over = b.un(UnOp::Recip, over);
        let step = b.mul(value, over);
        for i in 0..3 {
            let d = b.mul(step, slope[i]);
            y[i] = b.sub(y[i], d);
        }
    }
    let gone = [0, 1, 2].map(|i| b.sub(u[i], y[i]));
    let gone = squares(b, gone);
    let gone = b.sqrt(gone);
    let (value, s) = first.expect("three steps");
    let size = b.abs(value);
    // Where the function turns no slope leads to the surface: its height
    // tells how far that is.
    let flat = b.mulc(s, 1.0 / (own.least * own.least));
    let one = b.c(1.0);
    let flat = b.sub(one, flat);
    let flat = b.maxc(flat, 0.0);
    let turning = b.mulc(size, 1.0 / own.turning);
    let turning = b.mul(turning, flat);
    let far = b.max(gone, turning);
    // Sure bounds: with them a box far from the surface, or within the wall,
    // is known as such at once.
    let low = b.mulc(size, 1.0 / own.steepest);
    let far = b.max(far, low);
    let high = b.mulc(size, 1.0 / own.lowest);
    (b.min(far, high), value)
}

fn sum3(b: &mut Builder, v: [u32; 3]) -> u32 {
    let a = b.add(v[0], v[1]);
    b.add(a, v[2])
}

fn squares(b: &mut Builder, v: [u32; 3]) -> u32 {
    let v = v.map(|x| b.sq(x));
    sum3(b, v)
}

fn product(b: &mut Builder, v: [u32; 3]) -> u32 {
    let a = b.mul(v[0], v[1]);
    b.mul(a, v[2])
}

/// `v1 v2, v2 v0, v0 v1`: the product without each of the three.
fn others(b: &mut Builder, v: [u32; 3]) -> [u32; 3] {
    [(1, 2), (2, 0), (0, 1)].map(|(i, j)| b.mul(v[i], v[j]))
}

/// The function of a pattern at the phases `u`, and its slope.
fn value_and_slope(b: &mut Builder, u: [u32; 3], kind: TpmsKind) -> (u32, [u32; 3]) {
    let s = u.map(|v| b.un(UnOp::Sin, v));
    let c = u.map(|v| b.un(UnOp::Cos, v));
    // `-sin` of each times `by`.
    let falling = |b: &mut Builder, by: [u32; 3]| {
        [0, 1, 2].map(|i| {
            let v = b.mul(s[i], by[i]);
            b.neg(v)
        })
    };
    const NEXT: [usize; 3] = [1, 2, 0];
    const LAST: [usize; 3] = [2, 0, 1];
    match kind {
        TpmsKind::Gyroid => {
            // sin x cos y + sin y cos z + sin z cos x
            let parts = [0, 1, 2].map(|i| b.mul(s[i], c[NEXT[i]]));
            let slope = [0, 1, 2].map(|i| {
                let up = b.mul(c[i], c[NEXT[i]]);
                let down = b.mul(s[LAST[i]], s[i]);
                b.sub(up, down)
            });
            (sum3(b, parts), slope)
        }
        TpmsKind::SchwarzP => {
            let slope = s.map(|v| b.neg(v));
            (sum3(b, c), slope)
        }
        TpmsKind::Diamond => {
            // sin x sin y sin z + sin x cos y cos z + ...
            let all = product(b, s);
            let one = [0, 1, 2].map(|i| product(b, [s[i], c[NEXT[i]], c[LAST[i]]]));
            let value = sum3(b, one);
            let value = b.add(all, value);
            let cosines = product(b, c);
            let two = [0, 1, 2].map(|i| product(b, [c[i], s[NEXT[i]], s[LAST[i]]]));
            // Along x: cos x sin y sin z + cos x cos y cos z
            //          - sin x sin y cos z - sin x cos y sin z.
            let slope = [0, 1, 2].map(|i| {
                let up = b.add(two[i], cosines);
                let down = b.add(two[NEXT[i]], two[LAST[i]]);
                b.sub(up, down)
            });
            (value, slope)
        }
        TpmsKind::Iwp => {
            // 2 (sum of cos x cos y - sum of cos² x) + 3
            let pairs = others(b, c);
            let pairs = sum3(b, pairs);
            let own = squares(b, c);
            let d = b.sub(pairs, own);
            let d = b.mulc(d, 2.0);
            let three = b.c(3.0);
            let value = b.add(d, three);
            // 2 (cos y + cos z) - 4 cos x, times -sin x
            let by = [0, 1, 2].map(|i| {
                let rest = b.add(c[NEXT[i]], c[LAST[i]]);
                let rest = b.mulc(rest, 2.0);
                let own = b.mulc(c[i], 4.0);
                b.sub(rest, own)
            });
            (value, falling(b, by))
        }
        TpmsKind::Neovius => {
            // 3 (cos x + cos y + cos z) + 4 cos x cos y cos z
            let sum = sum3(b, c);
            let sum = b.mulc(sum, 3.0);
            let all = product(b, c);
            let all = b.mulc(all, 4.0);
            let three = b.c(3.0);
            let by = others(b, c).map(|v| {
                let v = b.mulc(v, 4.0);
                b.add(v, three)
            });
            (b.add(sum, all), falling(b, by))
        }
        TpmsKind::Frd => {
            // 4 cos x cos y cos z - (cos 2x cos 2y + ...)
            let all = product(b, c);
            let all = b.mulc(all, 4.0);
            let twice = c.map(|v| {
                let v = b.sq(v);
                let v = b.mulc(v, 2.0);
                b.subc(v, 1.0)
            });
            let pairs = others(b, twice);
            let pairs = sum3(b, pairs);
            let value = b.sub(all, pairs);
            // 4 cos y cos z - 4 cos x (cos 2y + cos 2z), times -sin x
            let two = others(b, c);
            let by = [0, 1, 2].map(|i| {
                let rest = b.add(twice[NEXT[i]], twice[LAST[i]]);
                let rest = b.mul(rest, c[i]);
                let v = b.sub(two[i], rest);
                b.mulc(v, 4.0)
            });
            (value, falling(b, by))
        }
    }
}

/// A graded sheet with the wall `t` (a register).
///
/// The angular frequency `k = 2π / cell` changes linearly along the
/// grading direction from `k0` (at `s = 0`) to `k1` (at `s = L`), so the
/// cell goes harmonically from `cells[0]` to `cells[1]`. The phase along
/// the direction is the integral of `k`, `k0 u + (k1 − k0) u² / 2L` with
/// `u = clamp(s, 0, L)`, continued linearly past the ends; across it the
/// phase is `k(u)` times the distance from the origin. Both are smooth
/// and increase along their axes, so the sheet never tears or folds. The
/// cost is a shear: across the direction the phase changes by `k'(s) q`,
/// a tilt of the cells that grows with the distance `q` from the grading
/// line (design note §12). The distance in phases is taken by the `k` of the
/// place.
pub(super) fn graded(b: &mut Builder, p: [u32; 3], kind: TpmsKind, g: &CellGrading, t: u32) -> u32 {
    if g.is_constant() {
        let k = TAU / g.cells[0];
        let u = p.map(|v| b.mulc(v, k));
        let (far, _) = away(b, u, kind);
        let far = b.mulc(far, 1.0 / k);
        let h = b.mulc(t, 0.5);
        return b.sub(far, h);
    }
    let (k0, k1) = (TAU / g.cells[0], TAU / g.cells[1]);
    let len = g.length;
    let slope = (k1 - k0) / len;
    let d = g.dir;
    // A right-handed frame (d, e1, e2) close to the world axes: the phase
    // along d takes the slot of the world axis nearest to d.
    let m = (0..3)
        .max_by(|&i, &j| d[i].abs().total_cmp(&d[j].abs()))
        .unwrap_or(2);
    let e1 = DVec3::AXES[(m + 1) % 3];
    let e1 = (e1 - d * e1.dot(d)).normalize();
    let e2 = d.cross(e1);
    let o = g.origin;
    let s = b.linear([d.x, d.y, d.z], p, -d.dot(o));
    let q1 = b.linear([e1.x, e1.y, e1.z], p, -e1.dot(o));
    let q2 = b.linear([e2.x, e2.y, e2.z], p, -e2.dot(o));
    let u = b.maxc(s, 0.0);
    let u = b.minc(u, len);
    let ku = b.mulc(u, slope);
    let k0c = b.c(k0);
    let ku = b.add(ku, k0c);
    // k0 u + slope u² / 2 + k(u) (s − u)
    let lin = b.mulc(u, k0);
    let u2 = b.sq(u);
    let quad = b.mulc(u2, 0.5 * slope);
    let beyond = b.sub(s, u);
    let beyond = b.mul(ku, beyond);
    let phase = b.add(lin, quad);
    let phase = b.add(phase, beyond);
    let ph1 = b.mul(ku, q1);
    let ph2 = b.mul(ku, q2);
    let mut u3 = [phase; 3];
    u3[(m + 1) % 3] = ph1;
    u3[(m + 2) % 3] = ph2;
    let (far, _) = away(b, u3, kind);
    let inv = b.un(UnOp::Recip, ku);
    let far = b.mul(far, inv);
    let h = b.mulc(t, 0.5);
    b.sub(far, h)
}

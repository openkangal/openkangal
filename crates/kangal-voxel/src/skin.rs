// SPDX-License-Identifier: AGPL-3.0-or-later
//! The outside of many parts together (docs/design/large-products.md,
//! "Stand-in"): which cubes of a grid can be reached from far away, when
//! holes narrower than twice a radius count as shut, and which triangles
//! those cubes touch.
//!
//! 1. The cubes the triangles touch are marked. A face that lies on the
//!    border of two cubes marks the one behind it.
//! 2. All within the radius of a marked one is taken as full, too.
//! 3. The rest is flooded from the border of the grid.
//! 4. What the flood did not reach is the body, without what was added in
//!    the second step: a cube within the radius of a flooded one is not in it.

use crate::{threads, Dense, Frame, FrameError};
use glam::DVec3;
use std::collections::VecDeque;

type Triangle = [DVec3; 3];

/// How far a triangle is taken back into its body before the cubes it
/// touches are marked, in cubes; and how much smaller a cube is taken.
const BACK: f64 = 1e-3;
const LESS: f64 = 1e-6;

/// The outside of some triangles.
#[derive(Clone, Debug)]
pub struct Skin {
    /// The cubes of the body.
    pub body: Dense<bool>,
    /// The square of the distance to the nearest flooded cube, in cubes.
    from_outside: Dense<f32>,
}

/// Does the triangle meet the box about `middle` with half sides `half`?
/// The axes that may part them: the sides of the box, the normal, and the
/// products of their edges.
fn meets(t: &Triangle, middle: DVec3, half: f64) -> bool {
    let p = t.map(|p| p - middle);
    let edges = [p[1] - p[0], p[2] - p[1], p[0] - p[2]];
    let parted = |axis: DVec3| {
        let reach = half * axis.abs().element_sum();
        let on = p.map(|p| p.dot(axis));
        let low = on[0].min(on[1]).min(on[2]);
        let high = on[0].max(on[1]).max(on[2]);
        low > reach || high < -reach
    };
    let sides = [DVec3::X, DVec3::Y, DVec3::Z];
    if sides.into_iter().any(parted) || parted(edges[0].cross(edges[1])) {
        return false;
    }
    let crossed = |s: DVec3| edges.iter().any(|e| parted(s.cross(*e)));
    !sides.into_iter().any(crossed)
}

/// The cubes the triangle touches.
fn touched(frame: &Frame, t: &Triangle, mut each: impl FnMut(usize)) {
    let normal = (t[1] - t[0]).cross(t[2] - t[0]).normalize_or_zero();
    let t = t.map(|p| p - normal * (BACK * frame.cell));
    let low = (t[0].min(t[1]).min(t[2]) - frame.origin) / frame.cell;
    let high = (t[0].max(t[1]).max(t[2]) - frame.origin) / frame.cell;
    if !(low.is_finite() && high.is_finite()) {
        return;
    }
    let span = |k: usize| {
        let last = frame.dims[k] - 1;
        let from = low[k].floor().max(0.0) as usize;
        let to = high[k].floor().max(0.0) as usize;
        from.min(last)..=to.min(last)
    };
    let half = 0.5 * frame.cell * (1.0 - LESS);
    for k in span(2) {
        for j in span(1) {
            for i in span(0) {
                if meets(&t, frame.centre([i, j, k]), half) {
                    each(frame.index([i, j, k]));
                }
            }
        }
    }
}

/// The squared distances of a row to its nearest entry, each entry with its
/// own start: the lowest of the parabolas above it.
fn row(f: &[f32], out: &mut [f32], at: &mut Vec<usize>, from: &mut Vec<f64>) {
    at.clear();
    from.clear();
    for (q, &v) in f.iter().enumerate() {
        if !v.is_finite() {
            continue;
        }
        let value = |p: usize| f64::from(f[p]) + (p * p) as f64;
        let mut start = f64::NEG_INFINITY;
        while let Some(&p) = at.last() {
            // Where the new one gets below the last.
            start = (value(q) - value(p)) / (2.0 * (q - p) as f64);
            if start > from[from.len() - 1] {
                break;
            }
            at.pop();
            from.pop();
            start = f64::NEG_INFINITY;
        }
        at.push(q);
        from.push(start);
    }
    if at.is_empty() {
        out.fill(f32::INFINITY);
        return;
    }
    let mut k = 0;
    for (q, o) in out.iter_mut().enumerate() {
        while k + 1 < at.len() && from[k + 1] < q as f64 {
            k += 1;
        }
        let d = q as f64 - at[k] as f64;
        *o = (d * d) as f32 + f[at[k]];
    }
}

/// The square of the distance of every cube to the nearest of `marked`, from
/// middle to middle, in cubes.
fn away_from(marked: &Dense<bool>) -> Dense<f32> {
    let frame = *marked.frame();
    let [nx, ny, nz] = frame.dims;
    let start = marked.map(|m| if m { 0.0f32 } else { f32::INFINITY });
    let start = start.into_values();
    // Along x and y, layer by layer.
    let layers = threads::map(nz, |k| {
        let mut layer = start[k * nx * ny..(k + 1) * nx * ny].to_vec();
        let (mut at, mut from) = (Vec::new(), Vec::new());
        let mut out = vec![0.0f32; nx.max(ny)];
        for line in layer.chunks_exact_mut(nx) {
            row(line, &mut out[..nx], &mut at, &mut from);
            line.copy_from_slice(&out[..nx]);
        }
        let mut line = vec![0.0f32; ny];
        for i in 0..nx {
            for (j, v) in line.iter_mut().enumerate() {
                *v = layer[i + nx * j];
            }
            row(&line, &mut out[..ny], &mut at, &mut from);
            for (j, v) in out[..ny].iter().enumerate() {
                layer[i + nx * j] = *v;
            }
        }
        layer
    });
    // Along z, one row of columns after another.
    let sheets = threads::map(ny, |j| {
        let (mut at, mut from) = (Vec::new(), Vec::new());
        let (mut line, mut out) = (vec![0.0f32; nz], vec![0.0f32; nz]);
        let mut sheet = vec![0.0f32; nx * nz];
        for i in 0..nx {
            for (k, v) in line.iter_mut().enumerate() {
                *v = layers[k][i + nx * j];
            }
            row(&line, &mut out, &mut at, &mut from);
            for (k, v) in out.iter().enumerate() {
                sheet[i + nx * k] = *v;
            }
        }
        sheet
    });
    let mut values = Vec::with_capacity(frame.len());
    for k in 0..nz {
        for sheet in &sheets {
            values.extend_from_slice(&sheet[nx * k..nx * (k + 1)]);
        }
    }
    Dense::new(frame, values)
}

/// The cubes next to `at` over a side.
fn beside(frame: &Frame, at: usize) -> impl Iterator<Item = usize> + '_ {
    let c = frame.cube(at);
    let step = [1, frame.dims[0], frame.dims[0] * frame.dims[1]];
    (0..3).flat_map(move |k| {
        let down = (c[k] > 0).then(|| at - step[k]);
        let up = (c[k] + 1 < frame.dims[k]).then(|| at + step[k]);
        down.into_iter().chain(up)
    })
}

/// What a flood from the border of the grid reaches of what is not `full`.
fn flooded(full: &Dense<bool>) -> Dense<bool> {
    let frame = *full.frame();
    let mut wet = vec![false; frame.len()];
    let mut next = VecDeque::new();
    for at in 0..wet.len() {
        let c = frame.cube(at);
        let border = (0..3).any(|k| c[k] == 0 || c[k] + 1 == frame.dims[k]);
        if border && !full.values()[at] {
            wet[at] = true;
            next.push_back(at);
        }
    }
    while let Some(at) = next.pop_front() {
        for n in beside(&frame, at) {
            if !wet[n] && !full.values()[n] {
                wet[n] = true;
                next.push_back(n);
            }
        }
    }
    Dense::new(frame, wet)
}

impl Skin {
    /// The outside of `triangles`, which face outwards, in cubes of side
    /// `cell`; holes narrower than twice `shut` are shut.
    pub fn new(triangles: &[Triangle], cell: f64, shut: f64) -> Result<Skin, FrameError> {
        if !(shut.is_finite() && shut >= 0.0) {
            return Err(FrameError::Cell);
        }
        let (mut lo, mut hi) = (DVec3::INFINITY, DVec3::NEG_INFINITY);
        for p in triangles.iter().flatten() {
            (lo, hi) = (lo.min(*p), hi.max(*p));
        }
        let radius = shut / cell;
        // What is added has a free layer about it.
        let spare = if radius < 1e6 {
            radius.ceil() as usize + 2
        } else {
            usize::MAX / 8
        };
        let frame = Frame::around(lo, hi, cell, spare)?;
        let mut marked = Dense::filled(frame, false)?;
        for t in triangles {
            touched(&frame, t, |at| marked.values_mut()[at] = true);
        }
        let reach = (radius * radius * (1.0 + 1e-9)) as f32;
        let full = match radius > 0.0 {
            true => away_from(&marked).map(|d| d <= reach),
            false => marked,
        };
        let from_outside = away_from(&flooded(&full));
        let body = from_outside.map(|d| d > reach);
        Ok(Skin { body, from_outside })
    }

    /// The volume of the body.
    pub fn volume(&self) -> f64 {
        let cubes = self.body.values().iter().filter(|b| **b).count();
        cubes as f64 * self.body.frame().cell.powi(3)
    }

    /// Can the triangle be seen from outside: is a flooded cube next to one
    /// it touches, holes that are shut left out?
    pub fn shows(&self, t: &Triangle, shut: f64) -> bool {
        let frame = self.body.frame();
        // Cubes that touch at a corner are the root of three apart.
        let near = shut / frame.cell + 3.0f64.sqrt() + 1e-6;
        let near = (near * near) as f32;
        let mut seen = false;
        touched(frame, t, |at| {
            seen |= self.from_outside.values()[at] <= near
        });
        seen
    }

    /// The border of the body as triangles over shared corners, facing out.
    pub fn border(&self) -> (Vec<DVec3>, Vec<[u32; 3]>) {
        let frame = self.body.frame();
        let [nx, ny, nz] = frame.dims;
        let wide = [nx + 1, ny + 1];
        let mut place = std::collections::HashMap::new();
        let (mut points, mut triangles) = (Vec::new(), Vec::new());
        let mut corner = |c: [usize; 3]| {
            let key = c[0] + wide[0] * (c[1] + wide[1] * c[2]);
            *place.entry(key).or_insert_with(|| {
                let at = DVec3::new(c[0] as f64, c[1] as f64, c[2] as f64);
                points.push(frame.origin + at * frame.cell);
                points.len() as u32 - 1
            })
        };
        let full = |c: [usize; 3]| self.body.get(c);
        for k in 0..nz {
            for j in 0..ny {
                for i in 0..nx {
                    let c = [i, j, k];
                    if !full(c) {
                        continue;
                    }
                    for axis in 0..3 {
                        let (u, v) = ((axis + 1) % 3, (axis + 2) % 3);
                        for up in [false, true] {
                            let mut next = c;
                            let edge = match up {
                                true => c[axis] + 1 == frame.dims[axis],
                                false => c[axis] == 0,
                            };
                            if !edge {
                                next[axis] = if up { c[axis] + 1 } else { c[axis] - 1 };
                                if full(next) {
                                    continue;
                                }
                            }
                            let mut at = |du: usize, dv: usize| {
                                let mut p = c;
                                p[axis] += usize::from(up);
                                p[u] += du;
                                p[v] += dv;
                                corner(p)
                            };
                            let [a, b, c, d] = [at(0, 0), at(1, 0), at(1, 1), at(0, 1)];
                            match up {
                                true => triangles.extend([[a, b, c], [a, c, d]]),
                                false => triangles.extend([[a, c, b], [a, d, c]]),
                            }
                        }
                    }
                }
            }
        }
        (points, triangles)
    }
}

#[cfg(test)]
#[path = "skin_tests.rs"]
mod tests;

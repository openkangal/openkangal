// SPDX-License-Identifier: AGPL-3.0-or-later
//! What holds a print down on the plate: a brim round its first layer, or a
//! raft under it, drawn as plates of whole layers.

use super::contour::{thinned, Field};
use super::Tri3;
use glam::{DVec2, DVec3};
use kangal_kernel::profile::{area, contains, triangulate};

/// Steps across the longer side of a foot, and along its width at least.
const STEPS: f64 = 300.0;
const ACROSS: f64 = 8.0;

/// Whole layers under a print.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Raft {
    /// How far it stands out all round, mm.
    pub out: f64,
    pub layers: usize,
    /// The height of a layer, mm.
    pub layer: f64,
    /// Between the raft and the print, mm.
    pub gap: f64,
}

impl Raft {
    /// How high the print is lifted, mm.
    pub fn lift(&self) -> f64 {
        self.layers as f64 * self.layer + self.gap
    }
}

/// A brim one layer high and `width` wide round what stands on the plate,
/// `gap` away from it. `None`: nothing stands there, or it has no width.
pub fn brim(tris: &[Tri3], layer: f64, width: f64, gap: f64) -> Option<Vec<Tri3>> {
    let away = Away::of(tris, 0.5 * layer, width)?;
    let rings = away.rings(|d| (width - d).min(d - gap));
    slab(&rings, 0.0, layer)
}

/// The raft under what stands on the plate, itself on the plate; the print
/// goes up by [`Raft::lift`].
pub fn raft(tris: &[Tri3], raft: &Raft) -> Option<Vec<Tri3>> {
    let away = Away::of(tris, 0.5 * raft.layer, raft.out)?;
    let rings = away.rings(|d| raft.out - d);
    slab(&rings, 0.0, raft.layers as f64 * raft.layer)
}

/// How far each point of a grid is from the cut through the print, below 0 in
/// it.
struct Away {
    field: Field,
}

impl Away {
    fn of(tris: &[Tri3], height: f64, width: f64) -> Option<Away> {
        if !(width > 0.0 && height > 0.0) {
            return None;
        }
        let cut: Vec<Crossing> = tris.iter().filter_map(|t| crossed(t, height)).collect();
        let all = cut.iter().flat_map(|c| &c.ends);
        let (lo, hi) = all.fold((DVec2::INFINITY, DVec2::NEG_INFINITY), |(lo, hi), p| {
            (lo.min(*p), hi.max(*p))
        });
        if !lo.cmple(hi).all() {
            return None;
        }
        let (lo, hi) = (lo - DVec2::splat(width), hi + DVec2::splat(width));
        let step = ((hi - lo).max_element() / STEPS).min(width / ACROSS);
        let mut field = Field::round(lo, hi, step, f64::INFINITY);
        let [nx, ny] = field.size;
        // The distances from each piece, no farther than they are asked for.
        let reach = width + 2.0 * field.step;
        for Crossing { ends: [a, b], .. } in &cut {
            let from = (a.min(*b) - DVec2::splat(reach) - field.origin) / field.step;
            let to = (a.max(*b) + DVec2::splat(reach) - field.origin) / field.step;
            for j in from.y.max(0.0) as usize..=(to.y.max(0.0) as usize).min(ny - 1) {
                for i in from.x.max(0.0) as usize..=(to.x.max(0.0) as usize).min(nx - 1) {
                    let d = off(field.at(i, j), *a, *b);
                    let own = &mut field.values[j * nx + i];
                    *own = own.min(d);
                }
            }
        }
        // Inside is where a line along x has gone into more bodies than out
        // of: a support may reach into the part.
        for j in 0..ny {
            let y = field.at(0, j).y;
            let mut at: Vec<(f64, i32)> = Vec::new();
            for c in &cut {
                let [a, b] = c.ends;
                if (a.y > y) != (b.y > y) {
                    at.push((a.x + (y - a.y) / (b.y - a.y) * (b.x - a.x), c.into));
                }
            }
            at.sort_by(|a, b| a.0.total_cmp(&b.0));
            let (mut next, mut depth) = (0, 0);
            for i in 0..nx {
                let x = field.at(i, j).x;
                while next < at.len() && at[next].0 < x {
                    depth += at[next].1;
                    next += 1;
                }
                if depth > 0 {
                    let own = &mut field.values[j * nx + i];
                    *own = -own.abs();
                }
            }
        }
        Some(Away { field })
    }

    /// The borders of where `inside` of the distance is above 0.
    fn rings(&self, inside: impl Fn(f64) -> f64) -> Vec<Vec<DVec2>> {
        let f = &self.field;
        let far = 1e3 * f.step;
        let own = |v: &f64| inside(v.clamp(-far, far)).clamp(-far, far);
        let drawn = Field {
            values: f.values.iter().map(own).collect(),
            ..*f
        };
        let lines = drawn.lines();
        lines
            .iter()
            .map(|r| thinned(r, 0.05 * f.step))
            .filter(|r| r.len() > 2)
            .collect()
    }
}

/// Where a triangle crosses a height.
struct Crossing {
    ends: [DVec2; 2],
    /// 1 where a line along x goes into the material there, -1 where it goes
    /// out.
    into: i32,
}

fn crossed(t: &Tri3, z: f64) -> Option<Crossing> {
    let mut at = [DVec2::ZERO; 2];
    let mut n = 0;
    for k in 0..3 {
        let (p, q) = (t[k], t[(k + 1) % 3]);
        if (p.z > z) != (q.z > z) && n < 2 {
            at[n] = p.lerp(q, (z - p.z) / (q.z - p.z)).truncate();
            n += 1;
        }
    }
    let along = (t[1] - t[0]).cross(t[2] - t[0]).x;
    (n == 2).then_some(Crossing {
        ends: at,
        into: if along < 0.0 { 1 } else { -1 },
    })
}

fn off(p: DVec2, a: DVec2, b: DVec2) -> f64 {
    let d = b - a;
    let t = (p - a).dot(d) / d.length_squared().max(f64::MIN_POSITIVE);
    p.distance(a + d * t.clamp(0.0, 1.0))
}

/// A plate from `low` to `high` with the outlines `rings`: outer ones
/// counter-clockwise, holes clockwise.
fn slab(rings: &[Vec<DVec2>], low: f64, high: f64) -> Option<Vec<Tri3>> {
    let mut out: Vec<Tri3> = Vec::new();
    for outer in rings.iter().filter(|r| area(r) > 0.0) {
        // A hole belongs to the smallest outline round it.
        let round = |h: &Vec<DVec2>| {
            let all = rings.iter().filter(|r| area(r) > 0.0 && contains(r, h[0]));
            all.map(|r| area(r)).fold(f64::INFINITY, f64::min)
        };
        let own = area(outer);
        let holes: Vec<Vec<DVec2>> = (rings.iter())
            .filter(|h| area(h) < 0.0 && contains(outer, h[0]) && round(h) >= own)
            .cloned()
            .collect();
        let (points, flat) = triangulate(outer, &holes);
        for [a, b, c] in flat {
            let [a, b, c] = [a, b, c].map(|k| points[k]);
            // Whichever way round they came: the upper side looks up.
            let [a, b, c] = match (b - a).perp_dot(c - a) < 0.0 {
                true => [a, c, b],
                false => [a, b, c],
            };
            out.push([a, b, c].map(|p| p.extend(high)));
            out.push([a, c, b].map(|p| p.extend(low)));
        }
        for ring in std::iter::once(outer).chain(&holes) {
            for k in 0..ring.len() {
                let (a, b) = (ring[k], ring[(k + 1) % ring.len()]);
                let [la, lb]: [DVec3; 2] = [a.extend(low), b.extend(low)];
                let [ha, hb]: [DVec3; 2] = [a.extend(high), b.extend(high)];
                out.push([la, lb, hb]);
                out.push([la, hb, ha]);
            }
        }
    }
    (!out.is_empty()).then_some(out)
}

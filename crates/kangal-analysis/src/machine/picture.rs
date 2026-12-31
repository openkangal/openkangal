// SPDX-License-Identifier: AGPL-3.0-or-later
//! The section as a picture for every angle of the rotor: the flux density in
//! it and the lines of flux. What was computed for one part is shown all round.

use super::{Across, Machine};
use glam::DVec3;
use kangal_machine::field::Sheet;
use kangal_machine::plane::{apart, polar, turned};
use kangal_machine::{Field, State, P};
use std::collections::HashMap;
use std::f64::consts::TAU;

/// Lines of flux from the lowest to the highest potential.
const LINES: usize = 17;

#[derive(Clone, Debug, Default)]
pub struct MachinePicture {
    /// In space, the rotor as drawn.
    pub nodes: Vec<DVec3>,
    pub triangles: Vec<[u32; 3]>,
    pub steps: Vec<MachineStep>,
}

#[derive(Clone, Debug, Default)]
pub struct MachineStep {
    /// rad of the rotor.
    pub angle: f64,
    /// Of each node, mm.
    pub moved: Vec<DVec3>,
    /// V·s/mm².
    pub flux: Vec<DVec3>,
    /// Lines of flux.
    pub lines: Vec<Vec<DVec3>>,
}

/// So many parts are shown: as many as were drawn, the computed one alone when
/// only a part was.
fn copies(m: &Machine) -> usize {
    if m.drawn > 1 {
        1
    } else {
        m.plan.sectors
    }
}

/// The way round of copy `k` and the sign of its field.
fn placed(m: &Machine, k: usize) -> (f64, f64) {
    let sign = if m.plan.opposite && k % 2 == 1 {
        -1.0
    } else {
        1.0
    };
    (TAU * k as f64 / m.plan.sectors as f64, sign)
}

/// The places on the sides of the triangles where the potential has a value,
/// joined to ways.
fn lines_at(points: &[P], triangles: &[[u32; 3]], a: &[f64], level: f64) -> Vec<Vec<P>> {
    // Points of neighbours with other fillings stand at the same place.
    let key = |p: P| p.map(|x| (x * 1e4).round() as i64);
    let mut next: HashMap<[i64; 2], Vec<P>> = HashMap::new();
    for t in triangles {
        let mut cuts = Vec::new();
        for k in 0..3 {
            let (i, j) = (t[k] as usize, t[(k + 1) % 3] as usize);
            // The same way on both sides of an edge.
            let (i, j) = if key(points[i]) < key(points[j]) {
                (i, j)
            } else {
                (j, i)
            };
            if (a[i] < level) != (a[j] < level) {
                let s = (level - a[i]) / (a[j] - a[i]);
                cuts.push([0, 1].map(|c| points[i][c] + s * (points[j][c] - points[i][c])));
            }
        }
        if let [p, q] = cuts[..] {
            if key(p) != key(q) {
                next.entry(key(p)).or_default().push(q);
                next.entry(key(q)).or_default().push(p);
            }
        }
    }
    let mut out = Vec::new();
    // From the ends first, then what is closed.
    let mut starts: Vec<[i64; 2]> = next.keys().copied().collect();
    starts.sort_by_key(|k| (next[k].len() != 1, *k));
    for start in starts {
        let mut way: Vec<P> = Vec::new();
        let mut at = start;
        while let Some(q) = next.get_mut(&at).and_then(Vec::pop) {
            if way.is_empty() {
                way.push(at.map(|x| x as f64 * 1e-4));
            }
            let there = key(q);
            if let Some(back) = next.get_mut(&there) {
                if let Some(n) = back.iter().position(|p| key(*p) == at) {
                    back.swap_remove(n);
                }
            }
            way.push(q);
            at = there;
        }
        if way.len() > 1 {
            out.push(way);
        }
    }
    out
}

pub(super) fn picture(
    m: &Machine,
    field: &Field,
    states: &[&State],
    across: &Across,
    height: f64,
) -> MachinePicture {
    let sheet: Sheet = field.sheet();
    let count = sheet.points.len() as u32;
    let mut out = MachinePicture::default();
    let copies: Vec<(f64, f64)> = (0..copies(m)).map(|k| placed(m, k)).collect();
    for (k, (angle, _)) in (0u32..).zip(&copies) {
        let own = sheet
            .points
            .iter()
            .map(|p| across.out(turned(*p, *angle), height));
        out.nodes.extend(own);
        let own = sheet.triangles.iter().map(|t| t.map(|n| n + k * count));
        out.triangles.extend(own);
    }
    let all: Vec<_> = states.iter().map(|s| field.on_sheet(s, &sheet)).collect();
    let most = all
        .iter()
        .flat_map(|a| &a.1)
        .fold(0.0, |m: f64, v| m.max(v.abs()));
    for (s, (flux, potential)) in states.iter().zip(&all) {
        let now: Vec<P> = sheet
            .points
            .iter()
            .zip(&sheet.turns)
            .map(|(p, turns)| if *turns { turned(*p, s.angle) } else { *p })
            .collect();
        let mut step = MachineStep {
            angle: s.angle,
            ..MachineStep::default()
        };
        let lines: Vec<Vec<P>> = (0..LINES)
            .flat_map(|i| {
                let level = most * (2.0 * (i as f64 + 0.5) / LINES as f64 - 1.0);
                lines_at(&now, &sheet.triangles, potential, level)
            })
            .collect();
        for (angle, sign) in &copies {
            for ((from, to), b) in sheet.points.iter().zip(&now).zip(flux) {
                let way = [to[0] - from[0], to[1] - from[1]];
                step.moved.push(across.vector(turned(way, *angle)));
                step.flux.push(across.vector(turned(*b, *angle)) * *sign);
            }
            let own = lines.iter().map(|l| -> Vec<DVec3> {
                l.iter()
                    .map(|p| across.out(turned(*p, *angle), height))
                    .collect()
            });
            step.lines.extend(own);
        }
        out.steps.push(step);
    }
    out
}

/// Every triangle of the computed part at all its places in the drawing: its
/// number, the region it lies in there, its middle and its area.
pub(super) fn in_drawing(m: &Machine, field: &Field) -> Vec<(usize, u32, P, f64)> {
    let areas = field.triangle_areas();
    let inner = m.plan.inner.len();
    let regions: Vec<_> = m.plan.inner.iter().chain(&m.plan.outer).collect();
    // Where each region lies, to look only at those near.
    let reach: Vec<([f64; 2], f64, f64)> = regions
        .iter()
        .map(|r| {
            let (_, c) = r.outline.area();
            let middle = kangal_machine::plane::angle_of(c);
            let all = r.outline.loops.iter().flatten();
            let wide = kangal_field::largest(
                all.map(|p| apart(kangal_machine::plane::angle_of(*p), middle).abs()),
            );
            let wide = if r.outline.is_round() { TAU } else { wide };
            (r.outline.radii(), middle, wide)
        })
        .collect();
    let mut out = Vec::new();
    for (t, area) in areas.iter().enumerate() {
        let Some(own) = field.region_of(t) else {
            continue;
        };
        let c = field.corners_of(t);
        let p = [0, 1].map(|k| (c[0][k] + c[1][k] + c[2][k]) / 3.0);
        let (r, a) = (p[0].hypot(p[1]), kangal_machine::plane::angle_of(p));
        let side = if (own as usize) < inner {
            0..inner
        } else {
            inner..regions.len()
        };
        for k in 0..copies(m) {
            let (angle, _) = placed(m, k);
            let q = polar(r, a + angle);
            let near = |i: &usize| {
                let ([low, high], middle, wide) = reach[*i];
                r >= low - 1e-3 && r <= high + 1e-3 && apart(a + angle, middle).abs() <= wide + 1e-3
            };
            let mut all = side.clone().filter(near);
            let there = if k == 0 {
                Some(own as usize)
            } else {
                all.find(|i| regions[*i].outline.has(q))
            };
            if let Some(i) = there {
                out.push((t, i as u32, q, *area));
            }
        }
    }
    out
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn lines_of_one_value_are_joined() {
        // A potential that rises along x over two triangles of a square.
        let points = [[0.0, 0.0], [1.0, 0.0], [1.0, 1.0], [0.0, 1.0]];
        let a = [0.0, 1.0, 1.0, 0.0];
        let all = lines_at(&points, &[[0, 1, 2], [0, 2, 3]], &a, 0.25);
        assert_eq!((all.len(), all[0].len()), (1, 3));
        assert!(all[0].iter().all(|p| (p[0] - 0.25).abs() < 1e-3));
    }
}

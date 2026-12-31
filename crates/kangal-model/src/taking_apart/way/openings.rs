// SPDX-License-Identifier: AGPL-3.0-or-later
//! Places from which the part leaves straight, deep in the product
//! (docs/design/way-out.md, "Openings"). By chance a place in front of a narrow
//! opening is hardly ever met; here all are looked at on a grid: seen along a
//! way, how deep does the part, turned so, still see nothing before it?

use super::super::blocks::Grid;
use super::motion::{Pose, Scene};
use super::search::{square_turns, Chance, AXES};
use super::tree::{bounds, Tri};
use glam::{DMat3, DVec2, DVec3};
use kangal_kernel::parallel;

/// Points of the grid on the longer side of the product.
const SIDE: f64 = 64.0;
/// Places taken for one turn and one way.
const MOST: usize = 3;
/// How often a place that is not free is tried again a little beside.
const TRIES: usize = 24;

/// The grid over what lies between `lo` and `hi`, seen along `d`.
fn grid(d: DVec3, (lo, hi): (DVec3, DVec3), step: Option<f64>) -> Grid {
    let (u, v) = d.any_orthonormal_pair();
    // Both are axes: the box is as wide along them as its corners say.
    let on = |a: DVec3| [lo.dot(a).min(hi.dot(a)), lo.dot(a).max(hi.dot(a))];
    let (a, b) = (on(u), on(v));
    let size = DVec2::new(a[1] - a[0], b[1] - b[0]);
    let step = step.unwrap_or(size.max_element().max(1e-6) / SIDE);
    let count = (size / step).floor().as_uvec2() + glam::UVec2::ONE;
    Grid {
        u,
        v,
        d,
        from: DVec2::new(a[0], b[0]),
        step,
        nu: count.x as usize,
        nv: count.y as usize,
    }
}

/// The free places found, for every way the part stands square to the axes and
/// every way along them.
pub fn openings(
    scene: &Scene,
    rest: (DVec3, DVec3),
    start: &Pose,
    late: &(dyn Fn() -> bool + Sync),
) -> Vec<Pose> {
    let fronts: Vec<(Grid, Vec<f64>)> = parallel::map(AXES.len(), |k| {
        let grid = grid(AXES[k], rest, None);
        let front = grid.depths(scene.rest.tris(), f64::NEG_INFINITY, f64::max);
        (grid, front)
    });
    let turns = square_turns();
    let found = parallel::map(turns.len() * AXES.len(), |k| {
        if late() {
            return Vec::new();
        }
        let turn = (turns[k / AXES.len()] * start.turn).normalize();
        let as_matrix = DMat3::from_quat(turn);
        let tris = scene.part.tris().iter();
        let tris: Vec<Tri> = tris.map(|t| t.map(|p| as_matrix * p)).collect();
        let (over, front) = &fronts[k % AXES.len()];
        let mut chance = Chance::new(k as u64);
        let deep = deepest(over, front, &tris, rest);
        let free = deep.into_iter().filter_map(|at| {
            (0..TRIES).find_map(|n| {
                let mut beside = || match n {
                    0 => 0.0,
                    _ => 1.5 * over.step * chance.around(),
                };
                let by = over.u * beside() + over.v * beside();
                let pose = Pose {
                    at: at + by + over.d * (2.0 * scene.least),
                    turn,
                };
                scene.is_free(&pose).then_some(pose)
            })
        });
        free.collect()
    });
    found.into_iter().flatten().collect()
}

/// The deepest places of the part `tris` (from its middle, turned) from which
/// nothing lies before it along the way of the grid `over`; `front`: how far
/// the rest reaches there.
fn deepest(over: &Grid, front: &[f64], tris: &[Tri], rest: (DVec3, DVec3)) -> Vec<DVec3> {
    let own = grid(over.d, bounds(tris), Some(over.step));
    let back = own.depths(tris, f64::INFINITY, f64::min);
    let along = |p: DVec3| p.dot(over.d);
    let begins = tris.iter().flatten().map(|p| along(*p));
    // Set down further along than this the part is outside.
    let top = along(rest.0).max(along(rest.1)) - begins.fold(f64::INFINITY, f64::min);
    // A place no deeper than this into the product helps nobody.
    let low = top - 0.05 * along(rest.1 - rest.0).abs();
    let (wide, high) = (over.nu + own.nu - 1, over.nv + own.nv - 1);
    let mut depth = vec![f64::NEG_INFINITY; wide * high];
    for b in 0..high {
        for a in 0..wide {
            // The grids lie on each other from here to there.
            let (i0, i1) = ((own.nu - 1).saturating_sub(a), own.nu.min(wide - a));
            let (j0, j1) = ((own.nv - 1).saturating_sub(b), own.nv.min(high - b));
            let least = &mut depth[b * wide + a];
            'all: for j in j0..j1 {
                let row = (j + b + 1 - own.nv) * over.nu + a;
                for i in i0..i1 {
                    let need = front[row + i + 1 - own.nu] - back[j * own.nu + i];
                    if need > *least {
                        *least = need;
                        if need >= low {
                            break 'all;
                        }
                    }
                }
            }
        }
    }
    // The middle of an opening before its edge: what lies around counts too.
    let around = |a: usize, b: usize| {
        let own = depth[b * wide + a];
        let mut sum = 0.0;
        for (p, q) in (0..5).flat_map(|p| (0..5).map(move |q| (a + p, b + q))) {
            let inside = p >= 2 && q >= 2 && p - 2 < wide && q - 2 < high;
            let beside = inside.then(|| depth[(q - 2) * wide + p - 2]);
            sum += beside.map_or(top, |d| d.clamp(own.min(top), top));
        }
        own + sum / 25.0
    };
    let mut open: Vec<(f64, usize, usize)> = Vec::new();
    for b in 0..high {
        for a in 0..wide {
            let own = depth[b * wide + a];
            if own.is_finite() && own < low {
                open.push((around(a, b), a, b));
            }
        }
    }
    let apart = [own.nu, own.nv].map(|n| (n / 2).max(3));
    let mut out = Vec::new();
    while let Some(&(_, a, b)) = open.iter().min_by(|x, y| x.0.total_cmp(&y.0)) {
        let shift = |at: usize, n: usize| (at as f64 + 1.0 - n as f64) * over.step;
        out.push(
            over.u * (over.from.x + shift(a, own.nu) - own.from.x)
                + over.v * (over.from.y + shift(b, own.nv) - own.from.y)
                + over.d * depth[b * wide + a],
        );
        if out.len() == MOST {
            break;
        }
        open.retain(|o| o.1.abs_diff(a) > apart[0] || o.2.abs_diff(b) > apart[1]);
    }
    out
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Branches that hold what needs holding (docs/design/infill.md, *Tree*).
//!
//! A branch begins under every place of an even pattern where the body has a
//! flat or gently sloping top. Going down, two branches lean towards each
//! other and become one, and one beside a wall leans on it, never more than
//! 45 degrees off the build direction. So a printer can lay every branch on
//! what is below, and there is ever less of them.

use super::Outline;
use glam::{DVec2, DVec3};
use std::collections::HashMap;
use std::fmt;

/// The most branches that may begin.
const MOST: usize = 20_000;
/// A top steeper than this (the cosine from the build direction) holds itself.
const GENTLE: f64 = 0.65;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum TreeError {
    TooFine,
    Stopped,
}

impl fmt::Display for TreeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            TreeError::TooFine => write!(f, "over {MOST} branches: take a larger cell"),
            TreeError::Stopped => f.write_str("stopped"),
        }
    }
}

impl std::error::Error for TreeError {}

/// The middle lines of the branches, in the axes of the fill.
#[derive(Debug)]
pub struct Tree {
    pub branches: Vec<[DVec3; 2]>,
    /// The side of a box of the list below; nothing farther is told.
    side: f64,
    boxes: HashMap<[i32; 3], Vec<u32>>,
}

/// A branch on its way down.
#[derive(Clone, Copy)]
struct Tip {
    at: DVec3,
    /// The piece it draws now.
    piece: Option<usize>,
}

fn between(a: DVec3, b: DVec3, p: DVec3) -> f64 {
    let way = b - a;
    let t = (p - a).dot(way) / way.length_squared().max(1e-300);
    p.distance(a + way * t.clamp(0.0, 1.0))
}

impl Tree {
    /// The branches in the body where `value` (in the axes of the fill) is
    /// below zero; one for each `cell` under a top, `wall` thick.
    pub fn new(
        outline: &Outline,
        (lo, hi): (DVec3, DVec3),
        cell: f64,
        wall: f64,
        value: &(dyn Fn(DVec3) -> f64 + Sync),
        stopped: &(dyn Fn() -> bool + Sync),
    ) -> Result<Tree, TreeError> {
        let (lo, hi) = outline.axes().local_box(lo, hi);
        let mut waiting = tops(outline, (lo, hi), cell, value, stopped)?;
        waiting.sort_by(|a, b| a.z.total_cmp(&b.z));
        let down = outline.step().max(cell / 6.0);
        let mut branches: Vec<[DVec3; 2]> = Vec::new();
        let mut tips: Vec<Tip> = Vec::new();
        let mut height = hi.z;
        while height > lo.z {
            if stopped() {
                return Err(TreeError::Stopped);
            }
            let next = height - down;
            while waiting.last().is_some_and(|t| t.z > next) {
                let at = waiting.pop().unwrap_or_default();
                tips.push(Tip { at, piece: None });
            }
            tips = descend(outline, &tips, next, wall, value, &mut branches);
            height = next;
        }
        let side = (0.5 * cell).max(2.0 * wall);
        let mut boxes: HashMap<[i32; 3], Vec<u32>> = HashMap::new();
        for (n, [a, b]) in branches.iter().enumerate() {
            let from = ((a.min(*b) - side) / side).floor().as_ivec3();
            let to = ((a.max(*b) + side) / side).floor().as_ivec3();
            for x in from.x..=to.x {
                for y in from.y..=to.y {
                    for z in from.z..=to.z {
                        let middle = (DVec3::new(x.into(), y.into(), z.into()) + 0.5) * side;
                        // Its corners are less than 0.87 sides away.
                        if between(*a, *b, middle) < 1.87 * side {
                            boxes.entry([x, y, z]).or_default().push(n as u32);
                        }
                    }
                }
            }
        }
        Ok(Tree {
            branches,
            side,
            boxes,
        })
    }

    /// From `q` to the nearest middle line; no more than the side of a box.
    pub(super) fn distance(&self, q: DVec3) -> f64 {
        let at = (q / self.side).floor().as_ivec3().to_array();
        let near = self.boxes.get(&at).into_iter().flatten();
        near.fold(self.side, |d, n| {
            let [a, b] = self.branches[*n as usize];
            d.min(between(a, b, q))
        })
    }
}

/// The places under the tops of the body that need holding.
fn tops(
    outline: &Outline,
    (lo, hi): (DVec3, DVec3),
    cell: f64,
    value: &(dyn Fn(DVec3) -> f64 + Sync),
    stopped: &(dyn Fn() -> bool + Sync),
) -> Result<Vec<DVec3>, TreeError> {
    let count = |a: f64| ((0.5 * a / cell).floor()).max(0.0);
    let middle = 0.5 * (lo + hi);
    let (nx, ny) = (count(hi.x - lo.x), count(hi.y - lo.y));
    if (2.0 * nx + 1.0) * (2.0 * ny + 1.0) > 4.0 * MOST as f64 {
        return Err(TreeError::TooFine);
    }
    let (wide, deep) = (2 * nx as usize + 1, 2 * ny as usize + 1);
    let step = outline.step();
    let found = kangal_voxel::threads::map(wide * deep, |n| {
        let mut out = Vec::new();
        let x = middle.x + ((n % wide) as f64 - nx) * cell;
        let y = middle.y + ((n / wide) as f64 - ny) * cell;
        let at = |z: f64| value(DVec3::new(x, y, z));
        let (mut z, mut before) = (hi.z + 0.5 * step, at(hi.z + 0.5 * step));
        while z > lo.z && !stopped() {
            let next = z - 0.5 * step;
            let v = at(next);
            if v < 0.0 && before >= 0.0 {
                let (mut out_z, mut in_z) = (z, next);
                for _ in 0..30 {
                    let m = 0.5 * (out_z + in_z);
                    if at(m) < 0.0 {
                        in_z = m;
                    } else {
                        out_z = m;
                    }
                }
                let top = DVec3::new(x, y, in_z);
                let h = 1e-3 * step;
                let slope = |a: DVec3| value(top + a * h) - value(top - a * h);
                let normal = DVec3::new(slope(DVec3::X), slope(DVec3::Y), slope(DVec3::Z));
                if normal.normalize_or_zero().z >= GENTLE {
                    out.push(top);
                }
            }
            (z, before) = (next, v);
        }
        out
    });
    if stopped() {
        return Err(TreeError::Stopped);
    }
    let all = found.concat();
    if all.len() > MOST {
        return Err(TreeError::TooFine);
    }
    Ok(all)
}

/// The nearest other tip of each, by its number and distance.
fn neighbours(tips: &[Tip]) -> Vec<Option<(usize, f64)>> {
    let flat: Vec<DVec2> = tips.iter().map(|t| t.at.truncate()).collect();
    // From left to right: only those less far along x than the nearest so far.
    let mut row: Vec<usize> = (0..tips.len()).collect();
    row.sort_by(|a, b| flat[*a].x.total_cmp(&flat[*b].x).then(a.cmp(b)));
    let mut out = vec![None; tips.len()];
    for (place, &own) in row.iter().enumerate() {
        let mut best: Option<(usize, f64)> = None;
        let mut look = |others: &mut dyn Iterator<Item = &usize>| {
            for &n in others {
                let most = best.map_or(f64::INFINITY, |b| b.1);
                if (flat[n].x - flat[own].x).abs() > most {
                    break;
                }
                let d = flat[n].distance(flat[own]);
                if best.is_none_or(|b| d < b.1 || (d == b.1 && n < b.0)) {
                    best = Some((n, d));
                }
            }
        };
        look(&mut row[place + 1..].iter());
        look(&mut row[..place].iter().rev());
        out[own] = best;
    }
    out
}

/// Where the body ends on the straight `way` from `from`: a place just outside.
/// `None`: not on this way.
fn edge(from: DVec3, way: DVec3, value: &(dyn Fn(DVec3) -> f64 + Sync)) -> Option<DVec3> {
    if value(from) >= 0.0 {
        return Some(from);
    }
    if value(from + way) < 0.0 {
        return None;
    }
    let (mut inside, mut outside) = (0.0, 1.0);
    for _ in 0..40 {
        let middle = 0.5 * (inside + outside);
        if value(from + way * middle) < 0.0 {
            inside = middle;
        } else {
            outside = middle;
        }
    }
    Some(from + way * outside)
}

/// Takes every tip down to `height`.
fn descend(
    outline: &Outline,
    tips: &[Tip],
    height: f64,
    wall: f64,
    value: &(dyn Fn(DVec3) -> f64 + Sync),
    branches: &mut Vec<[DVec3; 2]>,
) -> Vec<Tip> {
    let near = neighbours(tips);
    let mut left: Vec<Tip> = Vec::new();
    for (n, tip) in tips.iter().enumerate() {
        let down = tip.at.z - height;
        let flat = tip.at.truncate();
        let depth = outline.depth_local(tip.at);
        let other = near[n].map(|(m, d)| {
            // Two that are nearest to each other meet halfway.
            let both = near[m].is_some_and(|b| b.0 == n);
            (tips[m].at.truncate(), if both { 0.5 * d } else { d })
        });
        let to_wall = other.is_none_or(|(_, way)| depth < way);
        let (aim, way) = if to_wall {
            let h = outline.step();
            let slope = |a: DVec3| {
                outline.depth_local(tip.at + a * h) - outline.depth_local(tip.at - a * h)
            };
            let out = -DVec2::new(slope(DVec3::X), slope(DVec3::Y)).normalize_or_zero();
            (out, depth.max(0.0))
        } else {
            let (place, way) = other.unwrap_or_default();
            ((place - flat).normalize_or_zero(), way)
        };
        // How far in is read off a grid, and beside a corner the way there is
        // longer than that: a branch stands only where the body really ends.
        let wall_at = (to_wall && way <= down)
            .then(|| edge(flat.extend(height), aim.extend(0.0) * down, value))
            .flatten();
        let next = wall_at.unwrap_or_else(|| (flat + aim * way.min(down)).extend(height));
        let straight = tip.piece.filter(|p| {
            let [a, b] = branches[*p];
            (b - a)
                .normalize_or_zero()
                .dot((next - b).normalize_or_zero())
                > 1.0 - 1e-9
        });
        let piece = match straight {
            Some(p) => {
                branches[p][1] = next;
                p
            }
            None => {
                branches.push([tip.at, next]);
                branches.len() - 1
            }
        };
        // On a wall or a floor it stands.
        let stands = wall_at.is_some() || value(next) >= 0.0;
        if !stands {
            left.push(Tip {
                at: next,
                piece: Some(piece),
            });
        }
    }
    // Those that met go on as one.
    let same = 0.5 * wall;
    let mut places: HashMap<[i64; 2], Vec<DVec2>> = HashMap::new();
    left.retain(|t| {
        let p = t.at.truncate();
        let [x, y] = (p / same).floor().to_array().map(|v| v as i64);
        for i in x - 1..=x + 1 {
            for j in y - 1..=y + 1 {
                let near = places.get(&[i, j]).into_iter().flatten();
                if near.into_iter().any(|q| q.distance(p) < same) {
                    return false;
                }
            }
        }
        places.entry([x, y]).or_default().push(p);
        true
    });
    left
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! The way the surface looks at every point of a cloud: the plane of its
//! neighbours, turned to the same side from point to point (H. Hoppe and
//! others, 1992).

use super::near::Near;
use glam::DVec3;
use kangal_mesh::best_fit::eigen::eigen;
use kangal_voxel::threads;
use std::cmp::Ordering;
use std::collections::BinaryHeap;

/// Neighbours a plane is laid through. Fewer follow the noise, more go round
/// edges.
pub(super) const NEIGHBOURS: usize = 12;

/// What is known of the surface at each point.
pub(super) struct Around {
    pub neighbours: Vec<Vec<u32>>,
    pub normals: Vec<DVec3>,
    /// The area each point stands for.
    pub areas: Vec<f64>,
}

pub(super) fn around(points: &[DVec3], near: &Near, given: Option<&[DVec3]>) -> Around {
    const SHARE: usize = 512;
    let own = |k: usize| {
        let found = near.nearest(points[k], NEIGHBOURS + 1);
        let count = found.len().max(1) as f64;
        let at = |i: &(f64, u32)| points[i.1 as usize];
        let middle = found.iter().map(at).sum::<DVec3>() / count;
        let mut m = [[0.0; 3]; 3];
        for p in found.iter().map(at) {
            let d = (p - middle).to_array();
            for i in 0..3 {
                for j in 0..3 {
                    m[i][j] += d[i] * d[j];
                }
            }
        }
        let normal = DVec3::from_array(eigen(m).1[0]).normalize_or_zero();
        let far = found.last().map_or(0.0, |f| f.0);
        // The disc to the last neighbour holds the others and half of that one.
        let area = std::f64::consts::PI * far / (found.len() as f64 - 0.5).max(1.0);
        let others: Vec<u32> = found
            .iter()
            .map(|f| f.1)
            .filter(|i| *i != k as u32)
            .collect();
        (others, normal, area)
    };
    let share = |s: usize| {
        let end = points.len().min((s + 1) * SHARE);
        (s * SHARE..end).map(own).collect::<Vec<_>>()
    };
    let all = threads::map(points.len().div_ceil(SHARE), share).concat();
    let mut out = Around {
        neighbours: Vec::with_capacity(all.len()),
        normals: Vec::with_capacity(all.len()),
        areas: Vec::with_capacity(all.len()),
    };
    for (neighbours, normal, area) in all {
        out.neighbours.push(neighbours);
        out.normals.push(normal);
        out.areas.push(area);
    }
    match given {
        // The file knows the side; the plane is ours.
        Some(given) => {
            for (n, g) in out.normals.iter_mut().zip(given) {
                if n.dot(*g) < 0.0 {
                    *n = -*n;
                }
            }
        }
        None => turn(points, &mut out),
    }
    out
}

struct Step {
    /// How much two directions differ, either way round.
    bend: f64,
    from: u32,
    to: u32,
}

impl PartialEq for Step {
    fn eq(&self, other: &Step) -> bool {
        self.cmp(other) == Ordering::Equal
    }
}

impl Eq for Step {}

impl PartialOrd for Step {
    fn partial_cmp(&self, other: &Step) -> Option<Ordering> {
        Some(self.cmp(other))
    }
}

impl Ord for Step {
    /// The least bend is the greatest: a heap gives that one first.
    fn cmp(&self, other: &Step) -> Ordering {
        (other.bend.total_cmp(&self.bend))
            .then(other.to.cmp(&self.to))
            .then(other.from.cmp(&self.from))
    }
}

/// Turns all directions to one side, from the highest point (which looks up)
/// over the least bends first.
fn turn(points: &[DVec3], a: &mut Around) {
    // Neighbours both ways: a point beside a dense place knows of that alone.
    let mut both = a.neighbours.clone();
    for (k, own) in a.neighbours.iter().enumerate() {
        for i in own {
            both[*i as usize].push(k as u32);
        }
    }
    let mut order: Vec<u32> = (0..points.len() as u32).collect();
    order.sort_by(|i, j| points[*j as usize].z.total_cmp(&points[*i as usize].z));
    let mut done = vec![false; points.len()];
    for first in order {
        if done[first as usize] {
            continue;
        }
        // The highest of a piece that hangs together.
        if a.normals[first as usize].z < 0.0 {
            a.normals[first as usize] *= -1.0;
        }
        let mut open = BinaryHeap::from([Step {
            bend: 0.0,
            from: first,
            to: first,
        }]);
        while let Some(Step { from, to, .. }) = open.pop() {
            if std::mem::replace(&mut done[to as usize], true) {
                continue;
            }
            if a.normals[to as usize].dot(a.normals[from as usize]) < 0.0 {
                a.normals[to as usize] *= -1.0;
            }
            let normal = a.normals[to as usize];
            for next in &both[to as usize] {
                if !done[*next as usize] {
                    let bend = 1.0 - normal.dot(a.normals[*next as usize]).abs();
                    open.push(Step {
                        bend,
                        from: to,
                        to: *next,
                    });
                }
            }
        }
    }
}

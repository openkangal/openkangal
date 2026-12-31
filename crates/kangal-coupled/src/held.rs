// SPDX-License-Identifier: AGPL-3.0-or-later
//! What holds and pushes the bodies, and every movement as a sum of the unknowns
//! that are left.

use crate::error::CoupledError;
use crate::mesh::{Mesh, Side};
use kangal_field::vec3::{cross, dot, norm, sub, V3};

#[derive(Clone, Debug, PartialEq)]
pub enum Hold {
    /// Nothing moves.
    Clamp,
    /// The points stay on the face but slide along it.
    Slide,
    /// Along each direction the way of every point, mm.
    Along(Vec<(V3, f64)>),
}

#[derive(Clone, Debug, PartialEq)]
pub struct Stand {
    pub sides: Vec<Side>,
    pub hold: Hold,
}

/// A load on sides.
#[derive(Clone, Debug, PartialEq)]
pub enum Load {
    /// MPa; positive pushes into the body.
    Pressure(Vec<Side>, f64),
    /// N, all the sides together, even over their area.
    Force(Vec<Side>, V3),
}

/// A value as a sum of unknowns and a fixed part.
#[derive(Clone, Copy, Debug, Default)]
pub(crate) struct Sum {
    pub fixed: f64,
    terms: [(u32, f64); 3],
    count: u8,
}

impl Sum {
    pub fn given(value: f64) -> Sum {
        Sum {
            fixed: value,
            ..Sum::default()
        }
    }

    pub fn of(unknown: usize) -> Sum {
        let mut out = Sum::default();
        out.add(unknown, 1.0);
        out
    }

    fn add(&mut self, unknown: usize, times: f64) {
        self.terms[usize::from(self.count)] = (unknown as u32, times);
        self.count += 1;
    }

    pub fn terms(&self) -> &[(u32, f64)] {
        &self.terms[..usize::from(self.count)]
    }

    pub fn is_fixed(&self) -> bool {
        self.count == 0
    }
}

const X: [V3; 3] = [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]];
/// A direction with less than this left beside others says nothing new.
const NEW: f64 = 1e-6;

/// Directions at one node that stand on each other, with the way along each.
type Ways = Vec<(V3, f64)>;

fn hold(own: &mut Ways, direction: V3, value: f64) {
    let size = norm(direction);
    if !(size > 0.0) {
        return;
    }
    let (mut d, mut v) = (direction.map(|x| x / size), value);
    for (h, w) in own.iter() {
        let off = dot(d, *h);
        d = [0, 1, 2].map(|k| d[k] - off * h[k]);
        v -= off * w;
    }
    let left = norm(d);
    if left > NEW {
        own.push((d.map(|x| x / left), v / left));
    }
}

/// The movements of all nodes, three each, as sums of `count` unknowns.
pub(crate) struct Movements {
    pub of: Vec<Sum>,
    pub count: usize,
    /// Held only so that nothing flies off: nothing may pull there.
    pub loose: Vec<(u32, V3)>,
}

impl Movements {
    /// `floats`: pieces that nothing holds may fly off, as in a swing.
    pub fn new(mesh: &Mesh, stands: &[Stand], floats: bool) -> Result<Movements, CoupledError> {
        let mut held: Vec<Ways> = vec![Vec::new(); mesh.nodes.len()];
        for s in stands {
            for side in &s.sides {
                let normal = mesh.area(side);
                for n in side {
                    let own = &mut held[*n as usize];
                    match &s.hold {
                        Hold::Clamp => X.iter().for_each(|x| hold(own, *x, 0.0)),
                        Hold::Slide => hold(own, normal, 0.0),
                        Hold::Along(ways) => {
                            if ways.iter().any(|(_, v)| !v.is_finite()) {
                                return Err(CoupledError::bad("a given way is not a number"));
                            }
                            ways.iter().for_each(|(d, v)| hold(own, *d, *v));
                        }
                    }
                }
            }
        }
        let loose = match floats {
            true => Vec::new(),
            false => loose(mesh, &mut held),
        };
        let mut out = Movements {
            of: Vec::with_capacity(3 * held.len()),
            count: 0,
            loose,
        };
        for own in &held {
            out.node(own);
        }
        Ok(out)
    }

    fn node(&mut self, held: &Ways) {
        let mut all: Ways = held.clone();
        if held.is_empty() {
            for _ in 0..3 {
                self.of.push(Sum::of(self.count));
                self.count += 1;
            }
            return;
        }
        for x in X {
            hold(&mut all, x, 0.0);
        }
        let mut sums = [Sum::default(); 3];
        for (k, (d, v)) in all.iter().enumerate() {
            for (sum, d) in sums.iter_mut().zip(d) {
                if k < held.len() {
                    sum.fixed += v * d;
                } else if *d != 0.0 {
                    sum.add(self.count, *d);
                }
            }
            if k >= held.len() {
                self.count += 1;
            }
        }
        self.of.extend(sums);
    }
}

/// A direction at a place as what it does to the six motions of a rigid body.
fn row(x: V3, middle: V3, size: f64, d: V3) -> [f64; 6] {
    let turn = cross(sub(x, middle), d);
    [
        d[0],
        d[1],
        d[2],
        turn[0] / size,
        turn[1] / size,
        turn[2] / size,
    ]
}

/// What is left of `row` beside `known`, and how much.
fn beside(row: [f64; 6], known: &[[f64; 6]]) -> ([f64; 6], f64) {
    let mut out = row;
    for _ in 0..2 {
        for k in known {
            let off: f64 = out.iter().zip(k).map(|(a, b)| a * b).sum();
            out.iter_mut().zip(k).for_each(|(a, b)| *a -= off * b);
        }
    }
    let size = out.iter().map(|v| v * v).sum::<f64>().sqrt();
    (out, size)
}

/// Holds each piece where it could still move as a whole, at as few points as it
/// takes; those are returned.
fn loose(mesh: &Mesh, held: &mut [Ways]) -> Vec<(u32, V3)> {
    let (piece, count) = mesh.pieces(|_| true);
    let mut out = Vec::new();
    let size = mesh.size();
    let mut of: Vec<Vec<usize>> = vec![Vec::new(); count];
    for (n, p) in piece.iter().enumerate() {
        // Corners are enough to hold by, but any node may be held.
        if let Some(own) = of.get_mut(*p as usize) {
            own.push(n);
        }
    }
    for nodes in of {
        let sum = nodes.iter().fold([0.0; 3], |s: V3, n| {
            let x = mesh.nodes[*n];
            [s[0] + x[0], s[1] + x[1], s[2] + x[2]]
        });
        let middle = sum.map(|v| v / nodes.len() as f64);
        let mut known: Vec<[f64; 6]> = Vec::new();
        let learn = |known: &mut Vec<[f64; 6]>, x: V3, d: V3| {
            let (left, much) = beside(row(x, middle, size, d), known);
            if much > NEW && known.len() < 6 {
                known.push(left.map(|v| v / much));
            }
        };
        for n in &nodes {
            for (d, _) in &held[*n] {
                learn(&mut known, mesh.nodes[*n], *d);
            }
            if known.len() == 6 {
                break;
            }
        }
        while known.len() < 6 {
            let all = nodes.iter().filter(|n| **n < mesh.corners());
            let each = all.flat_map(|n| X.map(|x| (*n, x)));
            let best = each
                .map(|(n, x)| (beside(row(mesh.nodes[n], middle, size, x), &known).1, n, x))
                .max_by(|a, b| a.0.total_cmp(&b.0));
            let Some((much, n, x)) = best.filter(|b| b.0 > NEW) else {
                break;
            };
            debug_assert!(much > 0.0);
            learn(&mut known, mesh.nodes[n], x);
            hold(&mut held[n], x, 0.0);
            // What stands on the others there is what pulls.
            if let Some((d, _)) = held[n].last() {
                out.push((n as u32, *d));
            }
        }
    }
    out
}

/// The force of `loads` at each node, N, three numbers each.
pub(crate) fn forces(mesh: &Mesh, loads: &[Load]) -> Result<Vec<f64>, CoupledError> {
    let mut out = vec![0.0; 3 * mesh.nodes.len()];
    // An even force per area goes to the middles of the edges alone.
    let mut put = |side: &Side, force: V3| {
        for n in &side[3..] {
            for k in 0..3 {
                out[3 * *n as usize + k] += force[k] / 3.0;
            }
        }
    };
    for l in loads {
        match l {
            Load::Pressure(sides, p) if p.is_finite() => {
                for s in sides {
                    put(s, mesh.area(s).map(|a| -p * a));
                }
            }
            Load::Force(sides, f) if f.iter().all(|f| f.is_finite()) => {
                let whole: f64 = sides.iter().map(|s| norm(mesh.area(s))).sum();
                if !(whole > 0.0) {
                    return Err(CoupledError::bad("a force stands on no face"));
                }
                for s in sides {
                    let part = norm(mesh.area(s)) / whole;
                    put(s, f.map(|f| f * part));
                }
            }
            _ => return Err(CoupledError::bad("a load is not a number")),
        }
    }
    Ok(out)
}

/// Refuses when what only keeps the bodies from flying off is pulled at. `left`:
/// what the bodies miss at each node, N; `applied`: the loads there.
pub(crate) fn check_loose(
    loose: &[(u32, V3)],
    left: &[f64],
    applied: &[f64],
) -> Result<(), CoupledError> {
    /// Of all the loads.
    const PULLED: f64 = 1e-6;
    let whole: f64 = applied.iter().map(|f| f.abs()).sum();
    let pulled = loose.iter().map(|(n, d)| {
        let at = 3 * *n as usize;
        dot([left[at], left[at + 1], left[at + 2]], *d).abs()
    });
    let most = pulled.fold(0.0, kangal_field::larger);
    if whole > 0.0 && !(most <= PULLED * whole) {
        return Err(CoupledError::bad(
            "the loads push a body away that nothing holds: add a restraint",
        ));
    }
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::mesh::block;

    fn mesh() -> Mesh {
        let (nodes, tets) = block([3.0, 2.0, 1.0], [2, 1, 1]);
        Mesh::new(&nodes, &tets, &vec![0; tets.len()]).unwrap()
    }

    #[test]
    fn a_free_body_is_held_six_times() {
        let mesh = mesh();
        let m = Movements::new(&mesh, &[], false).unwrap();
        assert_eq!(m.loose.len(), 6);
        assert_eq!(m.count, 3 * mesh.nodes.len() - 6);
        let free = Movements::new(&mesh, &[], true).unwrap();
        assert_eq!(free.count, 3 * mesh.nodes.len());
    }

    #[test]
    fn a_tilted_direction_leaves_the_two_beside_it() {
        let mut own = Ways::new();
        hold(&mut own, [1.0, 1.0, 0.0], 2.0);
        let mut m = Movements {
            of: Vec::new(),
            count: 0,
            loose: Vec::new(),
        };
        m.node(&own);
        assert_eq!(m.count, 2);
        let along: f64 = (m.of[0].fixed + m.of[1].fixed) / 2f64.sqrt();
        assert!((along - 2.0).abs() < 1e-12);
        for k in 0..2 {
            let part = |s: &Sum| {
                let own = s.terms().iter().filter(|t| t.0 == k);
                own.map(|t| t.1).sum::<f64>()
            };
            assert!((part(&m.of[0]) + part(&m.of[1])).abs() < 1e-12);
        }
    }
}

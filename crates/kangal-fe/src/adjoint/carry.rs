// SPDX-License-Identifier: AGPL-3.0-or-later
//! From all nodes to what the surface says.
//!
//! When the surface moves the mesh goes along. How is free: with an exact
//! solution it would not matter. A smooth way that leaves the elements their
//! shape keeps the error of the mesh out of the numbers: middle nodes stay in
//! the middle, corners follow Laplace's equation, inside in all directions, on
//! the surface along it. Were those of a flat side to stay where they are when
//! the wall of a hole in it moves, one row of elements would take all of the
//! movement, just where the stress is largest. The same read backwards brings
//! the changes of all nodes to the movement square to the surface.

use crate::assembly::poll;
use crate::conditions::vector::{add, cross, dot, scale, sub, V3};
use crate::conditions::{tets, ConditionError};
use crate::FeError;
use kangal_field::{ElementType, Mesh, TET_EDGES, TET_FACES};
use kangal_linsolve::{pcg_until, Coo};

const TOLERANCE: f64 = 1e-8;
const ITERATIONS: usize = 5000;

/// The volume of the tetrahedron and the gradients of its four corners.
fn corner_gradients(x: &[V3; 4]) -> Option<(f64, [V3; 4])> {
    let volume = dot(sub(x[1], x[0]), cross(sub(x[2], x[0]), sub(x[3], x[0]))) / 6.0;
    let mut out = [[0.0; 3]; 4];
    for (own, [a, b, c]) in out.iter_mut().zip(TET_FACES) {
        // The area vector of the face opposite looks away from the corner.
        let area = cross(sub(x[b], x[a]), sub(x[c], x[a]));
        *own = scale(area, -1.0 / (6.0 * volume));
    }
    (volume > 0.0).then_some((volume, out))
}

/// Half of what each middle node says, but for those `on_surface`, to each of
/// its corners.
pub(super) fn middles_to_corners(
    mesh: &Mesh,
    by_place: &mut [V3],
    on_surface: &[bool],
) -> Result<(), ConditionError> {
    let block = tets(mesh)?;
    if block.ty != ElementType::Tet10 {
        return Ok(());
    }
    for e in 0..block.len() {
        let conn = block.element(e);
        for (k, &(a, b)) in TET_EDGES.iter().enumerate() {
            let middle = conn[4 + k] as usize;
            if on_surface[middle] {
                continue;
            }
            // Once each: the others that share the edge find 0.
            let own = std::mem::take(&mut by_place[middle]);
            for end in [a, b] {
                let to = &mut by_place[conn[end] as usize];
                *to = add(*to, scale(own, 0.5));
            }
        }
    }
    Ok(())
}

/// The directions square to `held` ones and to each other: a corner may go
/// along these.
pub fn left_free(held: &[V3]) -> Vec<V3> {
    /// Closer to the others than this (sine) one does not count.
    const APART: f64 = 0.1;
    let mut all: Vec<V3> = Vec::new();
    let mut square = |v: V3, apart: f64| {
        let left = all.iter().fold(v, |v, a| sub(v, scale(*a, dot(v, *a))));
        let size = dot(left, left).sqrt();
        let counts = size > apart && all.len() < 3;
        if counts {
            all.push(scale(left, 1.0 / size));
        }
        counts
    };
    let taken = held.iter().filter(|n| square(**n, APART)).count();
    // Of three axes one is always far enough from two directions.
    for axis in [[1.0, 0.0, 0.0], [0.0, 1.0, 0.0], [0.0, 0.0, 1.0]] {
        square(axis, 0.5);
    }
    all.split_off(taken)
}

/// Laplace's equation for the corners along the directions they may go.
struct Along {
    /// The place of the first direction of each node.
    first: Vec<usize>,
    count: usize,
    matrix: Coo,
    /// Of a pair of nodes whose second one is not free all ways.
    ties: Vec<(usize, usize, f64)>,
}

impl Along {
    fn new(
        mesh: &Mesh,
        free: &[Vec<V3>],
        stopped: &dyn Fn() -> bool,
    ) -> Result<Along, ConditionError> {
        let block = tets(mesh)?;
        let mut first = Vec::with_capacity(free.len());
        let mut count = 0;
        for own in free {
            first.push(count);
            count += own.len();
        }
        let mut matrix = Coo::new(count, count);
        let mut ties: Vec<(usize, usize, f64)> = Vec::new();
        for e in 0..block.len() {
            poll(e, stopped)?;
            let conn = block.element(e);
            let x = [0, 1, 2, 3].map(|a| mesh.nodes[conn[a] as usize]);
            let (volume, g) = corner_gradients(&x).ok_or(FeError::BadElement(e))?;
            for (a, ga) in g.iter().enumerate() {
                for (b, gb) in g.iter().enumerate() {
                    let (row, column) = (conn[a] as usize, conn[b] as usize);
                    let v = volume * dot(*ga, *gb);
                    if free[column].len() < 3 {
                        ties.push((row, column, v));
                    }
                    for (i, one) in free[row].iter().enumerate() {
                        for (k, other) in free[column].iter().enumerate() {
                            let along = dot(*one, *other);
                            if along != 0.0 {
                                matrix.push(first[row] + i, first[column] + k, v * along);
                            }
                        }
                    }
                }
            }
        }
        Ok(Along {
            first,
            count,
            matrix,
            ties,
        })
    }

    /// The movement of each node along its directions for `right`.
    fn solve(
        &self,
        free: &[Vec<V3>],
        right: &[f64],
        stopped: &dyn Fn() -> bool,
    ) -> Result<Vec<V3>, ConditionError> {
        if right.iter().all(|v| *v == 0.0) {
            return Ok(vec![[0.0; 3]; free.len()]);
        }
        let solved = pcg_until(&self.matrix.to_csr(), right, TOLERANCE, ITERATIONS, stopped);
        let solved = solved.map_err(FeError::Solve)?;
        let moved = |(own, first): (&Vec<V3>, &usize)| {
            let own = own.iter().enumerate();
            own.fold([0.0; 3], |sum, (i, way)| {
                add(sum, scale(*way, solved.x[first + i]))
            })
        };
        Ok(free.iter().zip(&self.first).map(moved).collect())
    }

    fn right(&self, free: &[Vec<V3>], of: impl Fn(usize) -> V3) -> Vec<f64> {
        let mut out = vec![0.0; self.count];
        for (n, (own, first)) in free.iter().zip(&self.first).enumerate() {
            for (i, way) in own.iter().enumerate() {
                out[first + i] = dot(*way, of(n));
            }
        }
        out
    }
}

/// Takes the changes `by_place` of the corners out of the directions `free`
/// (by node) and puts what comes of it into the others.
pub(super) fn to_held(
    mesh: &Mesh,
    by_place: &mut [V3],
    free: &[Vec<V3>],
    stopped: &dyn Fn() -> bool,
) -> Result<(), ConditionError> {
    let is_nothing = |(own, change): (&Vec<V3>, &V3)| own.iter().all(|w| dot(*w, *change) == 0.0);
    if free.iter().zip(by_place.iter()).all(is_nothing) {
        return Ok(());
    }
    let along = Along::new(mesh, free, stopped)?;
    let moved = along.solve(free, &along.right(free, |n| by_place[n]), stopped)?;
    for &(row, column, v) in &along.ties {
        by_place[column] = sub(by_place[column], scale(moved[row], v));
    }
    // What is left along the free ones is the rest of the solution.
    for (own, change) in free.iter().zip(by_place) {
        for way in own {
            *change = sub(*change, scale(*way, dot(*change, *way)));
        }
    }
    Ok(())
}

/// The mesh with its corners on the surface moved by `given` (0 for all
/// others) and everything else after them: corners by Laplace's equation along
/// the directions `free` has for them, middle nodes with their two corners.
pub fn moved_mesh(
    mesh: &Mesh,
    given: &[V3],
    free: &[Vec<V3>],
    stopped: &dyn Fn() -> bool,
) -> Result<Mesh, ConditionError> {
    let block = tets(mesh)?;
    let expected = mesh.nodes.len();
    for got in [given.len(), free.len()] {
        if got != expected {
            return Err(ConditionError::WrongLength { expected, got });
        }
    }
    // Middle nodes have no equation of their own.
    let mut is_corner = vec![false; expected];
    for e in 0..block.len() {
        for n in &block.element(e)[..4] {
            is_corner[*n as usize] = true;
        }
    }
    let of_corner = |(own, is): (&Vec<V3>, &bool)| if *is { own.clone() } else { Vec::new() };
    let free: Vec<Vec<V3>> = free.iter().zip(&is_corner).map(of_corner).collect();
    let free = &free[..];
    let along = Along::new(mesh, free, stopped)?;
    // The pull of what is given on the free ones.
    let mut pull = vec![[0.0; 3]; expected];
    for &(row, column, v) in &along.ties {
        pull[row] = sub(pull[row], scale(given[column], v));
    }
    let moved = along.solve(free, &along.right(free, |n| pull[n]), stopped)?;
    let way: Vec<V3> = given.iter().zip(&moved).map(|(a, b)| add(*a, *b)).collect();
    let mut out = mesh.clone();
    let mut seen = vec![false; expected];
    for e in 0..block.len() {
        let conn = block.element(e);
        let mut go = |n: u32, by: V3| {
            let n = n as usize;
            if !std::mem::replace(&mut seen[n], true) {
                out.nodes[n] = add(mesh.nodes[n], by);
            }
        };
        conn[..4].iter().for_each(|n| go(*n, way[*n as usize]));
        if block.ty == ElementType::Tet10 {
            for (k, &(a, b)) in TET_EDGES.iter().enumerate() {
                let ends = [a, b].map(|i| way[conn[i] as usize]);
                go(conn[4 + k], scale(add(ends[0], ends[1]), 0.5));
            }
        }
    }
    Ok(out)
}

/// The smallest volume of an element of `mesh` between its corners, as a part of
/// the one it had in `before`; below 0 one is turned inside out.
pub fn least_volume_kept(mesh: &Mesh, before: &Mesh) -> Result<f64, ConditionError> {
    let block = tets(mesh)?;
    let volume = |of: &Mesh, conn: &[u32]| {
        let x = [0, 1, 2, 3].map(|a| of.nodes[conn[a] as usize]);
        dot(sub(x[1], x[0]), cross(sub(x[2], x[0]), sub(x[3], x[0])))
    };
    let each = (0..block.len()).map(|e| block.element(e));
    Ok(each.fold(1.0, |least: f64, conn| {
        least.min(volume(mesh, conn) / volume(before, conn))
    }))
}

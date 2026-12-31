// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a mechanism needs of a condensed part that bends while it moves: its
//! shapes without what moves it as a whole, sums over its masses, and how it
//! gets stiffer under pull (docs/design/condensed-parts.md, "Bending while it
//! moves").
//!
//! A pull `P` in the part gives the shapes the stiffness `S' Ks(P) S`. In a
//! part that turns pulls come from two sides: from the masses, with the
//! turning speeds by pairs, and from the forces at its places. Both are held
//! here for a size of 1. The forces need not be known: `y' G y / 2`, `G` the
//! stiffness from a force of 1, is how much a place comes nearer along that
//! force when the part bends, so it stands with the way of the place.

use crate::free::Free;
use crate::held::beside;
use crate::part::{dot, mixed, times};
use crate::{swings, CondenseError, Condensed, Full, Part};
use kangal_linsolve::Pencil;

/// The pairs of axes the tables of [`Bending::pulls`] go with.
pub const PAIRS: [[usize; 2]; 6] = [[0, 0], [1, 1], [2, 2], [0, 1], [1, 2], [2, 0]];

/// Shapes and forces of the nodes, three numbers for each.
pub trait Nodes {
    fn places(&self) -> &[[f64; 3]];
    /// The ways of the nodes for the unknowns `q`.
    fn ways(&self, q: &[f64]) -> Vec<f64>;
    /// Forces on the nodes as forces on the unknowns.
    fn gather(&self, forces: &[f64]) -> Vec<f64>;
    /// The masses times `ways`, the same in all directions.
    fn weigh(&self, ways: &[f64]) -> Vec<f64>;
    /// `shapes' Ks shapes`, `Ks` the stiffness of the stress the part has
    /// when its nodes are moved by `rest`.
    fn pulled(&self, rest: &[f64], shapes: &[Vec<f64>]) -> Result<Full, CondenseError>;
}

/// How the part is to bend.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BendRequest {
    /// More shapes than this are refused. None is left out for being quick:
    /// how the part gives way at its places is made of all of them.
    pub most: usize,
    /// Shapes above this circular frequency are slowed down to it, as far out
    /// under a force at rest as before: they would make the steps in time
    /// small and swing where nothing is asked.
    pub quickest: f64,
    /// It gets stiffer by pull.
    pub stiffens: bool,
}

/// How a part bends, about its centre of mass and in the axes it is given in.
#[derive(Clone, Debug, PartialEq)]
pub struct Bending {
    pub mass: f64,
    pub centre: [f64; 3],
    /// About the centre of mass, row by row.
    pub inertia: [[f64; 3]; 3],
    /// The squares of the circular frequencies of the shapes.
    pub squares: Vec<f64>,
    /// So many of the shapes, the last ones, were slowed down.
    pub slowed: usize,
    /// For each shape the sums of `m X_k S_l`, row by row.
    pub first: Vec<[f64; 9]>,
    /// For each pair of shapes, row by row, those of `m S_k S_l`.
    pub second: Vec<[f64; 9]>,
    /// For each of [`PAIRS`] how much stiffer the shapes are for turning
    /// speeds of 1.
    pub pulls: Vec<Full>,
    pub places: Vec<Place>,
    /// The unknowns of each shape; none when it was read from a file.
    pub shapes: Vec<Vec<f64>>,
}

/// A kept place, whose numbers are three ways and three turns.
#[derive(Clone, Debug, PartialEq)]
pub struct Place {
    /// From the centre of mass.
    pub at: [f64; 3],
    pub ways: Vec<[f64; 3]>,
    pub turns: Vec<[f64; 3]>,
    /// The way of the place along each axis is less by `y' G y / 2`; none
    /// when nothing stiffens.
    pub nearer: Vec<Full>,
}

/// The shapes of the part without what moves it as a whole: their squares,
/// their unknowns, and how many were slowed down.
type Shapes = (Vec<f64>, Vec<Vec<f64>>, usize);

fn shapes_of(
    part: &Part,
    free: &Free,
    condensed: &Condensed,
    request: &BendRequest,
) -> Result<Shapes, CondenseError> {
    if !(request.quickest > 0.0 && request.quickest.is_finite()) {
        return Err(CondenseError::BadInput("the highest frequency"));
    }
    let own = beside(part, &free.rigid, condensed.shapes.clone());
    if own.is_empty() {
        return Err(CondenseError::BadInput("a part that keeps no way to bend"));
    }
    if own.len() > request.most {
        return Err(CondenseError::BadInput(
            "a part with so many places and motions as a body that bends",
        ));
    }
    let one = Full::of(own.len(), |i, j| f64::from(u8::from(i == j)));
    let (mut squares, vectors) = swings(&Full::between(&own, &part.stiffness), &one)?;
    let mut shapes = Vec::with_capacity(own.len());
    let mut slowed = 0;
    for (square, v) in squares.iter_mut().zip(&vectors) {
        let mut shape = mixed(&own, v, part.size());
        let by = request.quickest / square.sqrt();
        if by < 1.0 {
            slowed += 1;
            *square *= by * by;
            shape.iter_mut().for_each(|x| *x *= by);
        }
        shapes.push(shape);
    }
    Ok((squares, shapes, slowed))
}

/// The sums of `a_k b_l` over the nodes.
fn products(a: &[f64], b: &[f64]) -> [f64; 9] {
    let mut out = [0.0; 9];
    for (a, b) in a.chunks_exact(3).zip(b.chunks_exact(3)) {
        for (k, o) in out.iter_mut().enumerate() {
            *o += a[k / 3] * b[k % 3];
        }
    }
    out
}

/// `condensed`, made of `part`, as a body that bends. `rigid`: the six
/// motions of the part as a whole over its unknowns; `at`: where each kept
/// place is, whose six numbers follow each other in what the part keeps.
pub fn bending(
    part: &Part,
    nodes: &dyn Nodes,
    condensed: &Condensed,
    (rigid, at): (&[Vec<f64>], &[[f64; 3]]),
    request: &BendRequest,
    (memory, stopped): (usize, &dyn Fn() -> bool),
) -> Result<Bending, CondenseError> {
    if rigid.len() != 6 {
        return Err(CondenseError::BadInput(
            "a part that something holds: it bends only while it is free",
        ));
    }
    if part.kept.nrows != 6 * at.len() {
        return Err(CondenseError::BadInput("the places kept"));
    }
    let free = Free::new(part, rigid, memory, stopped)?;
    let (squares, shapes, slowed) = shapes_of(part, &free, condensed, request)?;

    // The masses about their centre.
    let places = nodes.places();
    let along = |k: usize| -> Vec<f64> {
        let own = (0..3 * places.len()).map(|i| f64::from(u8::from(i % 3 == k)));
        own.collect()
    };
    let x: Vec<f64> = places.iter().flatten().copied().collect();
    let whole = nodes.weigh(&along(0));
    let mass = dot(&along(0), &whole);
    let heavy = nodes.weigh(&x);
    let centre = [0, 1, 2].map(|k| dot(&along(k), &heavy) / mass);
    let from: Vec<f64> = (x.iter().enumerate())
        .map(|(i, x)| x - centre[i % 3])
        .collect();
    let spread = products(&from, &nodes.weigh(&from));
    let sum = spread[0] + spread[4] + spread[8];
    let inertia =
        [0, 1, 2].map(|r| [0, 1, 2].map(|c| f64::from(u8::from(r == c)) * sum - spread[3 * r + c]));
    let ways: Vec<Vec<f64>> = shapes.iter().map(|q| nodes.ways(q)).collect();
    let felt: Vec<Vec<f64>> = ways.iter().map(|w| nodes.weigh(w)).collect();
    let first = felt.iter().map(|p| products(&from, p)).collect();
    let second = ways
        .iter()
        .flat_map(|a| felt.iter().map(|p| products(a, p)));
    let second = second.collect();

    let pull = |forces: Vec<Vec<f64>>| -> Result<Vec<Full>, CondenseError> {
        let still = free.solve_all(&forces).map_err(CondenseError::from)?;
        let each = still.iter().map(|q| nodes.pulled(&nodes.ways(q), &shapes));
        each.collect()
    };
    let mut pulls = Vec::new();
    let mut nearer = vec![Vec::new(); at.len()];
    if request.stiffens {
        // The masses pulled outwards by the turning about the centre.
        let outwards = PAIRS.map(|[i, j]| {
            let mut out = vec![0.0; from.len()];
            for (o, r) in out.chunks_exact_mut(3).zip(from.chunks_exact(3)) {
                if i == j {
                    // w² (1 - e e').
                    (0..3).filter(|k| *k != i).for_each(|k| o[k] = r[k]);
                } else {
                    (o[i], o[j]) = (-r[j], -r[i]);
                }
            }
            nodes.gather(&nodes.weigh(&out))
        });
        pulls = pull(outwards.to_vec())?;
        for (p, own) in nearer.iter_mut().enumerate() {
            *own = pull((0..3).map(|k| part.push(6 * p + k)).collect())?;
        }
    }
    let kept: Vec<Vec<f64>> = shapes.iter().map(|q| times(&part.kept, q)).collect();
    let places = at.iter().zip(nearer).enumerate().map(|(p, (at, nearer))| {
        let three = |first: usize| {
            let of = |k: &Vec<f64>| [0, 1, 2].map(|i| k[6 * p + first + i]);
            kept.iter().map(of).collect()
        };
        Place {
            at: [0, 1, 2].map(|k| at[k] - centre[k]),
            ways: three(0),
            turns: three(3),
            nearer,
        }
    });
    Ok(Bending {
        mass,
        centre,
        inertia,
        squares,
        slowed,
        first,
        second,
        pulls,
        places: places.collect(),
        shapes,
    })
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! A large system as a row of ever smaller ones, all in single precision and
//! made of nothing but products of a matrix and a vector, which is what a
//! card is good at. Made on the processor in double precision.
//!
//! For solids the first step is the one of the processor's method, from the
//! parabolic functions to the linear ones; the steps below it, and all steps
//! of a system of single numbers, join groups of nodes that move as one.
//! Design: `docs/design/card.md`, "Levels".

mod cycle;
mod diagonal;
mod groups;
mod sliced;
mod sparse;

pub use cycle::{smoother, Cycle};
pub use sliced::{Order, Sliced, LANES};

use diagonal::{take_out, turned, Diagonal, Single, Solid};
use groups::{groups, motions_of_groups, Spot};
use kangal_linsolve::place::{Declined, Node, System};
use kangal_linsolve::{BlockCsr, Csr, DenseCholesky, Prolongation, SolveError};
use sparse::{add, Block, Rows, Sparse};

/// Steps of the smoother on the way down, and on the way up.
pub const SMOOTHED: usize = 3;
/// A system of so many unknowns is solved with its full inverse.
const FULL: usize = 1200;
/// The largest full inverse, where groups no longer make it smaller.
const FULL_AT_MOST: usize = 5000;
/// What binds two rows on the first joined level; half of it on each level
/// below.
const BOUND: f64 = 0.04;

/// One level and the way to the next.
#[derive(Debug)]
pub struct Level {
    pub matrix: Sliced,
    /// The inverse of the block on the diagonal of each row, by rows.
    pub inverse: Vec<f32>,
    /// The end of the eigenvalues of the two together.
    pub reach: f32,
    /// To the next level.
    pub down: Sliced,
    /// From it.
    pub up: Sliced,
}

/// The whole row.
#[derive(Debug)]
pub struct Levels {
    pub steps: Vec<Level>,
    /// The inverse of the last matrix, full, by rows.
    pub last: Vec<f32>,
    pub last_size: usize,
    /// Of the finest level.
    order: Order,
    /// Unknowns of a node.
    width: usize,
    /// The matrices are those of the system divided by this.
    unit: f64,
    /// Nodes whose unknowns are not along the axes of the space.
    axes: Vec<(u32, Block<3, 3>)>,
}

impl Levels {
    pub fn of(system: &System, stopped: &dyn Fn() -> bool) -> Result<Levels, Declined> {
        let making = Making {
            steps: Vec::new(),
            stopped,
        };
        match system {
            System::Solid {
                matrix,
                coarse,
                nodes,
            } => making.solid(matrix, coarse, nodes),
            System::Single(matrix) | System::Cells(matrix) => making.single(matrix),
        }
    }

    pub fn unknowns(&self) -> usize {
        self.order.row.len() * self.width
    }

    /// The right side `r` over `size`, in the axes and the order of the
    /// finest level.
    pub fn right(&self, r: &[f64], size: f64) -> Vec<f32> {
        let w = self.width;
        let mut out = vec![0.0; r.len()];
        for (out, &row) in out.chunks_exact_mut(w).zip(&self.order.row) {
            for (out, r) in out.iter_mut().zip(&r[row as usize * w..]) {
                *out = (r / size) as f32;
            }
        }
        for (row, t) in &self.axes {
            let (own, at) = (
                *row as usize * w,
                self.order.place[*row as usize] as usize * w,
            );
            for c in 0..3 {
                let sum: f64 = (0..3).map(|k| t[k][c] * r[own + k]).sum();
                out[at + c] = (sum / size) as f32;
            }
        }
        out
    }

    /// The solution `z` of [`Levels::right`] as that of the system; `false`
    /// when a number of it is none.
    pub fn solution(&self, z: &[f32], size: f64, out: &mut [f64]) -> bool {
        let w = self.width;
        let factor = size / self.unit;
        for (z, &row) in z.chunks_exact(w).zip(&self.order.row) {
            for (z, out) in z.iter().zip(&mut out[row as usize * w..]) {
                *out = f64::from(*z) * factor;
            }
        }
        for (row, t) in &self.axes {
            let own = &mut out[*row as usize * w..][..3];
            let z = [own[0], own[1], own[2]];
            for (own, t) in own.iter_mut().zip(t) {
                *own = t.iter().zip(z).map(|(t, z)| t * z).sum();
            }
        }
        out.iter().all(|v| v.is_finite())
    }

    /// The energy `r z` of [`Levels::right`] as that of the system.
    pub fn energy(&self, rz: f64, size: f64) -> f64 {
        rz * size * size / self.unit
    }

    /// The finest matrix and the inverse of its diagonal with the numbers of
    /// `system`, in the shape and the scale of the old ones; `None` when it is
    /// not a matrix of single numbers of the same size.
    pub fn renewed(&self, system: &System) -> Option<(Sliced, Vec<f32>)> {
        let (System::Single(matrix) | System::Cells(matrix)) = system else {
            return None;
        };
        if self.width != 1 || matrix.nrows != self.order.row.len() || self.steps.is_empty() {
            return None;
        }
        let a = Single {
            matrix,
            unit: self.unit,
        };
        let diagonal = Diagonal::of(&a)?;
        let own = sliced(&a, &self.order);
        Some((own, in_order(&diagonal.inverse, &self.order)))
    }

    /// The most numbers one buffer on a card has to hold. Matrices go there in
    /// pieces, of one slice at least.
    pub fn largest(&self) -> usize {
        let of = |m: &Sliced| {
            let slices = m.start.windows(2).map(|s| s[1] - s[0]);
            (m.high * m.wide * slices.max().unwrap_or(0)).max(m.sums.len())
        };
        let level = |l: &Level| {
            let matrices = [&l.matrix, &l.down, &l.up].map(of);
            matrices.into_iter().fold(l.inverse.len(), usize::max)
        };
        let most = self.steps.iter().map(level).max().unwrap_or(0);
        most.max(self.last.len()).max(self.unknowns())
    }

    /// Bytes of all matrices on a card.
    pub fn bytes(&self) -> usize {
        let of = |l: &Level| l.matrix.bytes() + l.down.bytes() + l.up.bytes() + 4 * l.inverse.len();
        self.steps.iter().map(of).sum::<usize>() + 4 * self.last.len()
    }
}

struct Making<'a> {
    steps: Vec<Level>,
    stopped: &'a dyn Fn() -> bool,
}

/// `a` on differences between neighbours, or for groups, whose numbers are
/// not the same in a shift of everything, as it is.
fn sliced<const N: usize>(a: &impl Rows<N>, order: &Order) -> Sliced {
    let out = Sliced::new(
        [N, N],
        order,
        order,
        |i| a.length(i),
        |i, out| a.row(i).for_each(|(j, b)| out(j, b.as_flattened())),
    );
    if N == 6 {
        return out;
    }
    out.by_differences(order, |i, sum| {
        let mut all = [[0.0; N]; N];
        a.row(i).for_each(|(_, b)| add(&mut all, &b, 1.0));
        sum.copy_from_slice(all.as_flattened());
    })
}

fn sliced_between<const R: usize, const C: usize>(
    p: &Sparse<R, C>,
    rows: &Order,
    columns: &Order,
) -> Sliced {
    Sliced::new(
        [R, C],
        rows,
        columns,
        |i| p.start[i + 1] - p.start[i],
        |i, out| p.entries(i).for_each(|(j, b)| out(j, b.as_flattened())),
    )
}

/// The largest number on a diagonal.
fn largest(diagonal: impl Iterator<Item = f64>) -> Result<f64, Declined> {
    let unit = diagonal.fold(0.0, f64::max);
    (unit > 0.0 && unit.is_finite())
        .then_some(unit)
        .ok_or(Declined::Matrix)
}

/// The last matrix, inverted, and its size.
type Last = (Vec<f32>, usize);

impl Making<'_> {
    fn ask(&self) -> Result<(), Declined> {
        match (self.stopped)() {
            true => Err(Declined::Stopped),
            false => Ok(()),
        }
    }

    fn single(mut self, matrix: &Csr) -> Result<Levels, Declined> {
        let unit = largest(matrix.diagonal().into_iter())?;
        let a = Single { matrix, unit };
        let diagonal = Diagonal::of(&a).ok_or(Declined::Matrix)?;
        let order = Order::by_length(a.rows(), |i| a.length(i));
        let anywhere = Spot {
            place: [0.0; 3],
            turns: false,
        };
        let spots = vec![anywhere; a.rows()];
        let (last, last_size) = self.descend::<1, 1>(&a, &diagonal, spots, &order)?;
        Ok(Levels {
            steps: self.steps,
            last,
            last_size,
            order,
            width: 1,
            unit,
            axes: Vec::new(),
        })
    }

    fn solid(
        mut self,
        matrix: &BlockCsr,
        coarse: &Prolongation,
        nodes: &[Node],
    ) -> Result<Levels, Declined> {
        let rows = matrix.rows();
        if coarse.rows() != rows || nodes.len() != rows {
            return Err(Declined::Matrix);
        }
        let own = |i: usize| matrix.position(i, i).map(|k| &matrix.vals[k]);
        let largest_of = |i| own(i).map_or(0.0, |b| b[0].max(b[4]).max(b[8]));
        let unit = largest((0..rows).map(largest_of))?;
        let a = Solid {
            matrix,
            nodes,
            unit,
        };
        // A node that moves with a coarse one alone is that node.
        let mut of_coarse = vec![None; coarse.coarse()];
        for i in 0..rows {
            let mut row = coarse.row(i);
            if let (Some((c, b)), None) = (row.next(), row.next()) {
                let same = |e: usize| b[e] == 0.0 || (e % 4 == 0 && b[e] == 1.0);
                if (0..9).all(same) {
                    of_coarse[c].get_or_insert(i);
                }
            }
        }
        let node = |c: usize| of_coarse[c].map(|i| &nodes[i]);
        let spots = (0..coarse.coarse()).map(|c| Spot {
            place: node(c).map_or([0.0; 3], |n| n.place),
            turns: node(c).is_some_and(|n| n.turns),
        });
        let mut p = Sparse::<3, 3> {
            columns: coarse.coarse(),
            start: vec![0],
            index: Vec::new(),
            values: Vec::new(),
        };
        for (i, n) in nodes.iter().enumerate() {
            let entry = |(c, b): (usize, &[f64; 9])| {
                let b = std::array::from_fn(|r| std::array::from_fn(|s| b[3 * r + s]));
                let there = node(c).and_then(|n| n.axes);
                (c as u32, turned(&n.axes, &b, &there))
            };
            let mut row: Vec<(u32, Block<3, 3>)> = coarse.row(i).map(entry).collect();
            // The columns of a row rise.
            row.sort_by_key(|e| e.0);
            for (c, b) in row {
                p.index.push(c);
                p.values.push(b);
            }
            p.start.push(p.index.len());
        }
        let diagonal = Diagonal::of(&a).ok_or(Declined::Matrix)?;
        let order = Order::by_length(rows, |i| a.length(i));
        let own = sliced(&a, &order);
        self.ask()?;
        let inverse = in_order(&diagonal.inverse, &order);
        let reach = reach_of(&own, &inverse)?;
        let (last, last_size) =
            self.step::<3, 3, 6>(&a, (own, inverse, reach), p, spots.collect(), &order)?;
        let turned = nodes.iter().enumerate();
        Ok(Levels {
            steps: self.steps,
            last,
            last_size,
            order,
            width: 3,
            unit,
            axes: turned
                .filter_map(|(i, n)| Some((i as u32, n.axes?)))
                .collect(),
        })
    }

    /// From level `a` with the way `p` to the next one, whose rows are at
    /// `spots`, down to the last.
    fn step<const N: usize, const M: usize, const K: usize>(
        &mut self,
        a: &impl Rows<N>,
        (matrix, inverse, reach): (Sliced, Vec<f32>, f32),
        p: Sparse<N, M>,
        spots: Vec<Spot>,
        order: &Order,
    ) -> Result<Last, Declined> {
        self.ask()?;
        let down = p.transpose();
        let mut next = p.around(&down, a);
        with_diagonal(&mut next);
        let diagonal = Diagonal::completed(&mut next).ok_or(Declined::Matrix)?;
        let below = if full(next.rows() * M) {
            Order::as_it_is(next.rows())
        } else {
            Order::by_length(next.rows(), |i| next.length(i))
        };
        self.steps.push(Level {
            matrix,
            inverse,
            reach,
            down: sliced_between(&down, &below, order),
            up: sliced_between(&p, order, &below),
        });
        drop((p, down));
        self.descend::<M, K>(&next, &diagonal, spots, &below)
    }

    /// Joins groups on level `a` and goes on, or ends with the full inverse.
    fn descend<const N: usize, const M: usize>(
        &mut self,
        a: &impl Rows<N>,
        diagonal: &Diagonal<N>,
        spots: Vec<Spot>,
        order: &Order,
    ) -> Result<Last, Declined> {
        self.ask()?;
        let rows = a.rows();
        if full(rows * N) {
            return self.last(a, order);
        }
        let least = BOUND * 0.5f64.powi(self.steps.len() as i32);
        let (group, count) = groups(a, &diagonal.inverse, least);
        // Hardly any fewer: single points that hold together badly.
        if count == 0 || 3 * count * M > 2 * rows * N {
            return match rows * N <= FULL_AT_MOST {
                true => self.last(a, order),
                false => Err(Declined::Matrix),
            };
        }
        let matrix = sliced(a, order);
        let inverse = in_order(&diagonal.inverse, order);
        let reach = reach_of(&matrix, &inverse)?;
        let (mut rough, middles) = motions_of_groups::<N, M>(&group, count, &spots);
        take_out(&mut rough, &diagonal.without);
        // The factor that lowers the energy of the edges of the groups most.
        let p = rough.smoothed(a, &diagonal.inverse, 4.0 / 3.0 / f64::from(reach));
        self.step::<N, M, M>(a, (matrix, inverse, reach), p, middles, order)
    }

    fn last<const N: usize>(&self, a: &impl Rows<N>, order: &Order) -> Result<Last, Declined> {
        let size = a.rows() * N;
        let mut whole = vec![0.0; size * size];
        for i in 0..a.rows() {
            for (j, b) in a.row(i) {
                let (row, column) = (order.place[i] as usize, order.place[j] as usize);
                for (r, b) in b.iter().enumerate() {
                    let from = (row * N + r) * size + column * N;
                    whole[from..from + N].copy_from_slice(b);
                }
            }
        }
        let wrong = |e| match e {
            SolveError::Stopped => Declined::Stopped,
            _ => Declined::Matrix,
        };
        let factor = DenseCholesky::factor(whole, size, self.stopped).map_err(wrong)?;
        let inverse = factor.inverse(self.stopped).map_err(wrong)?;
        Ok((inverse.into_iter().map(|v| v as f32).collect(), size))
    }
}

/// The end of the eigenvalues; none where a step met no positive energy.
fn reach_of(matrix: &Sliced, inverse: &[f32]) -> Result<f32, Declined> {
    let reach = cycle::reach(matrix, inverse);
    (reach > 0.0 && reach.is_finite())
        .then_some(reach)
        .ok_or(Declined::Matrix)
}

/// Blocks in the order of the card, by rows.
fn in_order<const N: usize>(blocks: &[Block<N, N>], order: &Order) -> Vec<f32> {
    (order.row.iter())
        .flat_map(|&r| blocks[r as usize])
        .flatten()
        .map(|v| v as f32)
        .collect()
}

/// Puts the blocks of the diagonal in that a coarse matrix lacks.
fn with_diagonal<const N: usize>(a: &mut Sparse<N, N>) {
    let has = |i: usize| {
        let own = a.start[i]..a.start[i + 1];
        a.index[own].binary_search(&(i as u32)).is_ok()
    };
    if (0..a.rows()).all(has) {
        return;
    }
    let mut out = Sparse {
        columns: a.columns,
        start: vec![0],
        index: Vec::with_capacity(a.index.len()),
        values: Vec::with_capacity(a.values.len()),
    };
    for i in 0..a.rows() {
        let mut row: Vec<(usize, Block<N, N>)> = a.entries(i).map(|(c, b)| (c, *b)).collect();
        if !has(i) {
            let at = row.partition_point(|e| e.0 < i);
            row.insert(at, (i, [[0.0; N]; N]));
        }
        for (c, b) in row {
            out.index.push(c as u32);
            out.values.push(b);
        }
        out.start.push(out.index.len());
    }
    *a = out;
}

fn full(size: usize) -> bool {
    size <= FULL
}

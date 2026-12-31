// SPDX-License-Identifier: AGPL-3.0-or-later
//! The blocks on the diagonal of a level and their inverses, which the
//! smoother uses, and the fine matrices as they are read. A direction nothing
//! resists, such as the turn of a group that is a single node, gets a stiffness
//! of its own, so that every block has an inverse; the way to that level then
//! leaves it out. Design: `docs/design/card.md`, "Levels".

use super::sparse::{add, add_product, product, transposed, Block, Rows, Sparse};
use kangal_linsolve::place::Node;
use kangal_linsolve::{BlockCsr, Csr};

/// Below this part of the stiffest direction there is no stiffness.
const NOTHING: f64 = 1e-9;

/// The inverse of `d`; `None` when it is not clearly positive.
fn inverse<const N: usize>(d: &Block<N, N>) -> Option<Block<N, N>> {
    let mut l = [[0.0; N]; N];
    for i in 0..N {
        for j in 0..=i {
            let known: f64 = (0..j).map(|k| l[i][k] * l[j][k]).sum();
            let left = d[i][j] - known;
            if i == j {
                // Also for what is not a number.
                if !(left > NOTHING * d[i][i] && left.is_finite()) {
                    return None;
                }
                l[i][i] = left.sqrt();
            } else {
                l[i][j] = left / l[j][j];
            }
        }
    }
    // The inverse of the factor by columns, then its product with itself.
    let mut w = [[0.0; N]; N];
    for j in 0..N {
        w[j][j] = 1.0 / l[j][j];
        for i in j + 1..N {
            let known: f64 = (j..i).map(|k| l[i][k] * w[k][j]).sum();
            w[i][j] = -known / l[i][i];
        }
    }
    Some(product(&transposed(&w), &w))
}

/// The eigenvalues of a small symmetric matrix and, in columns, its
/// directions: turns of two axes at a time (Jacobi).
fn directions<const N: usize>(mut a: Block<N, N>) -> ([f64; N], Block<N, N>) {
    let mut v = [[0.0; N]; N];
    (0..N).for_each(|i| v[i][i] = 1.0);
    for _ in 0..30 {
        let beside: f64 = (0..N)
            .flat_map(|i| (0..i).map(move |j| (i, j)))
            .map(|(i, j)| a[i][j].abs())
            .sum();
        if beside < 1e-15 {
            break;
        }
        for p in 0..N {
            for q in p + 1..N {
                if a[p][q] == 0.0 {
                    continue;
                }
                let theta = (a[q][q] - a[p][p]) / (2.0 * a[p][q]);
                let t = theta.signum() / (theta.abs() + (theta * theta + 1.0).sqrt());
                let c = 1.0 / (t * t + 1.0).sqrt();
                let s = t * c;
                for row in a.iter_mut().chain(v.iter_mut()) {
                    (row[p], row[q]) = (c * row[p] - s * row[q], s * row[p] + c * row[q]);
                }
                for k in 0..N {
                    (a[p][k], a[q][k]) = (c * a[p][k] - s * a[q][k], s * a[p][k] + c * a[q][k]);
                }
            }
        }
    }
    (std::array::from_fn(|i| a[i][i]), v)
}

/// The inverses of the diagonal of one level.
pub struct Diagonal<const N: usize> {
    pub inverse: Vec<Block<N, N>>,
    /// Rows with directions nothing resists: what takes them out of a motion.
    pub without: Vec<(u32, Block<N, N>)>,
}

impl<const N: usize> Diagonal<N> {
    /// Of a matrix that resists in every direction.
    pub fn of(a: &impl Rows<N>) -> Option<Diagonal<N>> {
        let own = |i: usize| a.row(i).find(|e| e.0 == i).and_then(|e| inverse(&e.1));
        Some(Diagonal {
            inverse: (0..a.rows()).map(own).collect::<Option<_>>()?,
            without: Vec::new(),
        })
    }

    /// Of a coarse matrix, which gets the stiffness it lacks.
    pub fn completed(a: &mut Sparse<N, N>) -> Option<Diagonal<N>> {
        let mut out = Diagonal {
            inverse: Vec::with_capacity(a.rows()),
            without: Vec::new(),
        };
        for i in 0..a.rows() {
            let own = a.start[i]..a.start[i + 1];
            let at = own.start + a.index[own].binary_search(&(i as u32)).ok()?;
            if let Some(w) = inverse(&a.values[at]) {
                out.inverse.push(w);
                continue;
            }
            let (more, without) = missing(&a.values[at])?;
            add(&mut a.values[at], &more, 1.0);
            out.inverse.push(inverse(&a.values[at])?);
            out.without.push((i as u32, without));
        }
        Some(out)
    }
}

/// The stiffness `d` lacks and what takes its directions out of a motion:
/// `more * without` is zero.
fn missing<const N: usize>(d: &Block<N, N>) -> Option<(Block<N, N>, Block<N, N>)> {
    if d.iter().flatten().any(|v| !v.is_finite()) {
        return None;
    }
    // Shifts and turns have different units.
    let size: [f64; N] = std::array::from_fn(|i| if d[i][i] > 0.0 { d[i][i].sqrt() } else { 1.0 });
    let even: Block<N, N> =
        std::array::from_fn(|i| std::array::from_fn(|j| d[i][j] / size[i] / size[j]));
    let (values, v) = directions(even);
    let most = values.iter().fold(0.0, |m: f64, x| m.max(*x));
    let (mut more, mut without) = ([[0.0; N]; N], [[0.0; N]; N]);
    for i in 0..N {
        without[i][i] = 1.0;
        for j in 0..N {
            // Somewhat above the limit, so that the rest has its inverse.
            let missing = |k: &usize| values[*k] <= 100.0 * NOTHING * most;
            let both: f64 = (0..N).filter(missing).map(|k| v[i][k] * v[j][k]).sum();
            more[i][j] = both * size[i] * size[j];
            without[i][j] -= both / size[i] * size[j];
        }
    }
    Some((more, without))
}

/// The matrix of a solid in the axes of the space, divided by its largest
/// number.
pub struct Solid<'a> {
    pub matrix: &'a BlockCsr,
    pub nodes: &'a [Node],
    pub unit: f64,
}

/// `Tᵀ b S` for a row in the axes `t` and a column in the axes `s`.
pub fn turned(t: &Option<Block<3, 3>>, b: &Block<3, 3>, s: &Option<Block<3, 3>>) -> Block<3, 3> {
    let left = t.as_ref().map_or(*b, |t| product(&transposed(t), b));
    s.as_ref().map_or(left, |s| product(&left, s))
}

impl Rows<3> for Solid<'_> {
    fn rows(&self) -> usize {
        self.matrix.rows()
    }
    fn row(&self, i: usize) -> impl Iterator<Item = (usize, Block<3, 3>)> {
        (self.matrix.indptr[i]..self.matrix.indptr[i + 1]).map(move |k| {
            let (j, b) = (self.matrix.indices[k] as usize, &self.matrix.vals[k]);
            let mut b: Block<3, 3> =
                std::array::from_fn(|r| std::array::from_fn(|c| b[3 * r + c] / self.unit));
            if i == j {
                // Held directions have the equation `x = 0`: as stiff as the
                // others, so that rounding does not carry into them.
                let held = &self.nodes[i].held;
                let others = (0..3).filter(|e| !held[*e]).map(|e| b[e][e]);
                let stiff = others.fold(0.0, f64::max);
                let stiff = if stiff > 0.0 { stiff } else { 1.0 };
                (0..3).filter(|e| held[*e]).for_each(|e| b[e][e] = stiff);
            }
            (j, turned(&self.nodes[i].axes, &b, &self.nodes[j].axes))
        })
    }
    fn length(&self, i: usize) -> usize {
        self.matrix.indptr[i + 1] - self.matrix.indptr[i]
    }
}

/// A matrix of single numbers, divided by its largest one.
pub struct Single<'a> {
    pub matrix: &'a Csr,
    pub unit: f64,
}

impl Rows<1> for Single<'_> {
    fn rows(&self) -> usize {
        self.matrix.nrows
    }
    fn row(&self, i: usize) -> impl Iterator<Item = (usize, Block<1, 1>)> {
        (self.matrix.indptr[i]..self.matrix.indptr[i + 1]).map(move |k| {
            (
                self.matrix.indices[k] as usize,
                [[self.matrix.vals[k] / self.unit]],
            )
        })
    }
    fn length(&self, i: usize) -> usize {
        self.matrix.indptr[i + 1] - self.matrix.indptr[i]
    }
}

/// `p` without the directions that nothing resists on its rows.
pub fn take_out<const N: usize, const M: usize>(
    p: &mut Sparse<N, M>,
    without: &[(u32, Block<N, N>)],
) {
    for (i, w) in without {
        for k in p.start[*i as usize]..p.start[*i as usize + 1] {
            let old = std::mem::replace(&mut p.values[k], [[0.0; M]; N]);
            add_product(&mut p.values[k], w, &old);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A group in a line turns about that line without any resistance.
    #[test]
    fn a_missing_stiffness_is_completed() {
        let axis = [0.6, 0.0, 0.8];
        let mut d = [[0.0; 3]; 3];
        for i in 0..3 {
            for j in 0..3 {
                d[i][j] = 5.0 * (f64::from(u8::from(i == j)) - axis[i] * axis[j]);
            }
        }
        assert!(inverse(&d).is_none());
        let (more, without) = missing(&d).unwrap();
        let none = product(&more, &without);
        assert!(none.iter().flatten().all(|v| v.abs() < 1e-12), "{none:?}");
        let left = product(&without, &axis.map(|a| [a]));
        assert!(left.iter().flatten().all(|v| v.abs() < 1e-12), "{left:?}");
        add(&mut d, &more, 1.0);
        let one = product(&inverse(&d).unwrap(), &d);
        for (i, row) in one.iter().enumerate() {
            for (j, v) in row.iter().enumerate() {
                assert!((v - f64::from(u8::from(i == j))).abs() < 1e-12);
            }
        }
    }
}

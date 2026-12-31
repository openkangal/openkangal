// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stiffness of all cubes together as what it does to displacements.
//! No matrix is kept: every cube has the same stiffness but for a factor.

use super::grid::Lattice;
use super::parity::Parity;
use super::real::Real;
use super::stiffness::Matrix24;
use kangal_voxel::threads;

/// Cubes of one or more materials. The stiffness of cube `e` is
/// `Σ share[m][e] · parity[m]`.
pub(crate) struct Cubes<'a, T> {
    lattice: Lattice,
    parity: Vec<Parity<T>>,
    share: Vec<&'a [f32]>,
}

/// The patterns of one row of cubes, 24 lists.
struct Row<T> {
    n: usize,
    own: Vec<T>,
}

impl<T: Real> Row<T> {
    fn new(n: usize) -> Row<T> {
        Row {
            n,
            own: vec![T::ZERO; 24 * n],
        }
    }

    fn list(&self, p: usize) -> &[T] {
        &self.own[p * self.n..(p + 1) * self.n]
    }

    fn list_mut(&mut self, p: usize) -> &mut [T] {
        &mut self.own[p * self.n..(p + 1) * self.n]
    }
}

impl<'a, T: Real> Cubes<'a, T> {
    pub fn new(lattice: Lattice, stiffness: &[Matrix24], share: &'a [Vec<f32>]) -> Cubes<'a, T> {
        Cubes {
            lattice,
            parity: stiffness.iter().map(Parity::of).collect(),
            share: share.iter().map(Vec::as_slice).collect(),
        }
    }

    /// Cubes of one material, each filled by its share.
    pub fn single(lattice: Lattice, stiffness: &Matrix24, share: &'a [f32]) -> Cubes<'a, T> {
        Cubes {
            lattice,
            parity: vec![Parity::of(stiffness)],
            share: vec![share],
        }
    }

    /// Reads the patterns of the row of cubes `(j, k)`; `u` begins at the
    /// layer of nodes `base`.
    fn gather(&self, u: &[T], base: usize, j: usize, k: usize, row: &mut Row<T>) {
        for c in 0..3 {
            let line = |dj: usize, dk: usize| {
                let from = self.lattice.row(j + dj, k + dk - base, c);
                &u[from..from + row.n + 1]
            };
            let lines = [line(0, 0), line(1, 0), line(0, 1), line(1, 1)];
            // Odd in y: bit 1, odd in z: bit 2 of the pattern.
            for yz in 0..4 {
                let sign = |l: usize| {
                    let minus = (yz & 1 == 1 && l & 1 == 0) != (yz & 2 == 2 && l & 2 == 0);
                    T::of(if minus { -1.0 } else { 1.0 })
                };
                let s = [sign(0), sign(1), sign(2), sign(3)];
                let own = &mut row.own;
                let (even, odd) = (3 * (2 * yz) + c, 3 * (2 * yz + 1) + c);
                let (low, up) = own.split_at_mut(odd * row.n);
                let even = &mut low[even * row.n..][..row.n];
                let odd = &mut up[..row.n];
                let [a, b, d, e] = lines;
                for i in 0..row.n {
                    let at = |i: usize| s[0] * a[i] + s[1] * b[i] + s[2] * d[i] + s[3] * e[i];
                    let (l, r) = (at(i), at(i + 1));
                    even[i] = l + r;
                    odd[i] = r - l;
                }
            }
        }
    }

    /// Adds the forces of the patterns to the nodes.
    fn scatter(&self, y: &mut [T], base: usize, j: usize, k: usize, row: &Row<T>) {
        for c in 0..3 {
            for l in 0..4 {
                let from = self.lattice.row(j + (l & 1), k + (l >> 1) - base, c);
                let line = &mut y[from..from + row.n + 1];
                for yz in 0..4 {
                    let minus = (yz & 1 == 1 && l & 1 == 0) != (yz & 2 == 2 && l & 2 == 0);
                    let s = T::of(if minus { -1.0 } else { 1.0 });
                    let even = row.list(3 * (2 * yz) + c);
                    let odd = row.list(3 * (2 * yz + 1) + c);
                    for (o, (e, d)) in line.iter_mut().zip(even.iter().zip(odd)) {
                        *o += s * (*e - *d);
                    }
                    for (o, (e, d)) in line[1..].iter_mut().zip(even.iter().zip(odd)) {
                        *o += s * (*e + *d);
                    }
                }
            }
        }
    }

    /// `out = Σ share · parity · row` for the cubes from `first` on.
    fn multiply(&self, row: &Row<T>, first: usize, scaled: &mut Vec<T>, out: &mut Row<T>) {
        out.own.fill(T::ZERO);
        for (parity, share) in self.parity.iter().zip(&self.share) {
            let share = &share[first..first + row.n];
            for terms in parity.terms.chunk_by(|a, b| a.0 == b.0) {
                scaled.clear();
                scaled.resize(row.n, T::ZERO);
                for (_, column, v) in terms {
                    for (s, x) in scaled.iter_mut().zip(row.list(*column)) {
                        *s += *v * *x;
                    }
                }
                let to = out.list_mut(terms[0].0);
                for ((o, s), e) in to.iter_mut().zip(scaled.iter()).zip(share) {
                    *o += T::of(f64::from(*e)) * *s;
                }
            }
        }
    }

    /// `y = K u`.
    pub fn apply(&self, u: &[T], y: &mut [T]) {
        let per_layer = 3 * self.lattice.layer();
        threads::light(y, per_layer, |_, layer| layer.fill(T::ZERO));
        let [nx, ny, _] = self.lattice.cubes;
        self.lattice.slabs(y, per_layer, |layers, y| {
            let base = layers.start;
            let mut row = Row::new(nx);
            let mut force = Row::new(nx);
            let mut scaled = Vec::with_capacity(nx);
            for k in layers {
                for j in 0..ny {
                    let first = nx * (j + ny * k);
                    if self.is_empty(first..first + nx) {
                        continue;
                    }
                    self.gather(u, 0, j, k, &mut row);
                    self.multiply(&row, first, &mut scaled, &mut force);
                    self.scatter(y, base, j, k, &force);
                }
            }
        });
    }

    fn is_empty(&self, cubes: std::ops::Range<usize>) -> bool {
        self.share
            .iter()
            .all(|s| s[cubes.clone()].iter().all(|v| *v == 0.0))
    }

    /// `uᵀ K uʹ` of every cube with the whole stiffness of material `m`, not
    /// scaled by its share.
    pub fn energies(&self, u: &[T], other: &[T], m: usize) -> Vec<f32> {
        let [nx, ny, _] = self.lattice.cubes;
        let mut out = vec![0f32; self.lattice.cube_count()];
        threads::pieces(&mut out, nx * ny, |k, layer| {
            let (mut a, mut b) = (Row::<T>::new(nx), Row::<T>::new(nx));
            let mut sum = vec![0f64; nx];
            for (j, out) in layer.chunks_mut(nx).enumerate() {
                self.gather(u, 0, j, k, &mut a);
                self.gather(other, 0, j, k, &mut b);
                sum.fill(0.0);
                for (r, c, v) in &self.parity[m].terms {
                    let v = v.wide();
                    for (s, (a, b)) in sum.iter_mut().zip(a.list(*r).iter().zip(b.list(*c))) {
                        *s += v * a.wide() * b.wide();
                    }
                }
                for (o, s) in out.iter_mut().zip(&sum) {
                    *o = *s as f32;
                }
            }
        });
        out
    }

    /// The main diagonal.
    pub fn diagonal(&self, stiffness: &[Matrix24]) -> Vec<T> {
        let mut out = vec![T::ZERO; self.lattice.size()];
        let per_layer = 3 * self.lattice.layer();
        let [nx, ny, _] = self.lattice.cubes;
        // The same at every corner for each direction, by symmetry.
        let own: Vec<[f64; 3]> = stiffness
            .iter()
            .map(|k| [k[0][0], k[1][1], k[2][2]])
            .collect();
        self.lattice.slabs(&mut out, per_layer, |layers, y| {
            let base = layers.start;
            let mut sums = vec![[0f64; 3]; nx];
            for k in layers {
                for j in 0..ny {
                    let first = nx * (j + ny * k);
                    sums.fill([0.0; 3]);
                    for (own, share) in own.iter().zip(&self.share) {
                        for (s, e) in sums.iter_mut().zip(&share[first..first + nx]) {
                            for c in 0..3 {
                                s[c] += f64::from(*e) * own[c];
                            }
                        }
                    }
                    for c in 0..3 {
                        for l in 0..4 {
                            let from = self.lattice.row(j + (l & 1), k - base + (l >> 1), c);
                            for (i, s) in sums.iter().enumerate() {
                                y[from + i] += T::of(s[c]);
                                y[from + i + 1] += T::of(s[c]);
                            }
                        }
                    }
                }
            }
        });
        out
    }
}

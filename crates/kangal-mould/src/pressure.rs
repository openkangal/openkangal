// SPDX-License-Identifier: AGPL-3.0-or-later
//! The equation of the pressure: what flows into a place flows out of it
//! (docs/design/moulding.md, "The pressure").

use crate::cavity::Cavity;
use crate::MouldError;
use kangal_linsolve::{pcg_with, Csr, Preconditioner};

/// Of the right-hand side.
const TOLERANCE: f64 = 1e-7;
const ROUNDS: usize = 4000;
/// How much more than the walls beside it a place lets through where two
/// bodies touch.
const OPEN: f64 = 30.0;

/// The equations of all nodes for one state of the walls.
pub(crate) struct Equations {
    pub matrix: Csr,
    /// The unknown each node has among those solved for.
    number: Vec<u32>,
    /// The diagonal without the links, where there are some.
    scale: Vec<f64>,
}

const NONE: u32 = u32::MAX;

impl Equations {
    pub fn new(cavity: &Cavity) -> Equations {
        Equations {
            matrix: cavity.pattern.clone(),
            number: vec![NONE; cavity.nodes()],
            scale: Vec::new(),
        }
    }

    /// `lets(e)`: the speed in a piece for a slope of 1, mm²/(MPa·s); `None`:
    /// it takes no part.
    pub fn fill(&mut self, cavity: &Cavity, lets: impl Fn(usize) -> Option<f64>) {
        self.matrix.vals.fill(0.0);
        for (e, p) in cavity.pieces.iter().enumerate() {
            let Some(k) = lets(e) else { continue };
            let k = k * p.volume;
            for r in 0..4 {
                for c in 0..4 {
                    let own = k * p.slopes[r].dot(p.slopes[c]);
                    self.matrix.vals[p.places[r][c] as usize] += own;
                }
            }
        }
        if !cavity.links.is_empty() {
            let own = (0..cavity.nodes()).map(|n| {
                let there = self.matrix.position(n, n);
                there.map_or(0.0, |k| self.matrix.vals[k])
            });
            self.scale = own.collect();
        }
        // Where bodies touch hardly any pressure is lost.
        for (a, b, share) in &cavity.links {
            let (a, b) = (*a as usize, *b as usize);
            let at = |r: usize, c: usize| self.matrix.position(r, c).expect("in the pattern");
            let [aa, ab, ba, bb] = [at(a, a), at(a, b), at(b, a), at(b, b)];
            let vals = &mut self.matrix.vals;
            // Not summed up from link to link: the first pass set the scale.
            let (own_a, own_b) = (self.scale[a], self.scale[b]);
            // Before the melt is there, one of them has none.
            let least = match own_a > 0.0 && own_b > 0.0 {
                true => own_a.min(own_b),
                false => own_a.max(own_b),
            };
            let own = OPEN * share * least;
            vals[aa] += own;
            vals[bb] += own;
            vals[ab] -= own;
            vals[ba] -= own;
        }
    }

    /// Solves for the nodes that `free` names, the others keep what they have
    /// in `pressure`. `more` is added to the diagonal, `given` flows in, mm³/s.
    pub fn solve(
        &mut self,
        free: &[u32],
        pressure: &mut [f64],
        more: Option<&[f64]>,
        given: Option<&[f64]>,
        stopped: &dyn Fn() -> bool,
    ) -> Result<(), MouldError> {
        if free.is_empty() {
            return Ok(());
        }
        self.number.fill(NONE);
        for (i, n) in (0u32..).zip(free) {
            self.number[*n as usize] = i;
        }
        let all = &self.matrix;
        let mut own = Csr {
            nrows: free.len(),
            ncols: free.len(),
            indptr: vec![0],
            indices: Vec::with_capacity(all.nnz()),
            vals: Vec::with_capacity(all.nnz()),
        };
        // What is left over with the pressures there are.
        let mut left = Vec::with_capacity(free.len());
        for n in free {
            let n = *n as usize;
            let mut b = given.map_or(0.0, |g| g[n]);
            for k in all.indptr[n]..all.indptr[n + 1] {
                let c = all.indices[k] as usize;
                let mut v = all.vals[k];
                if c == n {
                    v += more.map_or(0.0, |m| m[n]);
                }
                b -= v * pressure[c];
                if self.number[c] != NONE {
                    own.indices.push(self.number[c]);
                    own.vals.push(v);
                }
            }
            own.indptr.push(own.indices.len());
            left.push(b);
        }
        let size = |v: &[f64]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
        // Against what flows, not against what the last guess left.
        let whole = {
            let flows = |n: &u32| {
                let n = *n as usize;
                let row = all.indptr[n]..all.indptr[n + 1];
                row.map(|k| (all.vals[k] * pressure[all.indices[k] as usize]).abs())
                    .fold(given.map_or(0.0, |g| g[n].abs()), kangal_field::larger)
            };
            size(&free.iter().map(flows).collect::<Vec<_>>())
        };
        let first = size(&left);
        if first <= TOLERANCE * whole {
            return Ok(());
        }
        let tolerance = (TOLERANCE * whole / first).clamp(1e-12, 0.1);
        let rows = Rows::of(&own)?;
        let found = pcg_with(&own, &rows, &left, tolerance, ROUNDS, stopped);
        let step = match found {
            Err(kangal_linsolve::SolveError::NoConvergence(e)) if e < 1e-4 => return Ok(()),
            other => other?,
        };
        for (n, d) in free.iter().zip(&step.x) {
            pressure[*n as usize] += d;
        }
        Ok(())
    }

    /// What flows into node `n` from those beside it, mm³/s.
    pub fn inflow(&self, n: usize, pressure: &[f64]) -> f64 {
        let row = self.matrix.indptr[n]..self.matrix.indptr[n + 1];
        -row.map(|k| self.matrix.vals[k] * pressure[self.matrix.indices[k] as usize])
            .sum::<f64>()
    }
}

/// An incomplete factor with the places of the matrix alone.
struct Rows {
    lower: Csr,
    /// The same by columns, for the way back.
    upper: Csr,
}

impl Rows {
    fn of(a: &Csr) -> Result<Rows, MouldError> {
        // Flat tetrahedra can make a pivot of the short factor negative; a
        // larger diagonal always helps in the end.
        let mut more = 0.0;
        for _ in 0..12 {
            if let Some(lower) = short_factor(a, more) {
                let upper = turned(&lower);
                return Ok(Rows { lower, upper });
            }
            more = if more == 0.0 { 1e-3 } else { 4.0 * more };
        }
        Err(MouldError::Solve(
            kangal_linsolve::SolveError::NotPositiveDefinite,
        ))
    }
}

/// The lower half with the diagonal last in each row.
fn short_factor(a: &Csr, more: f64) -> Option<Csr> {
    let mut l = Csr {
        nrows: a.nrows,
        ncols: a.ncols,
        indptr: vec![0],
        indices: Vec::with_capacity(a.nnz() / 2 + a.nrows),
        vals: Vec::with_capacity(a.nnz() / 2 + a.nrows),
    };
    // Where the entries of the row at hand stand.
    let mut at = vec![usize::MAX; a.nrows];
    for r in 0..a.nrows {
        let first = l.indices.len();
        let mut diagonal = 0.0;
        for k in a.indptr[r]..a.indptr[r + 1] {
            let c = a.indices[k] as usize;
            if c < r {
                at[c] = l.indices.len();
                l.indices.push(c as u32);
                l.vals.push(a.vals[k]);
            } else if c == r {
                diagonal = a.vals[k] * (1.0 + more);
            }
        }
        let last = l.indices.len();
        for k in first..last {
            let c = l.indices[k] as usize;
            let mut v = l.vals[k];
            let end = l.indptr[c + 1] - 1;
            for m in l.indptr[c]..end {
                let there = at[l.indices[m] as usize];
                if there != usize::MAX {
                    v -= l.vals[m] * l.vals[there];
                }
            }
            v /= l.vals[end];
            l.vals[k] = v;
            diagonal -= v * v;
        }
        for k in first..last {
            at[l.indices[k] as usize] = usize::MAX;
        }
        if !(diagonal > 1e-14 * a.vals[a.position(r, r)?].abs()) {
            return None;
        }
        l.indices.push(r as u32);
        l.vals.push(diagonal.sqrt());
        l.indptr.push(l.indices.len());
    }
    Some(l)
}

/// Rows for columns.
fn turned(a: &Csr) -> Csr {
    let mut indptr = vec![0usize; a.ncols + 1];
    for c in &a.indices {
        indptr[*c as usize + 1] += 1;
    }
    for c in 0..a.ncols {
        indptr[c + 1] += indptr[c];
    }
    let mut next = indptr.clone();
    let mut out = Csr {
        nrows: a.ncols,
        ncols: a.nrows,
        indptr,
        indices: vec![0; a.nnz()],
        vals: vec![0.0; a.nnz()],
    };
    for r in 0..a.nrows {
        for k in a.indptr[r]..a.indptr[r + 1] {
            let there = &mut next[a.indices[k] as usize];
            out.indices[*there] = r as u32;
            out.vals[*there] = a.vals[k];
            *there += 1;
        }
    }
    out
}

impl Preconditioner for Rows {
    fn precondition(&self, r: &[f64], z: &mut [f64]) {
        let l = &self.lower;
        for i in 0..l.nrows {
            let end = l.indptr[i + 1] - 1;
            let own = l.indptr[i]..end;
            let sum: f64 = own.map(|k| l.vals[k] * z[l.indices[k] as usize]).sum();
            z[i] = (r[i] - sum) / l.vals[end];
        }
        let u = &self.upper;
        for i in (0..u.nrows).rev() {
            let first = u.indptr[i];
            let own = first + 1..u.indptr[i + 1];
            let sum: f64 = own.map(|k| u.vals[k] * z[u.indices[k] as usize]).sum();
            z[i] = (z[i] - sum) / u.vals[first];
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_field::generate::{box_tet4, linspace};

    /// Between two ends a pressure falls evenly, on flat tetrahedra too, and
    /// what flows in flows out.
    #[test]
    fn the_pressure_falls_evenly_along_a_strip() {
        let mesh = box_tet4(
            &linspace(0.0, 50.0, 25),
            &linspace(0.0, 10.0, 4),
            &[0.0, 0.5],
        );
        let c = Cavity::new(&mesh).unwrap();
        let mut eq = Equations::new(&c);
        eq.fill(&c, |_| Some(3.0));
        let ends = |n: &u32| c.at[*n as usize].x > 0.0 && c.at[*n as usize].x < 50.0;
        let free: Vec<u32> = (0..c.nodes() as u32).filter(ends).collect();
        let mut p: Vec<f64> = c.at.iter().map(|a| f64::from(a.x == 0.0) * 8.0).collect();
        let never = || false;
        eq.solve(&free, &mut p, None, None, &never).unwrap();
        for (a, p) in c.at.iter().zip(&p) {
            assert!((p - 8.0 * (1.0 - a.x / 50.0)).abs() < 1e-5, "{a}: {p}");
        }
        let ends = c.at.iter().enumerate().filter(|a| a.1.x == 50.0);
        let out: f64 = ends.map(|(n, _)| eq.inflow(n, &p)).sum();
        // 3 mm²/(MPa·s) over 5 mm² with 8 MPa in 50 mm.
        assert!((out - 3.0 * 5.0 * 8.0 / 50.0).abs() < 1e-5, "{out}");
    }
}

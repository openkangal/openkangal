// SPDX-License-Identifier: AGPL-3.0-or-later
//! Very many motions of one large held part: it is cut into pieces again and
//! again, each piece keeps its own low motions with its borders held, and the
//! whole is solved in these (W. Gao, X. S. Li, C. Yang, Z. Bai, An
//! Implementation and Evaluation of the AMLS Method for Sparse Eigenvalue
//! Problems, ACM Transactions on Mathematical Software 34, 2008).
//!
//! The Lanczos method of `kangal-linsolve` is quicker for less than many
//! hundreds of motions and stays the judge of this one.

use crate::full::{swings, Full};
use crate::held::beside;
use crate::part::times;
use crate::{CondenseError, Part};
use kangal_linsolve::{Analysis, Csr, DenseCholesky};

/// How the motions are looked for.
#[derive(Clone, Copy)]
pub struct ByParts<'a> {
    /// All motions up to this circular frequency.
    pub highest: f64,
    /// A piece keeps its motions up to so many times the square of it: 10 is
    /// good.
    pub cut: f64,
    /// Pieces are cut until they have no more unknowns than this.
    pub piece: usize,
    pub memory: usize,
    pub stopped: &'a dyn Fn() -> bool,
}

/// A piece, or what parts two pieces: its unknowns, and those of its borders,
/// all of which belong to pieces above it.
struct Node {
    own: Vec<usize>,
    border: Vec<usize>,
    below: Vec<usize>,
}

/// The unknowns that `all` are tied to, one after the other from `start` on:
/// rings of one distance.
fn rings(a: &Csr, start: usize, inside: &[bool], seen: &mut [bool]) -> Vec<Vec<usize>> {
    let mut out = vec![vec![start]];
    seen[start] = true;
    while let Some(last) = out.last() {
        let mut next = Vec::new();
        for &i in last {
            for p in a.indptr[i]..a.indptr[i + 1] {
                let j = a.indices[p] as usize;
                if inside[j] && !seen[j] {
                    seen[j] = true;
                    next.push(j);
                }
            }
        }
        if next.is_empty() {
            break;
        }
        out.push(next);
    }
    out
}

/// Cuts `all` in two and what parts them; `None`: it is best left whole.
fn cut(a: &Csr, all: &[usize], inside: &mut [bool]) -> Option<[Vec<usize>; 3]> {
    let size = a.nrows;
    all.iter().for_each(|i| inside[*i] = true);
    let mut seen = vec![false; size];
    let first = rings(a, all[0], inside, &mut seen);
    let reached: usize = first.iter().map(Vec::len).sum();
    let found = if reached < all.len() {
        // It falls apart by itself.
        let (one, other): (Vec<usize>, Vec<usize>) = all.iter().partition(|i| seen[**i]);
        Some([one, other, Vec::new()])
    } else {
        // From the far end the rings are smallest.
        let start = first.last().and_then(|r| r.first()).copied();
        seen.fill(false);
        let rings = rings(a, start.unwrap_or(all[0]), inside, &mut seen);
        let half = all.len() / 2;
        let mut before = 0;
        let middle = rings.iter().position(|r| {
            before += r.len();
            before > half
        });
        let middle = middle.filter(|m| *m > 0 && *m + 1 < rings.len());
        middle.map(|m| {
            let some = |r: &[Vec<usize>]| -> Vec<usize> { r.iter().flatten().copied().collect() };
            [some(&rings[..m]), some(&rings[m + 1..]), rings[m].clone()]
        })
    };
    all.iter().for_each(|i| inside[*i] = false);
    found.filter(|f| !f[0].is_empty() && !f[1].is_empty())
}

/// The pieces of `all`, those below before those above; the number of the
/// last one.
fn tree(a: &Csr, all: Vec<usize>, piece: usize, inside: &mut [bool], out: &mut Vec<Node>) -> usize {
    let found = if all.len() > piece {
        cut(a, &all, inside)
    } else {
        None
    };
    let (own, below) = match found {
        Some([one, other, between]) => {
            let below = [one, other].map(|half| tree(a, half, piece, inside, out));
            (between, below.to_vec())
        }
        None => (all, Vec::new()),
    };
    out.push(Node {
        own,
        border: Vec::new(),
        below,
    });
    out.len() - 1
}

/// The numbers of `a` between the unknowns `rows` and `columns`.
fn block(a: &Csr, rows: &[usize], columns: &[usize]) -> Vec<f64> {
    let mut out = vec![0.0; rows.len() * columns.len()];
    for (i, r) in rows.iter().enumerate() {
        for (j, c) in columns.iter().enumerate() {
            if let Some(p) = a.position(*r, *c) {
                out[i * columns.len() + j] = a.vals[p];
            }
        }
    }
    out
}

/// The whole matrices of a piece over its own unknowns and its border, with
/// what the pieces below left there.
struct Front {
    /// Own ones first.
    unknowns: Vec<usize>,
    k: Full,
    m: Full,
}

/// A piece that is done.
struct Done {
    /// How its own unknowns follow its border, a column for each of these.
    follows: Vec<Vec<f64>>,
    /// Its own motions.
    motions: Vec<Vec<f64>>,
    /// What it leaves on its border.
    left: [Full; 2],
}

impl Front {
    fn done(
        &self,
        own: usize,
        limit: f64,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Done, CondenseError> {
        let above = self.unknowns.len() - own;
        let (k, m) = (&self.k, &self.m);
        if own == 0 {
            // Pieces that fall apart by themselves have nothing between them.
            return Ok(Done {
                follows: vec![Vec::new(); above],
                motions: Vec::new(),
                left: [k.clone(), m.clone()],
            });
        }
        let corner = |a: &Full| Full::of(own, |i, j| a.at(i, j));
        let (kpp, mpp) = (corner(k), corner(m));
        let factor = DenseCholesky::factor(kpp.values.clone(), own, stopped)?;
        let follow = |j: usize| {
            let mut x: Vec<f64> = (0..own).map(|i| -k.at(i, own + j)).collect();
            factor.solve(&mut x);
            x
        };
        let follows: Vec<Vec<f64>> = (0..above).map(follow).collect();
        // K_aa + K_ap X and M_aa + X' M_pp X + X' M_pa + (X' M_pa)'.
        let mut left = [Full::zero(above), Full::zero(above)];
        let felt: Vec<Vec<f64>> = follows.iter().map(|x| mpp.times(x)).collect();
        for r in 0..above {
            for c in 0..above {
                let product = |x: &[f64], y: &dyn Fn(usize) -> f64| -> f64 {
                    x.iter().enumerate().map(|(i, x)| x * y(i)).sum()
                };
                let stiff = product(&follows[c], &|i| k.at(own + r, i));
                left[0].add(r, c, k.at(own + r, own + c) + stiff);
                let mass = product(&follows[r], &|i| felt[c][i])
                    + product(&follows[r], &|i| m.at(i, own + c))
                    + product(&follows[c], &|i| m.at(i, own + r));
                left[1].add(r, c, m.at(own + r, own + c) + mass);
            }
        }
        let (squares, vectors) = swings(&kpp, &mpp)?;
        let kept = squares.iter().take_while(|w| **w <= limit).count();
        Ok(Done {
            follows,
            motions: vectors.into_iter().take(kept).collect(),
            left,
        })
    }
}

/// The motions of the held `part` up to `how.highest`: squares of the circular
/// frequencies with the vectors. What `part` keeps does not count.
pub fn by_parts(part: &Part, how: &ByParts) -> Result<Vec<(f64, Vec<f64>)>, CondenseError> {
    part.check()?;
    let sound = how.highest > 0.0 && how.highest.is_finite() && how.cut >= 1.0;
    if !sound || how.piece == 0 {
        return Err(CondenseError::BadInput("the highest frequency"));
    }
    let (k, m) = (&part.stiffness, &part.mass);
    let size = part.size();
    let wanted = how.highest * how.highest;
    let mut nodes = Vec::new();
    let mut inside = vec![false; size];
    // What the mass ties but not the stiffness counts too.
    let graph = k.sum(m);
    tree(
        &graph,
        (0..size).collect(),
        how.piece,
        &mut inside,
        &mut nodes,
    );
    borders(&graph, &mut nodes, &mut inside);

    let mut done: Vec<Done> = Vec::with_capacity(nodes.len());
    for node in &nodes {
        if (how.stopped)() {
            return Err(CondenseError::Stopped);
        }
        let front = front(k, m, node, &nodes, &done);
        done.push(front.done(node.own.len(), how.cut * wanted, how.stopped)?);
    }
    // The motions of each piece, with all below that follow.
    let mut columns = Vec::new();
    for (i, d) in done.iter().enumerate() {
        for motion in &d.motions {
            let mut u = vec![0.0; size];
            for (at, v) in nodes[i].own.iter().zip(motion) {
                u[*at] = *v;
            }
            let mut next = nodes[i].below.clone();
            while let Some(b) = next.pop() {
                let by: Vec<f64> = nodes[b].border.iter().map(|a| u[*a]).collect();
                let own = crate::part::mixed(&done[b].follows, &by, nodes[b].own.len());
                for (at, v) in nodes[b].own.iter().zip(own) {
                    u[*at] = v;
                }
                next.extend(&nodes[b].below);
            }
            columns.push(u);
        }
    }
    let first = in_columns(part, &columns)?;
    let near: Vec<Vec<f64>> = first
        .into_iter()
        .take_while(|w| w.0 <= how.cut.min(1.5) * wanted)
        .map(|w| w.1)
        .collect();
    // One step with the whole matrices.
    let analysis = Analysis::of(k)?;
    if analysis.bytes() > how.memory {
        return Err(CondenseError::TooLarge(analysis.bytes()));
    }
    let forces: Vec<Vec<f64>> = near.iter().map(|v| times(m, v)).collect();
    let next = analysis.factor(k, how.stopped)?.solve_all(&forces)?;
    let next = beside(part, &[], next);
    let mut out = in_columns(part, &next)?;
    out.retain(|w| w.0 <= wanted);
    Ok(out)
}

/// The motions of `part` that are sums of `columns`.
fn in_columns(part: &Part, columns: &[Vec<f64>]) -> Result<Vec<(f64, Vec<f64>)>, CondenseError> {
    let k = Full::between(columns, &part.stiffness);
    let m = Full::between(columns, &part.mass);
    let (squares, vectors) = swings(&k, &m)?;
    let whole = |v: Vec<f64>| crate::part::mixed(columns, &v, part.size());
    Ok(squares
        .into_iter()
        .zip(vectors.into_iter().map(whole))
        .collect())
}

/// Finds the border of each piece: what it or a piece below it is tied to,
/// without what they have themselves.
fn borders(graph: &Csr, nodes: &mut [Node], inside: &mut [bool]) {
    for i in 0..nodes.len() {
        let mut all: Vec<usize> = Vec::new();
        for &o in &nodes[i].own {
            let row = &graph.indices[graph.indptr[o]..graph.indptr[o + 1]];
            all.extend(row.iter().map(|j| *j as usize));
        }
        for &b in &nodes[i].below {
            all.extend(&nodes[b].border);
        }
        // What stands in pieces below is done with; `inside` marks it.
        nodes[i].own.iter().for_each(|o| inside[*o] = true);
        all.retain(|j| !inside[*j]);
        all.sort_unstable();
        all.dedup();
        nodes[i].border = all;
    }
    inside.fill(false);
}

fn front(k: &Csr, m: &Csr, node: &Node, nodes: &[Node], done: &[Done]) -> Front {
    let unknowns: Vec<usize> = node.own.iter().chain(&node.border).copied().collect();
    let (n, own) = (unknowns.len(), node.own.len());
    let mut both = [k, m].map(|a| Full {
        size: n,
        values: block(a, &unknowns, &unknowns),
    });
    // What stands between two of the border belongs to the pieces above.
    for a in &mut both {
        for i in own..n {
            a.values[i * n + own..(i + 1) * n].fill(0.0);
        }
    }
    let mut place = std::collections::BTreeMap::new();
    place.extend(unknowns.iter().enumerate().map(|(i, u)| (*u, i)));
    for &b in &node.below {
        let at: Vec<usize> = nodes[b].border.iter().map(|u| place[u]).collect();
        for (a, left) in both.iter_mut().zip(&done[b].left) {
            for (i, r) in at.iter().enumerate() {
                for (j, c) in at.iter().enumerate() {
                    a.add(*r, *c, left.at(i, j));
                }
            }
        }
    }
    let [k, m] = both;
    Front { unknowns, k, m }
}

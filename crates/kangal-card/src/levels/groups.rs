// SPDX-License-Identifier: AGPL-3.0-or-later
//! Joins the rows of a level to groups, each of which moves as a rigid whole
//! on the next one (smoothed aggregation: P. Vaněk, J. Mandel, M. Brezina,
//! Computing 56, 1996). Design: `docs/design/card.md`, "Levels".

use super::sparse::{product, Block, Rows, Sparse};

const NONE: u32 = u32::MAX;

/// The group of each row, `None` for rows bound to nothing, and how many
/// groups there are. `least`: blocks smaller than this part of the diagonal
/// do not bind.
pub fn groups<const N: usize>(
    a: &impl Rows<N>,
    inverse: &[Block<N, N>],
    least: f64,
) -> (Vec<Option<u32>>, usize) {
    let rows = a.rows();
    let least = least * least * N as f64;
    let mut start = vec![0usize];
    let mut bound: Vec<(u32, f64)> = Vec::new();
    for i in 0..rows {
        for (j, b) in a.row(i) {
            // Against the diagonals of both rows: `tr(Di⁻¹ b Dj⁻¹ bᵀ)`.
            let left = product(&inverse[i], &b);
            let right = product(&b, &inverse[j]);
            let size: f64 = (left.iter().flatten().zip(right.iter().flatten()))
                .map(|(l, r)| l * r)
                .sum();
            if j != i && size > least {
                bound.push((j as u32, size));
            }
        }
        start.push(bound.len());
    }
    let near = |i: usize| &bound[start[i]..start[i + 1]];
    let mut group = vec![NONE; rows];
    let mut count = 0;
    // Whole neighbourhoods that are still free.
    for i in 0..rows {
        let free = |j: usize| group[j] == NONE;
        if !near(i).is_empty() && free(i) && near(i).iter().all(|n| free(n.0 as usize)) {
            group[i] = count;
            near(i).iter().for_each(|n| group[n.0 as usize] = count);
            count += 1;
        }
    }
    // The rest goes to the group it is bound to most.
    let first = group.clone();
    for i in 0..rows {
        if group[i] == NONE {
            let taken = near(i).iter().filter(|n| first[n.0 as usize] != NONE);
            if let Some(n) = taken.max_by(|a, b| a.1.total_cmp(&b.1)) {
                group[i] = first[n.0 as usize];
            }
        }
    }
    for i in 0..rows {
        if group[i] == NONE && !near(i).is_empty() {
            group[i] = count;
            for n in near(i) {
                if group[n.0 as usize] == NONE {
                    group[n.0 as usize] = count;
                }
            }
            count += 1;
        }
    }
    let group = group.into_iter().map(|g| (g != NONE).then_some(g));
    (group.collect(), count as usize)
}

/// A row of a level as part of a body: where it is, and whether its unknowns
/// are turns alone.
#[derive(Clone, Copy, Debug)]
pub struct Spot {
    pub place: [f64; 3],
    pub turns: bool,
}

/// How a row moves with its group, whose middle is `away` from it: shifts of
/// the middle and turns about it. A single number is the same everywhere.
fn motion<const N: usize, const M: usize>(spot: &Spot, middle: [f64; 3]) -> Block<N, M> {
    let mut out = [[0.0; M]; N];
    if N == 1 {
        out[0][0] = 1.0;
        return out;
    }
    let first = if spot.turns { 3 } else { 0 };
    (0..N).for_each(|k| out[k][first + k] = 1.0);
    if !spot.turns {
        let [x, y, z]: [f64; 3] = std::array::from_fn(|k| spot.place[k] - middle[k]);
        let shifts = [[0.0, z, -y], [-z, 0.0, x], [y, -x, 0.0]];
        for (out, shifts) in out.iter_mut().zip(shifts) {
            out[3..6].copy_from_slice(&shifts);
        }
    }
    out
}

/// The motions of the groups at each row, and the middles of the groups.
pub fn motions_of_groups<const N: usize, const M: usize>(
    group: &[Option<u32>],
    count: usize,
    spots: &[Spot],
) -> (Sparse<N, M>, Vec<Spot>) {
    let mut middle = vec![[0.0; 3]; count];
    let mut members = vec![0.0; count];
    for (g, spot) in group.iter().zip(spots) {
        if let Some(g) = g {
            members[*g as usize] += 1.0;
            for (m, p) in middle[*g as usize].iter_mut().zip(spot.place) {
                *m += p;
            }
        }
    }
    let middles = middle.iter().zip(&members).map(|(m, n)| Spot {
        place: m.map(|m| m / n),
        turns: false,
    });
    let middles: Vec<Spot> = middles.collect();
    let mut out = Sparse {
        columns: count,
        start: vec![0],
        index: Vec::with_capacity(group.len()),
        values: Vec::with_capacity(group.len()),
    };
    for (g, spot) in group.iter().zip(spots) {
        if let Some(g) = g {
            out.index.push(*g);
            out.values.push(motion(spot, middles[*g as usize].place));
        }
        out.start.push(out.index.len());
    }
    (out, middles)
}

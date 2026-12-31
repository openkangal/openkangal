// SPDX-License-Identifier: AGPL-3.0-or-later
//! The equations of a slice. The motions of flat ends touch every node, so they
//! are not put among the others but solved for afterwards from what the slice
//! answers to each of them. Design: `docs/design/slices.md`.

use super::cell::{Cells, OWN};
use super::check::check;
use super::law::times;
use super::loads::load_vector;
use super::recover::recover;
use super::{At, End, FlatCase, FlatError, FlatSolution, Slice};
use kangal_linsolve::{Analysis, Coo, SolveError};

/// The displacements, reactions and stresses of a slice, by a factorisation.
/// `stopped` is asked often; `true` ends the computation.
pub fn solve(case: &FlatCase, stopped: &dyn Fn() -> bool) -> Result<FlatSolution, FlatError> {
    check(case)?;
    let cells = Cells::new(case);
    let held = held(&cells)?;
    need_holds(case, &held)?;
    let load = load_vector(&cells)?;
    let sums = assemble(&cells, &held, stopped)?;

    // The right side of the free unknowns, and what each motion of the ends
    // adds to it.
    let free: Vec<usize> = (0..held.len()).filter(|i| held[*i].is_none()).collect();
    let ends = match &case.slice {
        Slice::FlatEnds { ends, .. } => ends.all(),
        _ => [End::Held(0.0); 3],
    };
    let open: Vec<usize> = (0..3)
        .filter(|k| matches!(ends[*k], End::Loaded(_)))
        .collect();
    let mut motion = ends.map(|e| match e {
        End::Held(v) => v,
        End::Loaded(_) => 0.0,
    });
    let own = |i: &usize| {
        let by_ends: f64 = (0..3).map(|k| sums.coupling[*i][k] * motion[k]).sum();
        load[*i] + sums.warmth[*i] - by_ends
    };
    let mut right = vec![free.iter().map(own).collect::<Vec<f64>>()];
    for (row, value) in &sums.given {
        right[0][*row] -= value;
    }
    for k in &open {
        right.push(free.iter().map(|i| sums.coupling[*i][*k]).collect());
    }
    let answers = if free.is_empty() {
        right.clone()
    } else {
        let matrix = sums.matrix.to_csr();
        let factor = Analysis::of(&matrix)?.factor(&matrix, stopped)?;
        factor.solve_all(&right)?
    };

    // The force of each open motion has to be the one that was given.
    let given: Vec<f64> = held.iter().map(|h| h.unwrap_or(0.0)).collect();
    let dot = |k: usize, x: &[f64]| -> f64 {
        let own = free.iter().zip(x);
        own.map(|(i, x)| sums.coupling[*i][k] * x).sum()
    };
    let mut small = vec![vec![0.0; open.len()]; open.len()];
    let mut rest = vec![0.0; open.len()];
    for (r, &k) in open.iter().enumerate() {
        let End::Loaded(force) = ends[k] else {
            continue;
        };
        let by_given: f64 = (sums.coupling.iter().zip(&given))
            .map(|(c, u)| c[k] * u)
            .sum();
        let by_held: f64 = (0..3).map(|l| sums.ends[k][l] * motion[l]).sum();
        rest[r] = force * case.slice.long() + sums.end_warmth[k]
            - by_given
            - by_held
            - dot(k, &answers[0]);
        for (c, &l) in open.iter().enumerate() {
            small[r][c] = sums.ends[k][l] - dot(k, &answers[1 + c]);
        }
    }
    let found = few(small, rest).ok_or(SolveError::NotPositiveDefinite)?;
    let mut u = given;
    for (row, i) in free.iter().enumerate() {
        let by_ends = found.iter().zip(&answers[1..]);
        u[*i] = answers[0][row] - by_ends.map(|(e, x)| e * x[row]).sum::<f64>();
    }
    for (k, e) in open.iter().zip(found) {
        motion[*k] = e;
    }
    recover(&cells, &held, &load, u, motion, stopped)
}

/// The given displacement of each unknown.
fn held(cells: &Cells) -> Result<Vec<Option<f64>>, FlatError> {
    let mesh = cells.case.mesh;
    let mut out = vec![None; 2 * mesh.nodes.len()];
    for hold in &cells.case.holds {
        let nodes = match &hold.at {
            At::Line(name) => mesh.line_nodes(name).unwrap_or_default(),
            At::Node(n) => vec![*n],
        };
        for n in nodes {
            for (k, value) in hold.moves.iter().enumerate() {
                if value.is_some() {
                    out[2 * n as usize + k] = *value;
                }
            }
        }
    }
    for n in (0..mesh.nodes.len()).filter(|n| cells.on_axis(*n)) {
        if out[2 * n].is_some_and(|v| v != 0.0) {
            return Err(FlatError::BadValue(
                "what lies on the axis of a round body cannot move away from it".into(),
            ));
        }
        out[2 * n] = Some(0.0);
    }
    Ok(out)
}

/// Refuses pieces that can move without a strain.
fn need_holds(case: &FlatCase, held: &[Option<f64>]) -> Result<(), FlatError> {
    let (piece, count) = case.mesh.pieces();
    let round = case.slice == Slice::Round;
    let size = case.mesh.size();
    // Of each piece a place, and the directions among move, move and turn
    // that its holds stop.
    let mut start = vec![None; count];
    let mut stopped: Vec<Vec<[f64; 3]>> = vec![Vec::new(); count];
    for (n, p) in case.mesh.nodes.iter().enumerate() {
        let own = piece[n] as usize;
        let from: [f64; 2] = *start[own].get_or_insert(*p);
        let arm = [0, 1].map(|k| (p[k] - from[k]) / size);
        let rows = [[1.0, 0.0, -arm[1]], [0.0, 1.0, arm[0]]];
        for (k, mut row) in rows.into_iter().enumerate() {
            if held[2 * n + k].is_none() {
                continue;
            }
            for other in &stopped[own] {
                let part: f64 = (0..3).map(|i| row[i] * other[i]).sum();
                (0..3).for_each(|i| row[i] -= part * other[i]);
            }
            let left = row.iter().map(|v| v * v).sum::<f64>().sqrt();
            if left > 1e-6 {
                stopped[own].push(row.map(|v| v / left));
            }
        }
    }
    let along = |n: usize| held[2 * n + 1].is_some();
    let loose = match round {
        // Only along the axis can a round body move without a strain.
        true => {
            let mut free = vec![true; count];
            (0..piece.len())
                .filter(|n| along(*n))
                .for_each(|n| free[piece[n] as usize] = false);
            free.into_iter().filter(|f| *f).count()
        }
        false => stopped.iter().filter(|s| s.len() < 3).count(),
    };
    match loose {
        0 => Ok(()),
        _ => Err(FlatError::Loose(loose)),
    }
}

/// The sums over the triangles.
struct Sums {
    /// Of the free unknowns.
    matrix: Coo,
    /// What the given displacements push at the free unknowns: row and force.
    given: Vec<(usize, f64)>,
    /// The force at each unknown that the free strain makes.
    warmth: Vec<f64>,
    /// The force at each unknown for a unit of each motion of the ends.
    coupling: Vec<[f64; 3]>,
    /// The force of the ends for a unit of their motions, and of the free
    /// strain.
    ends: [[f64; 3]; 3],
    end_warmth: [f64; 3],
}

fn assemble(
    cells: &Cells,
    held: &[Option<f64>],
    stopped: &dyn Fn() -> bool,
) -> Result<Sums, FlatError> {
    let mut count = 0;
    let row: Vec<Option<usize>> = (held.iter())
        .map(|h| {
            h.is_none().then(|| {
                count += 1;
                count - 1
            })
        })
        .collect();
    let mut out = Sums {
        matrix: Coo::new(count, count),
        given: Vec::new(),
        warmth: vec![0.0; held.len()],
        coupling: vec![[0.0; 3]; held.len()],
        ends: [[0.0; 3]; 3],
        end_warmth: [0.0; 3],
    };
    let case = cells.case;
    let laws: Vec<_> = (case.bodies.iter())
        .map(|b| b.law.matrix(&case.slice))
        .collect();
    for (t, nodes) in case.mesh.triangles.iter().enumerate() {
        if t % 512 == 0 && stopped() {
            return Err(SolveError::Stopped.into());
        }
        let d = &laws[cells.body(t)];
        let own = |i: usize| 2 * nodes[i / 2] as usize + i % 2;
        let mut k = [[0.0; OWN]; OWN];
        for p in cells.points(t)? {
            let free = times(d, p.free);
            for i in 0..OWN {
                let stress = times(d, p.rows[i]).map(|s| s * p.volume);
                for (j, sum) in k[i].iter_mut().enumerate() {
                    *sum += (0..4).map(|c| stress[c] * p.rows[j][c]).sum::<f64>();
                }
                let warm: f64 = (0..4).map(|c| p.rows[i][c] * free[c]).sum();
                out.warmth[own(i)] += p.volume * warm;
                (0..3).for_each(|e| out.coupling[own(i)][e] += stress[2] * p.ends[e]);
            }
            for a in 0..3 {
                out.end_warmth[a] += p.volume * p.ends[a] * free[2];
                for b in 0..3 {
                    out.ends[a][b] += p.volume * d[2][2] * p.ends[a] * p.ends[b];
                }
            }
        }
        for i in 0..OWN {
            let Some(r) = row[own(i)] else { continue };
            for j in 0..OWN {
                match (row[own(j)], held[own(j)]) {
                    (Some(c), _) => out.matrix.push(r, c, k[i][j]),
                    (None, Some(u)) if u != 0.0 => out.given.push((r, k[i][j] * u)),
                    _ => {}
                }
            }
        }
    }
    Ok(out)
}

/// Solves a few symmetric equations; `None` unless they are positive definite.
fn few(mut a: Vec<Vec<f64>>, mut b: Vec<f64>) -> Option<Vec<f64>> {
    let size = b.len();
    let whole: Vec<f64> = (0..size).map(|i| a[i][i]).collect();
    for i in 0..size {
        let own = a[i].clone();
        if !(own[i] > 1e-12 * whole[i] && own[i].is_finite()) {
            return None;
        }
        for r in i + 1..size {
            let part = a[r][i] / own[i];
            (i..size).for_each(|c| a[r][c] -= part * own[c]);
            b[r] -= part * b[i];
        }
    }
    for i in (0..size).rev() {
        let known: f64 = (i + 1..size).map(|c| a[i][c] * b[c]).sum();
        b[i] = (b[i] - known) / a[i][i];
    }
    Some(b)
}

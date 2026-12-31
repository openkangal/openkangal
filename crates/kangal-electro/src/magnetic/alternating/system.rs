// SPDX-License-Identifier: AGPL-3.0-or-later
//! The equations at one frequency and their solution: by a factor while it
//! fits into the memory, else by iterations led by the factor of the edges
//! alone and by the diagonal for the other unknowns, as in the steady field.

use super::drives::{product, Sides, Solid};
use super::faces::Behind;
use super::model::AlternatingModel;
use crate::beyond::Beyond;
use crate::direct::Numbering;
use crate::iterate::cocg_of;
use crate::magnetic::equations::Equations;
use crate::{small, ElectroError, SolveOptions};
use kangal_linsolve::{
    c64, cocg, Analysis, ComplexCsr, ComplexFactor, ComplexPreconditioner, Csr, SolveError,
};

const TOLERANCE: f64 = 1e-8;
const ITERATIONS: usize = 5000;

enum Lead {
    Whole(ComplexFactor),
    Edges(ByEdges),
}

struct ByEdges {
    factor: ComplexFactor,
    numbers: Numbering,
    diagonal: Vec<c64>,
}

impl ComplexPreconditioner for ByEdges {
    fn precondition(&self, r: &[c64], z: &mut [c64]) -> Result<(), SolveError> {
        let solved = self.factor.solve(&self.numbers.free(r))?;
        let rest = self.numbers.place.iter().zip(&self.diagonal);
        for ((z, r), (p, d)) in z.iter_mut().zip(r).zip(rest) {
            *z = match p {
                Some(p) => solved[*p as usize],
                None => *r / *d,
            };
        }
        Ok(())
    }
}

struct ByFactor<'a>(&'a ComplexFactor);

impl ComplexPreconditioner for ByFactor<'_> {
    fn precondition(&self, r: &[c64], z: &mut [c64]) -> Result<(), SolveError> {
        z.copy_from_slice(&self.0.solve(r)?);
        Ok(())
    }
}

/// How the equations are solved again and again while the iron settles.
pub(super) struct Plan {
    whole: Option<Analysis>,
    edges: Option<Analysis>,
}

impl Plan {
    /// `a`: any matrix with their places.
    pub fn of(
        a: &Csr,
        equations: &Equations,
        options: &SolveOptions,
    ) -> Result<Plan, ElectroError> {
        // The numbers of a complex factor take twice the bytes.
        let fits = |own: &Analysis| 2 * own.bytes() <= options.memory;
        let whole = Analysis::of(a)?;
        if fits(&whole) {
            return Ok(Plan {
                whole: Some(whole),
                edges: None,
            });
        }
        let numbers = Numbering::of(equations.are_edges());
        let edges = Analysis::of(&numbers.inner(a))?;
        if numbers.count == a.nrows || !fits(&edges) {
            return Err(ElectroError::TooLarge);
        }
        Ok(Plan {
            whole: None,
            edges: Some(edges),
        })
    }
}

/// What the matrix is made of, each part with the same places.
pub(super) struct Parts<'a> {
    pub curls: &'a Csr,
    pub metal: &'a Csr,
    /// Of the faces of metal that goes by its skin.
    pub skin: Option<&'a Csr>,
}

impl<'a> Parts<'a> {
    fn list(&self, turning: f64) -> Vec<(c64, &'a Csr)> {
        let turn = c64::new(0.0, turning);
        let mut out = vec![(c64::new(1.0, 0.0), self.curls), (turn, self.metal)];
        out.extend(self.skin.map(|s| (turn * Behind::Skin.factor(), s)));
        out
    }
}

/// The equations at one state of the iron.
pub(super) struct System<'a> {
    a: ComplexCsr<'a>,
    /// What is added to the matrix.
    beyond: &'a Beyond,
    lead: Lead,
}

impl<'a> System<'a> {
    pub fn new(
        plan: &Plan,
        parts: &Parts<'a>,
        turning: f64,
        equations: &'a Equations,
        options: &SolveOptions,
    ) -> Result<System<'a>, ElectroError> {
        let parts = parts.list(turning);
        let a = ComplexCsr::sum(&parts)?;
        let lead = match (&plan.whole, &plan.edges) {
            (Some(own), _) => Lead::Whole(own.factor_complex(&a, options.stopped)?),
            (None, Some(own)) => {
                let numbers = Numbering::of(equations.are_edges());
                let inner: Vec<Csr> = parts.iter().map(|(_, m)| numbers.inner(m)).collect();
                let factors = parts.iter().map(|(f, _)| *f);
                let inner: Vec<(c64, &Csr)> = factors.zip(&inner).collect();
                let edges = ComplexCsr::sum(&inner)?;
                let diagonal = diagonal(&a);
                if diagonal.iter().any(|d| d.norm_sqr() == 0.0) {
                    return Err(SolveError::BadDiagonal.into());
                }
                Lead::Edges(ByEdges {
                    factor: own.factor_complex(&edges, options.stopped)?,
                    numbers,
                    diagonal,
                })
            }
            (None, None) => return Err(ElectroError::TooLarge),
        };
        Ok(System {
            a,
            beyond: &equations.beyond_free,
            lead,
        })
    }

    fn solve(&self, b: &[c64], options: &SolveOptions) -> Result<Vec<c64>, ElectroError> {
        if !self.beyond.is_empty() {
            let m: &dyn ComplexPreconditioner = match &self.lead {
                Lead::Whole(factor) => &ByFactor(factor),
                Lead::Edges(edges) => edges,
            };
            let apply = |x: &[c64], y: &mut [c64]| {
                self.a.matvec(x, y);
                self.beyond.add(1.0, x, y);
            };
            return Ok(cocg_of(&apply, m, b, TOLERANCE, options.stopped)?);
        }
        Ok(match &self.lead {
            Lead::Whole(factor) => factor.solve_checked(&self.a, b, TOLERANCE)?,
            Lead::Edges(edges) => cocg(&self.a, edges, b, TOLERANCE, ITERATIONS, options.stopped)?,
        })
    }
}

/// The diagonal of a complex matrix.
fn diagonal(a: &ComplexCsr) -> Vec<c64> {
    let at = |i: usize| a.pattern.position(i, i).map(|k| a.values[k]);
    (0..a.pattern.nrows)
        .map(|i| at(i).unwrap_or_default())
        .collect()
}

/// The answer to 1 A in each drive.
pub(super) struct Answers {
    /// The potential of each drive, at every unknown.
    pub potential: Vec<Vec<c64>>,
    /// By drive, `u` of each solid conductor.
    pub level: Vec<Vec<c64>>,
    /// Ω by rows: the voltage at one drive for 1 A in the other.
    pub impedance: Vec<Vec<c64>>,
}

impl Answers {
    pub fn of(
        model: &AlternatingModel,
        equations: &Equations,
        system: &System,
        sides: &Sides,
        options: &SolveOptions,
    ) -> Result<Answers, ElectroError> {
        let turn = c64::new(0.0, model.turning());
        let numbers = &equations.numbers;
        let nothing = vec![c64::default(); equations.space.size()];
        let answer = |side: &[c64]| -> Result<Vec<c64>, ElectroError> {
            Ok(numbers.all(&system.solve(&numbers.free(side), options)?, &nothing))
        };
        let given: Vec<Vec<c64>> = sides
            .given
            .iter()
            .map(|s| answer(&s.iter().map(|v| c64::new(*v, 0.0)).collect::<Vec<_>>()))
            .collect::<Result<_, _>>()?;
        let solid: Vec<Vec<c64>> = (sides.solid.iter())
            .map(|s| answer(&s.side()))
            .collect::<Result<_, _>>()?;
        // `jω (g - jω c X) u = i + jω c A` for the levels of the conductors.
        let count = solid.len();
        let mut matrix = vec![vec![c64::default(); count]; count];
        for a in 0..count {
            for b in 0..count {
                let own = sides.conductance(model, a, b);
                matrix[a][b] = turn * (own - turn * sides.solid[a].product(&solid[b]));
            }
        }
        let mut out = Answers {
            potential: Vec::new(),
            level: Vec::new(),
            impedance: Vec::new(),
        };
        for (d, mut potential) in given.into_iter().enumerate() {
            let row = |s: &Solid| {
                let own = if s.drive == d { 1.0 } else { 0.0 };
                c64::new(own, 0.0) + turn * s.product(&potential)
            };
            let side: Vec<c64> = sides.solid.iter().map(row).collect();
            let level = small::solve_complex(&matrix, &side).ok_or_else(|| {
                ElectroError::NoWay(
                    "two conductors are one: their currents are not told apart".into(),
                )
            })?;
            for (u, x) in level.iter().zip(&solid) {
                for (a, x) in potential.iter_mut().zip(x) {
                    *a += turn * *u * *x;
                }
            }
            out.potential.push(potential);
            out.level.push(level);
        }
        for (k, side) in sides.given.iter().enumerate() {
            let own = sides.solid.iter().position(|s| s.drive == k);
            let row = (out.potential.iter().zip(&out.level)).map(|(a, u)| {
                let level = own.map_or(c64::default(), |i| u[i]);
                turn * (product(side, a) + level)
            });
            out.impedance.push(row.collect());
        }
        Ok(out)
    }
}

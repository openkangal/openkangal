// SPDX-License-Identifier: AGPL-3.0-or-later
//! A model made ready, and its answer at one frequency: the field for a
//! strength of 1 at each port, and what follows for the ports. Design:
//! `docs/design/waves.md`, "From ports to scattering parameters".

use crate::matrices::System;
use crate::model::{Fill, WallKind, WaveModel, WaveOptions};
use crate::port::{PortMode, PreparedPort, Shape};
use crate::scatter::{Matrix, Scattering};
use crate::surfaces::Surfaces;
use crate::vector::{J, NOTHING, ONE};
use crate::{WaveError, Z0};
use faer::c64;
use kangal_linsolve::{Analysis, ComplexCsr, SolveError};

/// What is left of the equations at most.
const LEFT: f64 = 1e-8;
/// A resonance hit exactly with all ports held is passed by this part.
const BESIDE: f64 = 1e-6;

/// Bodies, walls and ports with their matrices.
pub struct Waves<'a> {
    pub(crate) model: &'a WaveModel<'a>,
    pub(crate) surfaces: Surfaces,
    pub(crate) system: System,
    pub(crate) ports: Vec<PreparedPort>,
    pub(crate) options: WaveOptions<'a>,
    pub(crate) analysis: Option<Analysis>,
}

/// The answer at one wave number.
#[derive(Clone, Debug)]
pub struct Answer {
    pub wave_number: f64,
    /// One for each mode of each port, in the order of the matrices; `None`
    /// where this one does not go through a port with several materials.
    pub modes: Vec<Option<PortMode>>,
    pub scattering: Scattering,
    /// The unknowns for a strength of 1 at each mode, all others at 0.
    pub(crate) fields: Vec<Vec<c64>>,
}

impl<'a> Waves<'a> {
    /// For what goes through ports.
    pub fn new(model: &'a WaveModel<'a>, options: WaveOptions<'a>) -> Result<Self, WaveError> {
        Waves::made(model, options, false)
    }

    /// For [`Waves::resonances`]: a space with walls all around, or mirrors.
    pub fn closed(model: &'a WaveModel<'a>, options: WaveOptions<'a>) -> Result<Self, WaveError> {
        if !model.ports.is_empty() || model.open.is_some() {
            let what = "a space with ports or without end has no resonances of its own; it";
            return Err(WaveError::BadValue(what.into()));
        }
        let moves = |f: &Fill| matches!(f, Fill::Wave(m) if m.spread.is_some());
        if model.fills.iter().any(moves) {
            let what = "a material that follows the frequency in a space whose frequencies are \
                        looked for";
            return Err(WaveError::BadValue(what.into()));
        }
        if (model.walls.iter()).any(|w| matches!(w.kind, WallKind::Sheet(_))) {
            let what = "a thin sheet in a space whose resonances are looked for";
            return Err(WaveError::BadValue(what.into()));
        }
        Waves::made(model, options, true)
    }

    fn made(
        model: &'a WaveModel<'a>,
        options: WaveOptions<'a>,
        closed: bool,
    ) -> Result<Self, WaveError> {
        model.check()?;
        let surfaces = Surfaces::of(model)?;
        let system = System::new(model, &surfaces, &options, closed)?;
        let ports = PreparedPort::all(model, &surfaces, &system, &options)?;
        Ok(Waves {
            model,
            surfaces,
            system,
            ports,
            options,
            analysis: None,
        })
    }

    /// How many unknowns the equations have.
    pub fn unknowns(&self) -> usize {
        self.system.count
    }

    /// How many elements waves are in.
    pub fn elements(&self) -> usize {
        self.surfaces.tets.len()
    }

    /// Of each mode, in the order of the matrices, the port it belongs to.
    pub fn ports_of_modes(&self) -> Vec<usize> {
        let own = self.ports.iter().enumerate();
        own.flat_map(|(i, p)| std::iter::repeat_n(i, p.modes()))
            .collect()
    }

    /// The structure of the factor; made once.
    pub(crate) fn analysed(&mut self) -> Result<(), WaveError> {
        if self.analysis.is_none() {
            let own = Analysis::of(&self.system.inner_pattern)?;
            // Complex numbers take twice the memory.
            if own.bytes().saturating_mul(2) > self.options.memory {
                return Err(WaveError::TooLarge);
            }
            self.analysis = Some(own);
        }
        Ok(())
    }

    /// The shapes of all ports at a wave number.
    pub(crate) fn shapes(&self, k: f64) -> Result<Vec<Option<Shape>>, WaveError> {
        let mut out = Vec::new();
        for p in &self.ports {
            out.extend(p.shapes(k, &self.options)?);
        }
        Ok(out)
    }

    /// The modes of the ports at a wave number, without a solution.
    pub fn modes(&self, k: f64) -> Result<Vec<Option<PortMode>>, WaveError> {
        check_number(k)?;
        let all = self.shapes(k)?;
        Ok(all.into_iter().map(|s| s.map(|s| s.mode)).collect())
    }

    /// The answer at the wave number `k`, 1/mm.
    pub fn at(&mut self, k: f64) -> Result<Answer, WaveError> {
        check_number(k)?;
        if self.ports.is_empty() {
            return Err(WaveError::BadValue("a model without a port".into()));
        }
        self.analysed()?;
        match self.solved(k) {
            Err(WaveError::Solve(_)) => {
                let mut out = self.solved(k * (1.0 + BESIDE))?;
                out.wave_number = k;
                Ok(out)
            }
            other => other,
        }
    }

    fn solved(&self, k: f64) -> Result<Answer, WaveError> {
        let system = &self.system;
        let shapes = self.shapes(k)?;
        let values = system.values(k);
        let mut fields = Vec::with_capacity(shapes.len());
        let mut sides = Vec::new();
        for s in &shapes {
            let own = s.as_ref().map_or(&[][..], |s| &s.field);
            let mut b = system.times_sparse(&values, own);
            b.truncate(system.inner);
            b.iter_mut().for_each(|b| *b = -*b);
            sides.push(b);
        }
        fields.extend(self.solve_sides(&values, &sides)?);
        for (x, s) in fields.iter_mut().zip(&shapes) {
            x.resize(system.count, NOTHING);
            for (i, v) in s.iter().flat_map(|s| &s.field) {
                x[*i as usize] = *v;
            }
        }
        let admittance = self.admittance(k, &values, &shapes, &fields);
        let scattering = scattering(admittance, &shapes)?;
        Ok(Answer {
            wave_number: k,
            modes: shapes.into_iter().map(|s| s.map(|s| s.mode)).collect(),
            scattering,
            fields,
        })
    }

    /// The free unknowns for each of `sides`; `values` are those of the whole
    /// matrix.
    pub(crate) fn solve_sides(
        &self,
        values: &[c64],
        sides: &[Vec<c64>],
    ) -> Result<Vec<Vec<c64>>, WaveError> {
        let system = &self.system;
        let mut fields = Vec::with_capacity(sides.len());
        if system.inner > 0 {
            let a = ComplexCsr {
                pattern: &system.inner_pattern,
                values: system.inside(values),
            };
            let analysis = self.analysis.as_ref().expect("made before");
            let factor = analysis.factor_complex(&a, self.options.stopped)?;
            for b in sides {
                let x = factor.solve_checked(&a, b, LEFT);
                fields.push(x.map_err(|e| match e {
                    SolveError::Stopped => WaveError::Stopped,
                    e => WaveError::from(e),
                })?);
            }
        } else {
            fields.extend_from_slice(sides);
        }
        Ok(fields)
    }

    /// The current into each port for each of `fields`:
    /// `a(E, e) / (j k Z0)`.
    fn admittance(
        &self,
        k: f64,
        values: &[c64],
        shapes: &[Option<Shape>],
        fields: &[Vec<c64>],
    ) -> Matrix {
        let over = ONE / (J * (k * Z0));
        let mut out = Matrix::zero(shapes.len());
        for (i, s) in shapes.iter().enumerate() {
            let Some(s) = s else { continue };
            let row = self.system.times_sparse(values, &s.field);
            for (j, x) in fields.iter().enumerate() {
                let sum: c64 = row.iter().zip(x).map(|(a, x)| *a * *x).sum();
                out.set(i, j, sum * over);
            }
        }
        // What goes from one to the other goes back the same way; the mean
        // takes out what rounding left.
        let n = out.size;
        Matrix::of(n, |i, j| (out.at(i, j) + out.at(j, i)) * 0.5)
    }
}

pub(crate) fn check_number(k: f64) -> Result<(), WaveError> {
    match k > 0.0 && k.is_finite() {
        true => Ok(()),
        false => Err(WaveError::BadValue(
            "a frequency that is not above 0".into(),
        )),
    }
}

/// The scattering parameters of ports with these shapes. One that is not
/// there gets no wave: it stands for itself.
pub(crate) fn scattering(
    mut admittance: Matrix,
    shapes: &[Option<Shape>],
) -> Result<Scattering, WaveError> {
    let mut refer = Vec::with_capacity(shapes.len());
    let mut there = Vec::with_capacity(shapes.len());
    for (i, s) in shapes.iter().enumerate() {
        match s {
            Some(s) => {
                refer.push(s.mode.refer);
                there.push(s.mode.goes_through());
            }
            None => {
                admittance.set(i, i, ONE);
                refer.push(ONE);
                there.push(false);
            }
        }
    }
    Scattering::from_admittance(admittance, refer, there)
}

impl Answer {
    /// The field when `power` W come to mode `i` and nothing to the others,
    /// which take all in: the unknowns for [`Waves::corner_fields`].
    pub fn driven(&self, i: usize, power: f64) -> Vec<c64> {
        self.mixed(&self.scattering.strengths(i, power))
    }

    /// The field for these strengths of the modes.
    pub fn mixed(&self, strengths: &[c64]) -> Vec<c64> {
        let mut out = vec![NOTHING; self.fields.first().map_or(0, Vec::len)];
        for (x, v) in self.fields.iter().zip(strengths) {
            out.iter_mut().zip(x).for_each(|(o, x)| *o += *v * *x);
        }
        out
    }
}

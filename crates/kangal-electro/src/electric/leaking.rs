// SPDX-License-Identifier: AGPL-3.0-or-later
//! Insulators that let a little current through (docs/design/electro.md,
//! "Insulators that leak").
//!
//! * **Settled**: a voltage has stood so long that the currents no longer
//!   change: `div (σ grad φ) = 0`. What does not leak at all follows from the
//!   field at its faces; it gets a small part of the least conductivity, which
//!   changes nothing in what leaks. Bodies that leak but reach no electrode
//!   have come to one voltage, as metal that hangs free.
//! * **Alternating**: `div ((σ + jω ε) grad φ) = 0`, the field so slow that it
//!   drives no currents around (H. A. Haus, J. R. Melcher, Electromagnetic
//!   Fields and Energy, 1989, chapter 7). An insulator that loses
//!   `tan δ` conducts `ω ε tan δ`.

use super::equations::Equations;
use super::fields::{element_fields, field_at};
use super::forces::forces;
use super::model::{Conductor, ConductorOn, Drive, ElectricModel, Permittivity};
use super::result::BodyForce;
use super::solve::{asked, charges_of, solved};
use crate::beyond::Joined;
use crate::iterate::cocg_of;
use crate::{small, ElectroError, Order, RoundEdge, SolveOptions, EPSILON_0, ROUND};
use kangal_field::vec3::{dot, V3};
use kangal_linsolve::{
    c64, Analysis, ComplexCsr, ComplexFactor, ComplexPreconditioner, Csr, SolveError,
};

/// What does not leak conducts this part of what leaks least.
const NOTHING: f64 = 1e-6;
const TOLERANCE: f64 = 1e-10;

/// Bodies whose insulators leak.
#[derive(Clone, Debug)]
pub struct LeakingModel<'a> {
    /// Its conductors have a voltage or no charge; of an alternating one the
    /// drives are not read. No charges sit in the insulators.
    pub field: ElectricModel<'a>,
    /// S/mm of each region; `Same(0.0)`: it does not leak. Of a room that goes on
    /// without end 0.
    pub conductivity: Vec<Permittivity>,
    /// The tangent of the loss angle of each region; of an endless room 0.
    pub loss: Vec<f64>,
    /// `None`: a steady voltage that has settled.
    pub swings: Option<Swings>,
}

#[derive(Clone, Debug)]
pub struct Swings {
    /// Hz.
    pub frequency: f64,
    /// V, effective, of each conductor; `None`: it hangs free.
    pub voltages: Vec<Option<c64>>,
}

/// The field and the currents. Of a voltage that alternates all are effective
/// values in two parts, in step with 0° and a quarter of a turn before it;
/// the second one is 0 for one that has settled.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct LeakingState {
    /// V, at the nodes.
    pub potential: [Vec<f64>; 2],
    /// V/mm, in the middle and at the corners of each element.
    pub field: [Vec<V3>; 2],
    pub corner_field: [Vec<[V3; 4]>; 2],
    /// V, of each conductor of the model.
    pub voltages: Vec<c64>,
    /// A, that go from each into the insulators.
    pub currents: Vec<c64>,
    /// C on each, in the same parts.
    pub charges: Vec<c64>,
    /// S by rows: the current from the first for 1 V at the second.
    pub admittance: Vec<Vec<c64>>,
    /// W/mm³, by element, the mean over time.
    pub heat: Vec<f64>,
    /// J, the mean over time, in the room.
    pub energy: f64,
    /// The mean over time on each region.
    pub forces: Vec<BodyForce>,
    /// How far the heat and what the electrodes put in are apart, as a part.
    pub balance: f64,
    /// The regions that leak and have come to one voltage.
    pub level: Vec<u32>,
}

impl Permittivity {
    pub(super) fn scaled(&self, by: f64) -> Permittivity {
        match self {
            Permittivity::Same(e) => Permittivity::Same(by * e),
            Permittivity::Tensor(m) => Permittivity::Tensor(m.map(|r| r.map(|v| by * v))),
        }
    }

    pub(super) fn plus(&self, other: &Permittivity) -> Permittivity {
        let full = |p: &Permittivity| match *p {
            Permittivity::Same(e) => [[e, 0.0, 0.0], [0.0, e, 0.0], [0.0, 0.0, e]],
            Permittivity::Tensor(m) => m,
        };
        match (self, other) {
            (Permittivity::Same(a), Permittivity::Same(b)) => Permittivity::Same(a + b),
            _ => {
                let [a, b] = [full(self), full(other)];
                Permittivity::Tensor([0, 1, 2].map(|i| [0, 1, 2].map(|j| a[i][j] + b[i][j])))
            }
        }
    }

    /// The largest and the least along an axis.
    fn range(&self) -> [f64; 2] {
        match self {
            Permittivity::Same(e) => [*e; 2],
            Permittivity::Tensor(m) => {
                let own = [m[0][0], m[1][1], m[2][2]];
                [
                    own.into_iter().fold(0.0, kangal_field::larger),
                    own.into_iter().fold(f64::INFINITY, f64::min),
                ]
            }
        }
    }

    fn leaks(&self) -> bool {
        self.range()[0] > 0.0
    }
}

impl LeakingModel<'_> {
    fn check(&self) -> Result<(), ElectroError> {
        self.field.check()?;
        let bad = |what: &str| Err(ElectroError::BadValue(what.into()));
        let regions = self.field.permittivity.len();
        if self.conductivity.len() != regions || self.loss.len() != regions {
            return bad("the number of conductivities");
        }
        let nothing = Permittivity::Same(0.0);
        let round = self.field.mesh.outer.iter().any(|f| f.side == ROUND);
        let open = round && self.field.outside.round == RoundEdge::Open;
        if open && (self.conductivity[0] != nothing || self.loss[0] != 0.0) {
            return bad("an endless room that leaks");
        }
        for k in &self.conductivity {
            if *k != nothing && !k.is_usable() {
                return bad("a conductivity below 0");
            }
        }
        if !self.loss.iter().all(|l| *l >= 0.0 && l.is_finite()) {
            return bad("a loss tangent below 0");
        }
        if !self.field.charges.is_empty() {
            return bad("a charge in an insulator that leaks");
        }
        let Some(swings) = &self.swings else {
            let held = |c: &Conductor| !matches!(c.drive, Drive::Charge(q) if q != 0.0);
            return match self.field.conductors.iter().all(held) {
                true => Ok(()),
                false => bad("a charge on a body that leaks"),
            };
        };
        if !(swings.frequency > 0.0 && swings.frequency.is_finite()) {
            return bad("a frequency that is not above 0");
        }
        let finite = |v: &c64| v.re.is_finite() && v.im.is_finite();
        if swings.voltages.len() != self.field.conductors.len()
            || !swings.voltages.iter().flatten().all(finite)
        {
            return bad("the voltages");
        }
        Ok(())
    }

    /// Groups of regions that leak and touch each other but no electrode.
    fn islands(&self, equations: &Equations) -> Result<Vec<Vec<u32>>, ElectroError> {
        let mesh = self.field.mesh;
        let regions = self.conductivity.len();
        let is_metal = self.field.conducting();
        let leaks = |r: usize| self.conductivity[r].leaks() && !is_metal[r];
        // Of each region the least one it is joined with.
        let mut group: Vec<usize> = (0..regions).collect();
        fn root(group: &[usize], mut r: usize) -> usize {
            while group[r] != r {
                r = group[r];
            }
            r
        }
        let mut at: Vec<Option<usize>> = vec![None; mesh.nodes.len()];
        for (tet, r) in mesh.tets.iter().zip(&mesh.region) {
            let r = *r as usize;
            if !leaks(r) {
                continue;
            }
            for v in tet {
                match at[*v as usize] {
                    None => at[*v as usize] = Some(r),
                    Some(other) => {
                        let (a, b) = (root(&group, r), root(&group, other));
                        group[a.max(b)] = a.min(b);
                    }
                }
            }
        }
        let (held, grounded) = (equations.conductors()?, equations.grounded()?);
        let mut reached = vec![false; regions];
        for (v, r) in at.iter().enumerate() {
            if let Some(r) = r {
                reached[root(&group, *r)] |= held[v].is_some() || grounded[v];
            }
        }
        let mut out: Vec<Vec<u32>> = vec![Vec::new(); regions];
        for r in (0..regions).filter(|r| leaks(*r)) {
            let own = root(&group, r);
            if !reached[own] {
                out[own].push(r as u32);
            }
        }
        out.retain(|g| !g.is_empty());
        Ok(out)
    }
}

/// The field and the currents of `model`.
pub fn solve_leaking(
    model: &LeakingModel,
    options: &SolveOptions,
) -> Result<LeakingState, ElectroError> {
    model.check()?;
    match &model.swings {
        None => settled(model, options),
        Some(swings) => alternating(model, swings, options),
    }
}

fn settled(model: &LeakingModel, options: &SolveOptions) -> Result<LeakingState, ElectroError> {
    let second = options.order == Order::Second;
    let mut field = model.field.clone();
    let islands = model.islands(&Equations::new(&model.field, second))?;
    let given = field.conductors.len();
    for regions in &islands {
        field.conductors.push(Conductor {
            name: "a body that leaks".into(),
            on: ConductorOn {
                regions: regions.clone(),
                faces: Vec::new(),
            },
            drive: Drive::Charge(0.0),
        });
    }
    let is_metal = field.conducting();
    let leaking = || {
        let own = model.conductivity.iter().zip(&is_metal);
        own.filter(|(k, metal)| k.leaks() && !**metal)
            .map(|(k, _)| k.range())
    };
    let most = leaking().map(|r| r[0]).fold(0.0, kangal_field::larger);
    if most == 0.0 {
        return Err(ElectroError::BadValue(
            "a settled voltage across insulators of which none leaks".into(),
        ));
    }
    let least = leaking().map(|r| r[1]).fold(f64::INFINITY, f64::min);
    let best = model.field.permittivity.iter().map(|e| e.range()[0]);
    let nothing = NOTHING * least / best.fold(1.0, f64::max);
    let weight = |(k, e): (&Permittivity, &Permittivity)| match k.leaks() {
        true => k.scaled(1.0 / most),
        false => e.scaled(nothing / most),
    };
    let flowing = ElectricModel {
        permittivity: (model.conductivity.iter().zip(&field.permittivity))
            .map(weight)
            .collect(),
        ..field.clone()
    };
    let s = solved(&Equations::new(&flowing, second), options)?;
    // A in the C of the equations.
    let ampere = most / EPSILON_0;
    let equations = Equations::new(&field, second);
    let (matrix, beyond) = (equations.matrix()?, equations.beyond()?);
    let a = Joined {
        matrix: &matrix,
        beyond: &beyond,
    };
    let of = equations.conductors()?;
    let none = vec![0.0; equations.size];
    let charges = charges_of(&a, &s.potential, &none, &of, field.conductors.len());
    let real = |v: f64| c64::new(v, 0.0);
    let taken = model.conductivity.clone();
    let mut out = LeakingState {
        voltages: s.voltages[..given].iter().map(|v| real(*v)).collect(),
        currents: s.charges[..given]
            .iter()
            .map(|q| real(ampere * q))
            .collect(),
        charges: charges[..given].iter().map(|q| real(*q)).collect(),
        admittance: (s.capacitance[..given].iter())
            .map(|row| row[..given].iter().map(|c| real(ampere * c)).collect())
            .collect(),
        level: islands.concat(),
        ..LeakingState::default()
    };
    out.add_field(&equations, [&s.potential, &none], &taken);
    Ok(out)
}

struct ByFactor<'a>(&'a ComplexFactor);

impl ComplexPreconditioner for ByFactor<'_> {
    fn precondition(&self, r: &[c64], z: &mut [c64]) -> Result<(), SolveError> {
        z.copy_from_slice(&self.0.solve(r)?);
        Ok(())
    }
}

struct ByDiagonal(Vec<c64>);

impl ComplexPreconditioner for ByDiagonal {
    fn precondition(&self, r: &[c64], z: &mut [c64]) -> Result<(), SolveError> {
        for ((z, r), d) in z.iter_mut().zip(r).zip(&self.0) {
            *z = *r / *d;
        }
        Ok(())
    }
}

/// The diagonal; `None` when an equation has none.
fn diagonal(a: &ComplexCsr) -> Option<ByDiagonal> {
    let at = |i: usize| a.pattern.position(i, i).map(|k| a.values[k]);
    let all: Option<Vec<c64>> = (0..a.pattern.nrows).map(at).collect();
    all.filter(|d| d.iter().all(|d| d.norm_sqr() > 0.0))
        .map(ByDiagonal)
}

fn alternating(
    model: &LeakingModel,
    swings: &Swings,
    options: &SolveOptions,
) -> Result<LeakingState, ElectroError> {
    let second = options.order == Order::Second;
    let field = &model.field;
    let turning = std::f64::consts::TAU * swings.frequency;
    let equations = Equations::new(field, second);
    // Over ω and ε0, so that both parts are in C/V.
    let lost: Vec<Permittivity> = (0..field.permittivity.len())
        .map(|r| {
            let leak = model.conductivity[r].scaled(1.0 / (turning * EPSILON_0));
            leak.plus(&field.permittivity[r].scaled(model.loss[r]))
        })
        .collect();
    let losing = ElectricModel {
        permittivity: lost.clone(),
        ..field.clone()
    };
    let (kept, lost_in) = (
        equations.matrix()?,
        Equations::new(&losing, second).matrix()?,
    );
    let beyond = equations.beyond()?;
    let (of, numbers) = asked(&equations, &kept)?;
    let factors = [c64::new(1.0, 0.0), c64::new(0.0, -1.0)];
    let whole = ComplexCsr::sum(&[(factors[0], &kept), (factors[1], &lost_in)])?;
    let inner: [Csr; 2] = [numbers.inner(&kept), numbers.inner(&lost_in)];
    let a = ComplexCsr::sum(&[(factors[0], &inner[0]), (factors[1], &inner[1])])?;
    let beyond_free = beyond.inner(&numbers);
    let mut factor = None;
    if a.pattern.nrows > 0 {
        let analysis = Analysis::of(a.pattern)?;
        if 2 * analysis.bytes() <= options.memory {
            factor = Some(analysis.factor_complex(&a, options.stopped)?);
        }
    }
    let by_diagonal = match factor {
        None => Some(diagonal(&a).ok_or(SolveError::BadDiagonal)?),
        Some(_) => None,
    };
    let times = |x: &[c64]| -> Vec<c64> {
        let mut y = vec![c64::default(); x.len()];
        whole.matvec(x, &mut y);
        beyond.add(1.0, x, &mut y);
        y
    };
    let solve = |b: &[c64]| -> Result<Vec<c64>, ElectroError> {
        if b.is_empty() {
            return Ok(Vec::new());
        }
        let apply = |x: &[c64], y: &mut [c64]| {
            a.matvec(x, y);
            beyond_free.add(1.0, x, y);
        };
        let by_factor = factor.as_ref().map(ByFactor);
        let lead: &dyn ComplexPreconditioner = match (&by_factor, &by_diagonal) {
            (Some(f), _) => f,
            (None, Some(d)) => d,
            (None, None) => return Err(ElectroError::TooLarge),
        };
        Ok(cocg_of(&apply, lead, b, TOLERANCE, options.stopped)?)
    };
    // Each conductor alone at 1 V.
    let count = field.conductors.len();
    let mut alone = Vec::with_capacity(count);
    let mut admittance = vec![vec![c64::default(); count]; count];
    for c in 0..count {
        let base: Vec<c64> = of
            .iter()
            .map(|o| c64::new(f64::from(u8::from(*o == Some(c as u32))), 0.0))
            .collect();
        let side: Vec<c64> = times(&base).into_iter().map(|v| -v).collect();
        let x = numbers.all(&solve(&numbers.free(&side))?, &base);
        for (flow, o) in times(&x).into_iter().zip(&of) {
            if let Some(o) = o {
                admittance[*o as usize][c] += flow;
            }
        }
        alone.push(x);
    }
    for i in 0..count {
        for j in 0..i {
            let both = (admittance[i][j] + admittance[j][i]) * 0.5;
            (admittance[i][j], admittance[j][i]) = (both, both);
        }
    }
    let voltages = levels(&admittance, &swings.voltages)?;
    let mut potential = vec![c64::default(); equations.size];
    for (x, v) in alone.iter().zip(&voltages) {
        for (p, x) in potential.iter_mut().zip(x) {
            *p += *v * *x;
        }
    }
    let parts = [
        potential.iter().map(|p| p.re).collect::<Vec<f64>>(),
        potential.iter().map(|p| p.im).collect(),
    ];
    let turn = c64::new(0.0, turning);
    let charges: Vec<c64> = (admittance.iter())
        .map(|row| {
            let all = row.iter().zip(&voltages);
            all.fold(c64::default(), |sum, (y, v)| sum + *y * *v)
        })
        .collect();
    let mut out = LeakingState {
        currents: charges.iter().map(|q| turn * *q).collect(),
        charges,
        admittance: (admittance.iter())
            .map(|row| row.iter().map(|c| turn * *c).collect())
            .collect(),
        voltages,
        ..LeakingState::default()
    };
    let conducts: Vec<Permittivity> = lost.iter().map(|e| e.scaled(turning * EPSILON_0)).collect();
    out.add_field(&equations, [&parts[0], &parts[1]], &conducts);
    Ok(out)
}

/// The voltage of every conductor: the given ones, and those with which the
/// others have no charge.
fn levels(c: &[Vec<c64>], given: &[Option<c64>]) -> Result<Vec<c64>, ElectroError> {
    let mut out: Vec<c64> = given.iter().map(|v| v.unwrap_or_default()).collect();
    let free: Vec<usize> = (0..given.len()).filter(|i| given[*i].is_none()).collect();
    if free.is_empty() {
        return Ok(out);
    }
    let rows: Vec<Vec<c64>> = (free.iter())
        .map(|i| free.iter().map(|j| c[*i][*j]).collect())
        .collect();
    let sides: Vec<c64> = (free.iter())
        .map(|i| {
            let all = c[*i].iter().zip(&out);
            -all.fold(c64::default(), |sum, (c, v)| sum + *c * *v)
        })
        .collect();
    let found = small::solve_complex(&rows, &sides).ok_or(ElectroError::NoVoltage)?;
    for (i, v) in free.into_iter().zip(found) {
        out[i] = v;
    }
    Ok(out)
}

impl LeakingState {
    /// The field of the `potential` in its two parts, and what follows from
    /// it; `conducts`: S/mm of each region, with what its loss makes of it.
    fn add_field(
        &mut self,
        equations: &Equations,
        potential: [&Vec<f64>; 2],
        conducts: &[Permittivity],
    ) {
        let model = equations.model;
        let mesh = model.mesh;
        let count = mesh.nodes.len();
        self.potential = potential.map(|p| p[..count].to_vec());
        let [re, im] = potential.map(|p| element_fields(equations, p));
        (self.field, self.corner_field) = ([re.0, im.0], [re.1, im.1]);
        self.heat = vec![0.0; mesh.tets.len()];
        let mut whole = 0.0;
        for t in (0..mesh.tets.len()).filter(|t| equations.is_filled(*t)) {
            let region = mesh.region[t] as usize;
            let volume = mesh.volume(t);
            for (l, w) in equations.element(t).conduction_rule() {
                for p in potential {
                    let e = field_at(equations, t, p, l);
                    self.heat[t] += w * dot(e, conducts[region].times(e));
                    let d = model.permittivity[region].times(e);
                    self.energy += 0.5 * EPSILON_0 * w * volume * dot(e, d);
                }
            }
            whole += volume * self.heat[t];
        }
        for p in potential {
            let own = forces(equations, p);
            if self.forces.is_empty() {
                self.forces = own;
                continue;
            }
            for (sum, f) in self.forces.iter_mut().zip(own) {
                for k in 0..3 {
                    sum.force[k] += f.force[k];
                    sum.torque[k] += f.torque[k];
                }
            }
        }
        let put_in = self.voltages.iter().zip(&self.currents);
        let put_in: f64 = put_in.map(|(v, i)| v.re * i.re + v.im * i.im).sum();
        let size = whole.abs().max(put_in.abs());
        self.balance = match size > 0.0 {
            true => (whole - put_in).abs() / size,
            false => 0.0,
        };
    }
}

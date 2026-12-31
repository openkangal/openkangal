// SPDX-License-Identifier: AGPL-3.0-or-later
//! A model at rest under loads.

use crate::beam::BeamForces;
use crate::matrices;
use crate::model::{Load, Model, Place, Shell, ShellError, Solid};
use crate::parts::Parts;
use crate::result::ShellState;
use crate::straight::RATE;
use crate::system::{Assembly, Unknowns};
use glam::DVec3;
use kangal_fe::conditions::{thermal_load, PerElement, Temperatures, ThermalMaterial};
use kangal_linsolve::{Analysis, Cholesky, Csr};

/// The equations of a model, factorised.
pub(crate) struct Held {
    pub unknowns: Unknowns,
    pub layers: Parts,
    pub matrix: Csr,
    pub factor: Cholesky,
    /// Free unknowns that nothing resists and nothing uses, held at zero.
    pub idle: Vec<usize>,
}

impl Held {
    pub fn new(model: &Model, stopped: &dyn Fn() -> bool) -> Result<Held, ShellError> {
        let unknowns = Unknowns::new(model)?;
        let layers = Parts::new(model)?;
        let mut assembly = Assembly::new(&unknowns);
        matrices::stiffness(model, &unknowns, &layers, stopped, &mut |p, k| {
            assembly.add(p, k)
        })?;
        for n in 0..unknowns.free {
            // Every row gets its diagonal.
            assembly.touch(n);
        }
        let mut matrix = assembly.finish();
        let diagonal = matrix.diagonal();
        let idle: Vec<usize> = (0..unknowns.free).filter(|n| diagonal[*n] == 0.0).collect();
        if idle.len() == unknowns.free {
            return Err(if unknowns.free == 0 {
                ShellError::Empty
            } else {
                ShellError::NotHeld
            });
        }
        for n in &idle {
            if let Some(at) = matrix.position(*n, *n) {
                matrix.vals[at] = 1.0;
            }
        }
        let factor = Analysis::of(&matrix)?.factor(&matrix, stopped)?;
        // A motion without resistance is not always caught by the factor: its
        // pivots are then rounding.
        let probe: Vec<f64> = (0..unknowns.free)
            .map(|n| matrix.vals[matrix.position(n, n).unwrap_or(0)])
            .collect();
        let back = factor.solve(&probe)?;
        if back.iter().any(|v| !v.is_finite() || v.abs() > 1e13) {
            return Err(ShellError::NotHeld);
        }
        Ok(Held {
            unknowns,
            layers,
            matrix,
            factor,
            idle,
        })
    }
}

/// What a model does under loads.
#[derive(Clone, Debug)]
pub struct Rest {
    /// The unknowns of the whole model, as [`Model::unknowns`] counts them.
    pub(crate) values: Vec<f64>,
    pub(crate) unknowns: Unknowns,
    /// The forces of the supports, on the same unknowns.
    pub(crate) supports: Vec<f64>,
    /// For each shell element.
    pub shells: Vec<ShellState>,
    pub beams: Vec<BeamForces>,
    /// The force of each spring on the model.
    pub springs: Vec<DVec3>,
    /// How much of the free strains was laid on: for the stresses of the
    /// layers ([`crate::Layers::in_layer`]).
    pub free: f64,
    /// The sum of the loads and of what supports and springs answer.
    pub load: DVec3,
    pub support: DVec3,
    /// Loads and answers that do not cancel, over their size.
    pub unbalanced: f64,
    /// What is left of the equations of the free unknowns, over the loads and
    /// the answers of the supports.
    pub remainder: f64,
    /// Work of the loads on the way, half of force times displacement.
    pub energy: f64,
}

impl Rest {
    /// The unknowns of the whole model, as in [`crate::Mode::shape`].
    pub fn values(&self) -> &[f64] {
        &self.values
    }

    /// Displacement and turn of a place; the turn of a node of a solid is
    /// zero.
    pub fn at(&self, place: Place) -> Result<[DVec3; 2], ShellError> {
        self.read(&self.values, place)
    }

    /// Force and moment of the support on a place.
    pub fn support_at(&self, place: Place) -> Result<[DVec3; 2], ShellError> {
        self.read(&self.supports, place)
    }

    /// Of any point, radians.
    pub fn largest_turn(&self) -> f64 {
        let points = self.values[..self.unknowns.of_points()].chunks_exact(6);
        points
            .map(|p| DVec3::from_slice(&p[3..]).length())
            .fold(0.0, kangal_field::larger)
    }

    fn read(&self, from: &[f64], place: Place) -> Result<[DVec3; 2], ShellError> {
        let first = self.unknowns.first(place)?;
        let turn = match self.unknowns.width(place) {
            6 => DVec3::from_slice(&from[first + 3..first + 6]),
            _ => DVec3::ZERO,
        };
        Ok([DVec3::from_slice(&from[first..first + 3]), turn])
    }
}

/// The forces and moments at the ends of a side of a shell element.
fn on_edge(
    model: &Model,
    shell: usize,
    ends: [u32; 2],
    [a, b]: [DVec3; 2],
) -> Result<[(u32, DVec3, DVec3); 2], ShellError> {
    let wrong = ShellError::Reference("side of a shell element");
    let Some(own) = model.shells.get(shell).map(Shell::corners) else {
        return Err(wrong);
    };
    let is_side = |k: usize| {
        let side = [own[k], own[(k + 1) % own.len()]];
        side == ends || side == [ends[1], ends[0]]
    };
    if !(0..own.len()).any(is_side) {
        return Err(wrong);
    }
    let at = |p: u32| {
        let x = model.points.get(p as usize);
        x.copied().ok_or(ShellError::Reference("point"))
    };
    let along = at(ends[1])? - at(ends[0])?;
    let length = along.length();
    let mut turn = DVec3::ZERO;
    if let [p, q, r] = *own {
        // The side bows by `LEAD l t (1 - t) / 2` times the difference of the
        // turns at its ends, against the normal in the surface.
        let x = at(p)?;
        let up = (at(q)? - x).cross(at(r)? - x).normalize_or_zero();
        let out = along.cross(up).normalize_or_zero();
        turn = up * (crate::tri::LEAD * length * length * (a + b).dot(out) / 24.0);
    }
    Ok([
        (ends[0], (a * 2.0 + b) * (length / 6.0), -turn),
        (ends[1], (a + b * 2.0) * (length / 6.0), turn),
    ])
}

/// The forces that make a solid grow by a strain in every direction.
fn grown(s: &Solid, strain: f64, body: usize) -> Result<Vec<f64>, ShellError> {
    let own = ThermalMaterial::isotropic(s.material, strain);
    let warm = vec![1.0; s.mesh.nodes.len()];
    let rise = Temperatures {
        at_nodes: &warm,
        reference: 0.0,
    };
    let load = thermal_load(&s.mesh, PerElement::One(own), rise);
    let load = load.map_err(|_| ShellError::BadSolid(body))?;
    Ok(load.values().to_vec())
}

/// Forces on all unknowns of the model.
pub(crate) fn forces(
    model: &Model,
    unknowns: &Unknowns,
    layers: &Parts,
    loads: &[Load],
) -> Result<Vec<f64>, ShellError> {
    let mut out = vec![0.0; unknowns.count()];
    let mut put = |first: usize, f: DVec3| {
        for (o, f) in out[first..first + 3].iter_mut().zip(f.to_array()) {
            *o += f;
        }
    };
    let on_shell = |n: usize, put: &mut dyn FnMut(usize, DVec3), by: &dyn Fn(DVec3) -> DVec3| {
        if n >= model.shells.len() {
            return Err(ShellError::Reference("shell element"));
        }
        let element = model.element(n, layers)?;
        for (a, corner) in model.shells[n].corners().iter().enumerate() {
            let own: DVec3 = element
                .stations
                .iter()
                .map(|s| by(s.frame[2]) * (s.weight * s.shares[a]))
                .sum();
            put(6 * *corner as usize, own);
        }
        Ok(())
    };
    let mut bimoments = vec![[0.0; 2]; model.beams.len()];
    let mut on_beam = |n: usize, put: &mut dyn FnMut(usize, DVec3), by: &dyn Fn(f64) -> DVec3| {
        if n >= model.beams.len() {
            return Err(ShellError::Reference("beam"));
        }
        let (straight, bar) = model.straight(n)?;
        let own = straight.even_load(bar, by(bar.density * bar.section.area));
        for (end, own) in model.beams[n].ends.iter().zip(own.chunks_exact(6)) {
            put(6 * *end as usize, DVec3::from_slice(&own[..3]));
            put(6 * *end as usize + 3, DVec3::from_slice(&own[3..]));
        }
        let rates = &mut bimoments[n];
        (0..2).for_each(|end| rates[end] += own[RATE + end]);
        Ok(())
    };
    for load in loads {
        match load {
            Load::Force {
                place,
                force,
                moment,
            } => {
                let first = unknowns.first(*place)?;
                put(first, *force);
                if unknowns.width(*place) == 6 {
                    put(first + 3, *moment);
                } else if *moment != DVec3::ZERO {
                    return Err(ShellError::Loose(*place));
                }
            }
            Load::Pressure { shell, pressure } => {
                on_shell(*shell, &mut put, &|n| n * *pressure)?;
            }
            Load::OnShell { shell, force } => on_shell(*shell, &mut put, &|_| *force)?,
            Load::OnEdge { shell, ends, force } => {
                for (corner, force, moment) in on_edge(model, *shell, *ends, *force)? {
                    put(6 * corner as usize, force);
                    put(6 * corner as usize + 3, moment);
                }
            }
            Load::OnBeam { beam, force } => on_beam(*beam, &mut put, &|_| *force)?,
            Load::Free(by) => {
                for (n, shell) in model.shells.iter().enumerate() {
                    let held = model.layers[shell.layers].free_forces();
                    if held == [0.0; 8] {
                        continue;
                    }
                    let own = model.element(n, layers)?.answer(&held.map(|v| v * by));
                    for (corner, own) in shell.corners().iter().zip(own.chunks_exact(6)) {
                        put(6 * *corner as usize, DVec3::from_slice(&own[..3]));
                        put(6 * *corner as usize + 3, DVec3::from_slice(&own[3..]));
                    }
                }
                for (n, beam) in model.beams.iter().enumerate() {
                    let (straight, bar) = model.straight(n)?;
                    let f = by * bar.free * bar.young * bar.section.area;
                    for (end, own) in beam.ends.iter().zip(straight.stretch.chunks_exact(6)) {
                        put(6 * *end as usize, DVec3::from_slice(&own[..3]) * f);
                        put(6 * *end as usize + 3, DVec3::from_slice(&own[3..]) * f);
                    }
                }
                for (body, s) in model.solids.iter().enumerate() {
                    if s.free == 0.0 {
                        continue;
                    }
                    let place = Place::Solid {
                        body: body as u32,
                        node: 0,
                    };
                    let first = unknowns.first(place)?;
                    for (node, f) in grown(s, by * s.free, body)?.chunks_exact(3).enumerate() {
                        put(first + 3 * node, DVec3::from_slice(f));
                    }
                }
            }
            Load::Gravity(g) => {
                for (n, shell) in model.shells.iter().enumerate() {
                    let mass = model.layers[shell.layers].masses()[0];
                    on_shell(n, &mut put, &|_| *g * mass)?;
                }
                for n in 0..model.beams.len() {
                    on_beam(n, &mut put, &|mass| *g * mass)?;
                }
                for (body, s) in model.solids.iter().enumerate() {
                    if s.mesh.element_count() == 0 {
                        return Err(ShellError::BadSolid(body));
                    }
                    for (e, _, nodes) in s.mesh.elements() {
                        let m = kangal_fe::element_mass(&s.mesh, e)
                            .map_err(|_| ShellError::BadSolid(body))?;
                        for (node, row) in nodes.iter().zip(m.chunks_exact(nodes.len())) {
                            let place = Place::Solid {
                                body: body as u32,
                                node: *node,
                            };
                            let own: f64 = row.iter().sum();
                            put(unknowns.first(place)?, *g * (own * s.density));
                        }
                    }
                }
            }
        }
    }
    let rates = out[model.first_rate()..].iter_mut();
    rates
        .zip(bimoments.iter().flatten())
        .for_each(|(o, b)| *o += b);
    Ok(out)
}

impl Model {
    /// Solves for each set of loads.
    pub fn rest(
        &self,
        cases: &[Vec<Load>],
        stopped: &dyn Fn() -> bool,
    ) -> Result<Vec<Rest>, ShellError> {
        let held = Held::new(self, stopped)?;
        let u = &held.unknowns;
        // What the held values pull at.
        let fixed = u.spread(&vec![0.0; u.free], true);
        let mut pulled = vec![0.0; u.count()];
        if u.is_driven() {
            self.resist(&held, &fixed, &mut pulled, stopped)?;
        }
        let mut whole = Vec::with_capacity(cases.len());
        let mut sides = Vec::with_capacity(cases.len());
        for loads in cases {
            let f = forces(self, u, &held.layers, loads)?;
            let net: Vec<f64> = f.iter().zip(&pulled).map(|(f, p)| f - p).collect();
            let side = u.gather(&net);
            if let Some(n) = held.idle.iter().find(|n| side[**n] != 0.0) {
                return Err(ShellError::Loose(u.owner(*n)));
            }
            whole.push(f);
            sides.push(side);
        }
        let answers = held.factor.solve_all(&sides)?;
        whole
            .into_iter()
            .zip(answers)
            .zip(cases)
            .map(|((f, x), loads)| self.finish(&held, f, u.spread(&x, true), loads, stopped))
            .collect()
    }

    /// `out += K u` over all unknowns.
    fn resist(
        &self,
        held: &Held,
        u: &[f64],
        out: &mut [f64],
        stopped: &dyn Fn() -> bool,
    ) -> Result<(), ShellError> {
        matrices::stiffness(self, &held.unknowns, &held.layers, stopped, &mut |p, k| {
            for (r, row) in p.iter().zip(k.chunks_exact(p.len())) {
                out[*r] += row.iter().zip(p).map(|(k, c)| k * u[*c]).sum::<f64>();
            }
        })
    }

    fn finish(
        &self,
        held: &Held,
        f: Vec<f64>,
        values: Vec<f64>,
        loads: &[Load],
        stopped: &dyn Fn() -> bool,
    ) -> Result<Rest, ShellError> {
        let u = &held.unknowns;
        let mut net = vec![0.0; u.count()];
        self.resist(held, &values, &mut net, stopped)?;
        net.iter_mut().zip(&f).for_each(|(n, f)| *n -= f);
        let supports = u.on_supports(&net);
        let total = |v: &[f64]| -> DVec3 {
            (0..u.count())
                .filter(|n| u.is_displacement(*n))
                .map(|n| DVec3::AXES[u.axis(n)] * v[n])
                .sum()
        };
        let springs: Vec<DVec3> = self.springs.iter().map(|s| s.force(&values)).collect();
        let (load, mut support) = (total(&f), total(&supports));
        support += springs.iter().sum::<DVec3>();
        let size: f64 = (0..u.count())
            .filter(|n| u.is_displacement(*n))
            .map(|n| f[n].abs() + supports[n].abs())
            .sum::<f64>()
            + springs.iter().map(|f| f.length()).sum::<f64>();
        let left: f64 = u.gather(&net).iter().map(|v| v * v).sum();
        let acting: f64 = f.iter().chain(&supports).map(|v| v * v).sum();
        let shells = self.states(&held.layers, &values)?;
        let mut even = vec![DVec3::ZERO; self.beams.len()];
        for load in loads {
            match load {
                Load::OnBeam { beam, force } => even[*beam] += *force,
                Load::Gravity(g) => {
                    for (even, beam) in even.iter_mut().zip(&self.beams) {
                        let bar = &self.bars[beam.bar];
                        *even += *g * (bar.density * bar.section.area);
                    }
                }
                _ => {}
            }
        }
        let free = loads
            .iter()
            .map(|l| if let Load::Free(by) = l { *by } else { 0.0 })
            .sum();
        let beams = (0..self.beams.len())
            .map(|n| {
                let (straight, bar) = self.straight(n)?;
                Ok(straight.forces(bar, &self.of_beam(n, &values), even[n], free))
            })
            .collect::<Result<_, ShellError>>()?;
        Ok(Rest {
            energy: 0.5 * f.iter().zip(&values).map(|(f, u)| f * u).sum::<f64>(),
            values,
            unknowns: u.clone(),
            supports,
            shells,
            beams,
            springs,
            free,
            load,
            support,
            remainder: (left / acting.max(f64::MIN_POSITIVE)).sqrt(),
            unbalanced: (load + support).length() / size.max(f64::MIN_POSITIVE),
        })
    }
}

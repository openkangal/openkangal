// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies, electrodes and loads, and their equations. Each node has three
//! movements and, in a ceramic, a voltage, counted in a unit that makes both alike
//! in size.

use super::material::Constants;
use crate::error::CoupledError;
use crate::held::{Load, Movements, Stand, Sum};
use crate::mesh::{mass, Mesh, Side, FOUR};
use crate::system::{Numbers, System};
use crate::tensor::{strains, times, Six, Tensor};
use crate::turned::{axes_along, turned};
use crate::Stopped;
use kangal_field::vec3::{dot, V3};
use std::collections::BTreeMap;

#[derive(Clone, Debug)]
pub struct PiezoModel {
    pub mesh: Mesh,
    /// Of each body the mesh names.
    pub bodies: Vec<PiezoBody>,
    pub electrodes: Vec<Electrode>,
    pub stands: Vec<Stand>,
    pub loads: Vec<Load>,
}

#[derive(Clone, Debug)]
pub struct PiezoBody {
    pub made: Made,
    /// t/mm³.
    pub density: f64,
    /// The part of the work of straining that is lost in a swing (1/Q).
    pub loss: f64,
}

#[derive(Clone, Debug)]
pub enum Made {
    /// What has no part in the field: metal, glue, glass.
    Solid(Tensor),
    Ceramic {
        constants: Constants,
        /// The way it was poled.
        axis: V3,
        /// The tangent of the loss angle of its permittivity.
        tangent: f64,
    },
}

/// A thin coat of metal on faces of ceramics.
#[derive(Clone, Debug, PartialEq)]
pub struct Electrode {
    pub name: String,
    pub sides: Vec<Side>,
    pub drive: Drive,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Drive {
    /// V.
    Voltage(f64),
    /// Nothing is joined to it: its voltage is found.
    Open,
}

/// A body with its matrices in the axes of the part.
struct Laws {
    stiffness: Tensor,
    ceramic: Option<([Six; 3], [V3; 3], f64)>,
    density: f64,
    loss: f64,
}

/// How much of each part goes into an element matrix.
#[derive(Clone, Copy)]
pub(super) enum Of {
    /// Stiffness, coupling and permittivity.
    Rest,
    /// What a swing loses, the part times `j`.
    Loss,
    Mass,
}

pub(super) struct Equations<'a> {
    pub model: &'a PiezoModel,
    laws: Vec<Laws>,
    /// V in one unit of the voltage inside.
    pub volts: f64,
    pub system: System,
    /// Unknowns from here on are voltages.
    pub movements: usize,
    pub loose: Vec<(u32, V3)>,
}

/// Values of an element: movements first, then voltages.
pub(super) const OWN: usize = 40;

fn is_ceramic(b: &PiezoBody) -> bool {
    matches!(b.made, Made::Ceramic { .. })
}

fn laws(b: &PiezoBody) -> Result<Laws, CoupledError> {
    if !(b.density > 0.0 && b.loss >= 0.0 && b.density.is_finite() && b.loss.is_finite()) {
        return Err(CoupledError::bad("a density or a loss cannot be used"));
    }
    let (stiffness, ceramic) = match &b.made {
        Made::Solid(c) => (*c, None),
        Made::Ceramic {
            constants: c,
            axis,
            tangent,
        } => {
            let axes = axes_along(*axis);
            let axes = axes.ok_or_else(|| CoupledError::bad("the poling has no direction"))?;
            let made = turned(&axes, &c.stiffness, &c.piezo, c.permittivity);
            let (c, e, eps) = made.ok_or_else(|| CoupledError::bad("the poling"))?;
            (c, Some((e, eps, *tangent)))
        }
    };
    Ok(Laws {
        stiffness,
        ceramic,
        density: b.density,
        loss: b.loss,
    })
}

impl<'a> Equations<'a> {
    /// `floats`: as for [`Movements::new`]; `drives`: of each electrode its
    /// voltage, `None` for one that is open.
    pub fn new(
        model: &'a PiezoModel,
        drives: &[Option<f64>],
        floats: bool,
        stopped: Stopped,
    ) -> Result<Equations<'a>, CoupledError> {
        let mesh = &model.mesh;
        if mesh.body.iter().any(|b| *b as usize >= model.bodies.len()) {
            return Err(CoupledError::bad("an element is in no body"));
        }
        let laws: Vec<Laws> = model.bodies.iter().map(laws).collect::<Result<_, _>>()?;
        let ceramics = laws.iter().filter_map(|l| Some((l, l.ceramic.as_ref()?)));
        let ratio = ceramics.map(|(l, c)| l.stiffness[2][2] / c.1[2][2]);
        let ratio = ratio.reduce(kangal_field::larger);
        let volts = ratio.ok_or_else(|| CoupledError::bad("no body is a ceramic"))?;
        let volts = volts.sqrt();
        let moved = Movements::new(mesh, &model.stands, floats)?;
        let movements = moved.count;
        let (mut of, mut count) = (moved.of, moved.count);
        voltages(model, drives, volts, &mut of, &mut count)?;
        let elements: Vec<Vec<u32>> = (0..mesh.tets.len()).map(|t| on(mesh, t).to_vec()).collect();
        if stopped() {
            return Err(CoupledError::Stopped);
        }
        let system = System::new(of, count, &elements)?;
        Ok(Equations {
            model,
            laws,
            volts,
            system,
            movements,
            loose: moved.loose,
        })
    }

    pub fn numbers(&self, of: Of, stopped: Stopped) -> Result<Numbers, CoupledError> {
        let mut out = self.system.numbers();
        for t in 0..self.model.mesh.tets.len() {
            if t % 1024 == 0 && stopped() {
                return Err(CoupledError::Stopped);
            }
            let own = self.element(t, of);
            self.system.add(&mut out, &on(&self.model.mesh, t), &own);
        }
        Ok(out)
    }

    /// The matrix of element `t` over all its values.
    fn element(&self, t: usize, of: Of) -> Vec<f64> {
        let mesh = &self.model.mesh;
        let law = &self.laws[mesh.body[t] as usize];
        let e = mesh.element(t);
        let mut out = vec![0.0; OWN * OWN];
        let [elastic, coupling, field] = match of {
            Of::Rest => [1.0, 1.0, 1.0],
            Of::Loss => [law.loss, 0.0, law.ceramic.as_ref().map_or(0.0, |c| -c.2)],
            Of::Mass => {
                for a in 0..10 {
                    for b in 0..10 {
                        let m = law.density * e.volume * mass(a, b);
                        for k in 0..3 {
                            out[(3 * a + k) * OWN + 3 * b + k] = m;
                        }
                    }
                }
                return out;
            }
        };
        let w = 0.25 * e.volume;
        for l in &FOUR {
            let g = e.gradients(l);
            let b = g.map(strains);
            // The stress each movement makes.
            let pulled = b.map(|b| b.map(|s| times(&law.stiffness, &s)));
            for i in 0..30 {
                for j in 0..30 {
                    let s: f64 = b[i / 3][i % 3]
                        .iter()
                        .zip(&pulled[j / 3][j % 3])
                        .map(|(a, b)| a * b)
                        .sum();
                    out[i * OWN + j] += w * elastic * s;
                }
            }
            let Some((piezo, eps, _)) = &law.ceramic else {
                continue;
            };
            for (q, gq) in g.iter().enumerate() {
                // The stress of a voltage there, eᵀ grad.
                let mut own = [0.0; 6];
                for (j, own) in own.iter_mut().enumerate() {
                    *own = (0..3).map(|p| piezo[p][j] * gq[p]).sum();
                }
                for i in 0..30 {
                    let s: f64 = b[i / 3][i % 3].iter().zip(&own).map(|(a, b)| a * b).sum();
                    let k = w * coupling * self.volts * s;
                    out[i * OWN + 30 + q] += k;
                    out[(30 + q) * OWN + i] += k;
                }
                let flux = eps.map(|row| dot(row, *gq));
                for (r, gr) in g.iter().enumerate() {
                    out[(30 + r) * OWN + 30 + q] -=
                        w * field * self.volts * self.volts * dot(*gr, flux);
                }
            }
        }
        out
    }

    /// What all values together leave at each of them: forces, and charges times
    /// the unit of the voltage, taken away.
    pub fn left(&self, x: &[f64], of: Of) -> Vec<f64> {
        let mut out = vec![0.0; x.len()];
        for t in 0..self.model.mesh.tets.len() {
            let on = on(&self.model.mesh, t);
            let own = self.element(t, of);
            for (row, a) in own.chunks_exact(OWN).zip(on) {
                let sum: f64 = row.iter().zip(on).map(|(k, b)| k * x[b as usize]).sum();
                out[a as usize] += sum;
            }
        }
        out
    }

    /// The charge brought onto each electrode, N·mm/V, from what is `left`.
    pub fn charges(&self, left: &[f64]) -> Vec<f64> {
        let from = 3 * self.model.mesh.nodes.len();
        let of = |e: &Electrode| {
            let own = nodes(&e.sides).into_iter();
            -own.map(|n| left[from + n as usize]).sum::<f64>() / self.volts
        };
        self.model.electrodes.iter().map(of).collect()
    }

    /// The way of each node, mm.
    pub fn moved(&self, x: &[f64]) -> Vec<V3> {
        let nodes = self.model.mesh.nodes.len();
        x[..3 * nodes]
            .chunks_exact(3)
            .map(|c| [c[0], c[1], c[2]])
            .collect()
    }

    /// V at each node; 0 where there is no ceramic.
    pub fn potential(&self, x: &[f64]) -> Vec<f64> {
        let from = 3 * self.model.mesh.nodes.len();
        x[from..].iter().map(|p| p * self.volts).collect()
    }

    /// Stress and field at the corners of element `t`.
    pub fn at_corners(&self, t: usize, moved: &[V3], volts: &[f64]) -> [(Six, V3); 4] {
        let mesh = &self.model.mesh;
        let law = &self.laws[mesh.body[t] as usize];
        let (e, own) = (mesh.element(t), mesh.tets[t]);
        crate::mesh::CORNERS.map(|l| {
            let g = e.gradients(&l);
            let (mut strain, mut field) = ([0.0; 6], [0.0; 3]);
            for (g, n) in g.into_iter().zip(own) {
                let (b, u) = (strains(g), moved[n as usize]);
                for (b, u) in b.iter().zip(u) {
                    strain.iter_mut().zip(b).for_each(|(s, b)| *s += u * b);
                }
                kangal_field::vec3::add(&mut field, -volts[n as usize], g);
            }
            let mut stress = times(&law.stiffness, &strain);
            match &law.ceramic {
                Some((piezo, _, _)) => {
                    for (j, s) in stress.iter_mut().enumerate() {
                        *s -= (0..3).map(|p| piezo[p][j] * field[p]).sum::<f64>();
                    }
                }
                None => field = [0.0; 3],
            }
            (stress, field)
        })
    }

    /// The axis along which body `b` was poled; `None`: it is no ceramic.
    pub fn poled(&self, b: usize) -> Option<V3> {
        match &self.model.bodies[b].made {
            Made::Ceramic { axis, .. } => {
                let size = dot(*axis, *axis).sqrt();
                Some(axis.map(|v| v / size))
            }
            Made::Solid(_) => None,
        }
    }
}

/// The numbers of the values of element `t`.
fn on(mesh: &Mesh, t: usize) -> [u32; OWN] {
    let from = 3 * mesh.nodes.len() as u32;
    let own = mesh.tets[t];
    let mut out = [0; OWN];
    for (a, n) in own.into_iter().enumerate() {
        for k in 0..3 {
            out[3 * a + k] = 3 * n + k as u32;
        }
        out[30 + a] = from + n;
    }
    out
}

pub(super) fn nodes(sides: &[Side]) -> Vec<u32> {
    let mut out: Vec<u32> = sides.iter().flatten().copied().collect();
    out.sort_unstable();
    out.dedup();
    out
}

/// The voltages of all nodes behind the movements.
fn voltages(
    model: &PiezoModel,
    drives: &[Option<f64>],
    unit: f64,
    of: &mut Vec<Sum>,
    count: &mut usize,
) -> Result<(), CoupledError> {
    let mesh = &model.mesh;
    let (piece, pieces) = mesh.pieces(|t| is_ceramic(&model.bodies[mesh.body[t] as usize]));
    let mut taken: BTreeMap<u32, (usize, Sum)> = BTreeMap::new();
    let mut has_level = vec![false; pieces];
    for (k, (e, drive)) in model.electrodes.iter().zip(drives).enumerate() {
        let bad = |why: &str| Err(CoupledError::bad(format!("{}: {why}", e.name)));
        let own = nodes(&e.sides);
        if own.is_empty() {
            return bad("it stands on no face");
        }
        if own.iter().any(|n| piece[*n as usize] == u32::MAX) {
            return bad("it stands on a body that is no ceramic: pick the face of the ceramic");
        }
        let sum = match drive {
            Some(v) if v.is_finite() => Sum::given(v / unit),
            Some(_) => return bad("its voltage is not a number"),
            None => {
                *count += 1;
                Sum::of(*count - 1)
            }
        };
        for n in own {
            has_level[piece[n as usize] as usize] |= sum.is_fixed();
            if let Some((other, _)) = taken.insert(n, (k, sum)) {
                if other != k {
                    let name = &model.electrodes[other].name;
                    return bad(&format!("it touches {name}: leave a gap between the two"));
                }
            }
        }
    }
    for (n, p) in piece.iter().enumerate() {
        of.push(match (p, taken.get(&(n as u32))) {
            (&u32::MAX, _) => Sum::default(),
            (_, Some((_, sum))) => *sum,
            // Without any level the first node gives it.
            (p, None) if !has_level[*p as usize] => {
                has_level[*p as usize] = true;
                Sum::default()
            }
            _ => {
                *count += 1;
                Sum::of(*count - 1)
            }
        });
    }
    Ok(())
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Layer after layer (docs/design/additive.md, "Layer by layer"): a layer is
//! laid on what is there, free of stress, and shrinks by the inherent strain
//! of its process. What is below holds it back and bends.

use crate::plastic::{flow, Yield};
use crate::{Grid, PrintError};
use glam::DVec3;
use kangal_topology::elastic::stiffness::isotropic;
use kangal_topology::elastic::{
    Displacements, ElasticError, Hold, Matrix6, Model, Prepared, Solver, Tolerance,
};
use kangal_voxel::parts::parts;
use kangal_voxel::{Dense, Frame};

/// Where a piece hangs in the air for some layers, the room around it has
/// this part of its stiffness: else nothing would hold it.
const AIR: f32 = 1e-4;
/// The equations are solved to this part of their loads.
pub(crate) const TOLERANCE: Tolerance = Tolerance {
    residual: 1e-5,
    iterations: 1500,
};
/// Stresses over the yield by less than this are left.
const OVER: f64 = 0.02;
/// Rounds in which the stresses over the yield are brought down.
const ROUNDS: usize = 30;

/// What is laid down.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Material {
    /// MPa.
    pub young: f64,
    pub poisson: f64,
    /// MPa; `None`: it stays elastic.
    pub yields: Option<f64>,
}

impl Material {
    /// Its shear modulus, MPa.
    pub(crate) fn shear(&self) -> f64 {
        self.young / (2.0 * (1.0 + self.poisson))
    }
}

/// How it is built.
#[derive(Clone, Debug, PartialEq)]
pub struct Plan {
    pub material: Material,
    /// How much a layer changes its lengths along x, y (in the layer) and z
    /// (up) if nothing holds it; negative: it shrinks.
    pub strain: [f64; 3],
    /// The states kept: after so many layers of cubes, rising.
    pub keep: Vec<usize>,
}

/// The build after some layers.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct State {
    /// So many layers of cubes are there.
    pub layers: usize,
    /// The way of each node of the grid, mm.
    pub moved: Vec<DVec3>,
    /// The stress in each cube, MPa: `xx, yy, zz, yz, zx, xy` of the printer.
    pub stress: Vec<[f32; 6]>,
    /// How far each cube has yielded: the even plastic strain.
    pub yielded: Vec<f32>,
}

/// How the cubes want to change their lengths while the part grows, and how
/// strong they are meanwhile.
pub trait Shrinking {
    /// Layer `k` of cubes is laid: writes how the free lengths of all cubes
    /// there change until the next one comes (`xx, yy, zz, yz, zx, xy`, shear
    /// as angles). `strain` is zero before.
    fn laid(
        &mut self,
        k: usize,
        strain: &mut [[f32; 6]],
        stopped: &dyn Fn() -> bool,
    ) -> Result<(), PrintError>;

    /// The same after the last layer, still on the plate; whether there is
    /// anything.
    fn finished(&mut self, _strain: &mut [[f32; 6]]) -> bool {
        false
    }

    /// The yield strength cube `e` has now, `cold` when it is cold, MPa.
    fn strength(&self, _e: usize, cold: f64) -> f64 {
        cold
    }
}

/// Every layer shrinks alike when it is laid, and never again.
struct Alike([f64; 3], usize);

impl Shrinking for Alike {
    fn laid(
        &mut self,
        k: usize,
        strain: &mut [[f32; 6]],
        _stopped: &dyn Fn() -> bool,
    ) -> Result<(), PrintError> {
        let [x, y, z] = self.0.map(|s| s as f32);
        strain[k * self.1..].fill([x, y, z, 0.0, 0.0, 0.0]);
        Ok(())
    }
}

/// The finished build, still on its plate.
#[derive(Clone, Debug)]
pub struct Built {
    pub kept: Vec<State>,
    pub last: State,
    /// The forces the part alone has on its nodes.
    pub(crate) inner: Vec<DVec3>,
    /// Those of the part with its supports, when it has some.
    pub(crate) whole: Option<Vec<DVec3>>,
    pub(crate) material: Matrix6,
    pub(crate) yields: Option<Yield>,
    /// By which part of the yield the worst stress stayed over it.
    pub over: f64,
    /// For each layer of cubes how high its upper side stands above where it
    /// belongs when the next one comes, mm.
    pub rises: Vec<f64>,
}

/// How many nodes `layers` layers of cubes have.
pub(crate) fn nodes(frame: &Frame, layers: usize) -> usize {
    (frame.dims[0] + 1) * (frame.dims[1] + 1) * (layers + 1)
}

/// What has added up so far.
pub(crate) struct Sum {
    pub(crate) state: State,
    pub(crate) inner: Vec<DVec3>,
    pub(crate) whole: Option<Vec<DVec3>>,
}

/// How full the cubes are, as three questions want it.
#[derive(Clone, Copy)]
pub(crate) struct Filled<'a> {
    /// Of the part.
    pub(crate) part: &'a [f32],
    /// Of the part and its supports, when it has some.
    pub(crate) laid: Option<&'a [f32]>,
    /// As the equations have it: with the room that holds loose pieces.
    pub(crate) share: &'a [f32],
}

impl Sum {
    /// Room for one more layer of cubes: nothing has happened to it yet.
    fn grow(&mut self, frame: &Frame) {
        let layers = frame.dims[2];
        self.state.layers = layers;
        self.state.moved.resize(nodes(frame, layers), DVec3::ZERO);
        self.state.stress.resize(frame.len(), [0.0; 6]);
        self.state.yielded.resize(frame.len(), 0.0);
        self.inner.resize(nodes(frame, layers), DVec3::ZERO);
        if let Some(whole) = &mut self.whole {
            whole.resize(nodes(frame, layers), DVec3::ZERO);
        }
    }

    /// Lets the cubes `yields` gives a strength for yield until none is far
    /// over it. By which part of that the worst one still is.
    pub(crate) fn settle(
        &mut self,
        ready: &mut Prepared,
        solver: &Solver,
        body: Filled,
        yields: &dyn Fn(usize) -> Option<Yield>,
        stopped: &dyn Fn() -> bool,
    ) -> Result<f64, PrintError> {
        let count = self.state.stress.len();
        let mut strain = vec![[0f32; 6]; count];
        let mut more = vec![0f32; count];
        let mut round = 0;
        loop {
            let mut worst = 0f64;
            for (e, (strain, more)) in strain.iter_mut().zip(&mut more).enumerate() {
                let stress = self.state.stress[e].map(f64::from);
                let own = yields(e).and_then(|y| Some((flow(stress, y)?, y)));
                *strain = own.map_or([0.0; 6], |((s, _), _)| s.map(|v| v as f32));
                let over = own.map_or(0.0, |((_, over), _)| over);
                *more = own.map_or(0.0, |(_, y)| (over * y.strength / (3.0 * y.shear)) as f32);
                if !(over.is_finite() && stress.iter().all(|s| s.is_finite())) {
                    return Err(PrintError::Value("a stress of the layers"));
                }
                worst = worst.max(over);
            }
            if worst < OVER || round == ROUNDS {
                return Ok(worst);
            }
            round += 1;
            self.add(ready, solver, body, &strain, stopped)?;
            for (sum, more) in self.state.yielded.iter_mut().zip(&more) {
                *sum += more;
            }
        }
    }

    /// The body moves by `u` more: its ways, stresses and inner forces.
    pub(crate) fn follow(&mut self, solver: &Solver, body: Filled, u: &Displacements) {
        let material = solver.materials()[0];
        let more = solver.stresses(u, |e| (body.share[e] > 0.0).then_some(material));
        for (sum, more) in self.state.stress.iter_mut().zip(&more.values) {
            for (sum, more) in sum.iter_mut().zip(more) {
                *sum += more;
            }
        }
        for (n, sum) in self.state.moved.iter_mut().enumerate() {
            *sum += solver.at_node(u, n);
        }
        let hold = |sums: &mut Vec<DVec3>, share: &[f32]| {
            for (sum, f) in sums.iter_mut().zip(solver.holding_forces(0, share, u)) {
                *sum += f;
            }
        };
        hold(&mut self.inner, body.part);
        if let (Some(whole), Some(laid)) = (&mut self.whole, body.laid) {
            hold(whole, laid);
        }
    }

    /// The cubes in `share` take the strains `strain`: adds what that does
    /// to the body as it stands.
    pub(crate) fn add(
        &mut self,
        ready: &mut Prepared,
        solver: &Solver,
        body: Filled,
        strain: &[[f32; 6]],
        stopped: &dyn Fn() -> bool,
    ) -> Result<(), PrintError> {
        let force = solver.strain_load(0, body.share, strain);
        let u = match ready.solve(&force, None, TOLERANCE, stopped) {
            Ok(u) => u,
            // All of it goes into the plate.
            Err(ElasticError::NoForce) => return Ok(()),
            Err(e) => return Err(e.into()),
        };
        self.follow(solver, body, &u);
        let material = solver.materials()[0];
        for (sum, strain) in self.state.stress.iter_mut().zip(strain) {
            for (r, sum) in sum.iter_mut().enumerate() {
                let row = material[r].iter().zip(strain);
                let free: f64 = row.map(|(d, s)| d * f64::from(*s)).sum();
                *sum -= free as f32;
            }
        }
        for (n, f) in solver.strain_load(0, body.part, strain).on {
            self.inner[n] -= f;
        }
        if let (Some(whole), Some(laid)) = (&mut self.whole, body.laid) {
            for (n, f) in solver.strain_load(0, laid, strain).on {
                whole[n] -= f;
            }
        }
        Ok(())
    }
}

/// Does everything there hang together with the plate?
fn stands(frame: &Frame, share: &[f32]) -> bool {
    let own = Dense::new(*frame, share.to_vec());
    let pieces = parts(&own, |v| v > 0.0);
    let layer = frame.dims[0] * frame.dims[1];
    let mut on_plate = vec![false; pieces.sizes.len()];
    for n in pieces.of[..layer].iter().filter(|n| **n > 0) {
        on_plate[*n as usize - 1] = true;
    }
    on_plate.into_iter().all(|b| b)
}

/// The highest of the upper corners of the cubes there in layer `k`.
fn rise(frame: &Frame, is_there: &[bool], moved: &[DVec3], k: usize) -> f64 {
    let [nx, ny, _] = frame.dims;
    let level = (nx + 1) * (ny + 1) * (k + 1);
    let mut out = f64::NEG_INFINITY;
    for (e, _) in is_there.iter().enumerate().filter(|(_, there)| **there) {
        let n = level + e % nx + (nx + 1) * (e / nx);
        for corner in [n, n + 1, n + nx + 1, n + nx + 2] {
            out = out.max(moved[corner].z);
        }
    }
    if out.is_finite() {
        out
    } else {
        0.0
    }
}

/// Builds `grid` layer by layer, each shrinking by the strain of `plan`.
/// `told`: how many layers are done.
pub fn build(
    grid: &Grid,
    plan: &Plan,
    told: &mut dyn FnMut(usize),
    stopped: &dyn Fn() -> bool,
) -> Result<Built, PrintError> {
    if !plan.strain.iter().all(|s| s.abs() < 0.5) {
        return Err(PrintError::Value("the strain of a layer"));
    }
    let mut alike = Alike(plan.strain, grid.layer());
    build_by(grid, plan, &mut alike, told, stopped)
}

/// [`build`] with a strain that `shrinking` says for every cube and layer;
/// that of `plan` is not asked.
pub fn build_by(
    grid: &Grid,
    plan: &Plan,
    shrinking: &mut dyn Shrinking,
    told: &mut dyn FnMut(usize),
    stopped: &dyn Fn() -> bool,
) -> Result<Built, PrintError> {
    let m = plan.material;
    if !(m.young > 0.0 && m.young.is_finite() && m.poisson > -1.0 && m.poisson < 0.5) {
        return Err(ElasticError::Material.into());
    }
    if m.yields.is_some_and(|y| !(y > 0.0 && y.is_finite())) {
        return Err(PrintError::Value("the yield strength"));
    }
    let material = isotropic(m.young, m.poisson);
    let yields = m.yields.map(|strength| Yield {
        strength,
        shear: m.shear(),
    });
    let has_support = grid.support.iter().any(|s| *s > 0.0);
    let mut sum = Sum {
        state: State::default(),
        inner: Vec::new(),
        whole: has_support.then(Vec::new),
    };
    let mut kept = Vec::new();
    let mut rises = Vec::new();
    let mut over = 0f64;
    let layers = grid.layers();
    // One time more after the last layer, for what happens to the whole.
    for step in 0..=layers {
        if stopped() {
            return Err(PrintError::Stopped);
        }
        let k = step.min(layers - 1);
        let mut frame = grid.frame;
        frame.dims[2] = k + 1;
        sum.grow(&frame);
        let count = frame.len();
        let mut strain = vec![[0f32; 6]; count];
        if step < layers {
            shrinking.laid(k, &mut strain, stopped)?;
        } else if !shrinking.finished(&mut strain) {
            break;
        }
        let laid = grid.laid(count);
        let is_there: Vec<bool> = laid.iter().map(|v| *v > 0.0).collect();
        let new = k * grid.layer();
        if is_there[new..].iter().any(|t| *t) {
            for (strain, there) in strain.iter_mut().zip(&is_there) {
                if !there {
                    *strain = [0.0; 6];
                } else if !strain.iter().all(|s| s.abs() < 0.5) {
                    return Err(PrintError::Value("the strain of a layer"));
                }
            }
            let mut share = laid.clone();
            if !stands(&frame, &share) {
                share.iter_mut().for_each(|v| *v = v.max(AIR));
            }
            let mut model = Model::new(frame);
            model.holds.push(Hold {
                nodes: (0..nodes(&frame, 0)).collect(),
                axes: [true; 3],
            });
            let solver = Solver::new(&model, &[material])?;
            let shares = [share];
            let mut ready = solver.prepare(&shares, stopped)?;
            let body = Filled {
                part: &grid.part[..count],
                laid: has_support.then_some(&laid[..]),
                share: &shares[0],
            };
            sum.add(&mut ready, &solver, body, &strain, stopped)?;
            if let Some(cold) = yields {
                let own = |e: usize| {
                    is_there[e].then(|| Yield {
                        strength: shrinking.strength(e, cold.strength),
                        ..cold
                    })
                };
                let left = sum.settle(&mut ready, &solver, body, &own, stopped)?;
                over = over.max(left);
            }
        }
        if step == layers {
            break;
        }
        rises.push(rise(&frame, &is_there[new..], &sum.state.moved, k));
        if plan.keep.contains(&(k + 1)) {
            kept.push(sum.state.clone());
        }
        told(k + 1);
    }
    Ok(Built {
        kept,
        last: sum.state,
        inner: sum.inner,
        whole: sum.whole,
        material,
        yields,
        over,
        rises,
    })
}

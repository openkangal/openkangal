// SPDX-License-Identifier: AGPL-3.0-or-later
//! How many times its loads a model takes until it buckles.

use crate::matrices::{each_way, of_shell, poll, unknowns_of};
use crate::model::{Load, Model, Place, ShellError};
use crate::pressed::{has_other_half, turning, SolidPressure};
use crate::rest::{Held, Rest};
use crate::system::Assembly;
use crate::vibrate::off;
use glam::DVec3;
use kangal_fe::loaded::signed::{ends, Ends, SignedPair, SignedPencil, Wanted};
use kangal_fe::{element_geometrics, largest_strain, Prestress};
use kangal_linsolve::{Csr, SolveError};

#[derive(Clone, Debug)]
pub struct BucklingMode {
    /// Times the loads.
    pub factor: f64,
    /// All unknowns of the model, the longest displacement of a point 1.
    pub shape: Vec<f64>,
    /// What is left of the equations over their size.
    pub remainder: f64,
}

#[derive(Clone, Debug)]
pub struct Buckled {
    /// The state under the loads.
    pub rest: Rest,
    /// By rising factor.
    pub modes: Vec<BucklingMode>,
    /// Factors above this one are not looked for: strains would be as large as
    /// 1 there.
    pub beyond: f64,
    /// Every factor asked for is there or is known not to exist.
    pub complete: bool,
    /// The rim of what is pressed can move, and the pressure that keeps its
    /// direction gave the lower factor: that one is told.
    pub keeps: bool,
}

struct Pressed<'a> {
    held: &'a Held,
    /// Of the tension, so that it is softer where it is pressed.
    tension: &'a Csr,
    /// Of the pressures that turn with the walls.
    turning: Option<&'a Csr>,
}

/// A shape whose equations are off by more than this part with both halves of the
/// turning pressures is none of the model; the same limit as for solids.
const FALSE_SHAPE: f64 = 0.1;

/// What the half `other` that is left out does at the shape of `pair`, over the other
/// parts of its equations.
fn left_out(matrix: &Csr, other: &Csr, pair: &SignedPair) -> f64 {
    let (mut own, mut more) = (vec![0.0; pair.vector.len()], vec![0.0; pair.vector.len()]);
    matrix.matvec(&pair.vector, &mut own);
    other.matvec(&pair.vector, &mut more);
    let length = |v: &[f64]| v.iter().map(|x| x * x).sum::<f64>().sqrt();
    length(&more) / (pair.theta.abs() * length(&own))
}

impl SignedPencil for Pressed<'_> {
    fn size(&self) -> usize {
        self.held.unknowns.free
    }

    fn solve_all(&self, b: &[Vec<f64>]) -> Result<Vec<Vec<f64>>, SolveError> {
        self.held.factor.solve_all(b)
    }

    fn metric(&self, x: &[f64], y: &mut [f64]) {
        self.held.matrix.matvec(x, y);
    }

    fn load(&self, x: &[f64], y: &mut [f64]) {
        self.tension.matvec(x, y);
        if let Some(turning) = self.turning {
            let mut more = vec![0.0; y.len()];
            turning.matvec(x, &mut more);
            y.iter_mut().zip(more).for_each(|(y, m)| *y += m);
        }
        y.iter_mut().for_each(|y| *y = -*y);
    }
}

impl Model {
    /// The lowest `count` factors on `loads`. Pressures turn with the walls,
    /// the other loads keep their directions, and the shape before buckling is
    /// taken as the shape without load.
    pub fn buckle(
        &self,
        loads: &[Load],
        count: usize,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Buckled, ShellError> {
        self.buckle_pressed(loads, &[], count, stopped)
    }

    /// The same with pressures on solids, whose forces are among `loads`: they
    /// turn with their faces too. Where the rim of what is pressed can move,
    /// the pressures are also taken to keep their direction, and the answer
    /// with the lower first factor is given ([`Buckled::keeps`]).
    pub fn buckle_pressed(
        &self,
        loads: &[Load],
        on_solids: &[SolidPressure],
        count: usize,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Buckled, ShellError> {
        let case = [loads.to_vec()];
        let rest = self.rest(&case, stopped)?.remove(0);
        let held = Held::new(self, stopped)?;
        let u = &held.unknowns;
        let mut assembly = Assembly::new(u);
        let mut strain = 0.0f64;
        for (n, state) in rest.shells.iter().enumerate() {
            let shell = &self.shells[n];
            let c = &held.layers.stiffness[shell.layers];
            let element = self.element(n, &held.layers)?;
            let off = self.layers[shell.layers]
                .free_forces()
                .map(|f| f * rest.free);
            let forces: Vec<[f64; 3]> = state
                .stations
                .iter()
                .map(|s| {
                    let own = s.strains[..3].iter().map(|e| e.abs());
                    strain = own.fold(strain, kangal_field::larger);
                    let own = c.forces(&s.strains);
                    [0, 1, 2].map(|i| own[i] - off[i])
                })
                .collect();
            assembly.add(&of_shell(u, shell.corners())?, &element.tension(&forces));
        }
        for (n, forces) in rest.beams.iter().enumerate() {
            let (straight, bar) = self.straight(n)?;
            for t in [0.0, 0.5, 1.0] {
                let own = forces.on_outline(&bar.section, t);
                let own = own.iter().map(|s| s.abs() / bar.young);
                strain = own.fold(strain, kangal_field::larger);
                let around = forces.torque_stress(&bar.section, t);
                strain = kangal_field::larger(strain, around / bar.young);
            }
            // What is inside pushes along with it.
            let mut both = *forces;
            both.tension -= bar.inner;
            strain = kangal_field::larger(strain, bar.inner.abs() / (bar.young * bar.section.area));
            assembly.add(&u.of_beam(n)?, &straight.tension(bar, &both));
        }
        for (body, solid) in self.solids.iter().enumerate() {
            let bad = |_| ShellError::BadSolid(body);
            let place = |node: u32| Place::Solid {
                body: body as u32,
                node,
            };
            let mut state = Prestress {
                free_strain: rest.free * solid.free,
                ..Prestress::default()
            };
            for node in 0..solid.mesh.nodes.len() as u32 {
                let own = u.first(place(node))?;
                state.displacement.extend(&rest.values()[own..own + 3]);
            }
            strain = strain.max(largest_strain(&solid.mesh, &state).map_err(bad)?);
            let all = element_geometrics(&solid.mesh, &solid.material, &state).map_err(bad)?;
            for ((e, _, conn), own) in solid.mesh.elements().zip(all) {
                poll(e, stopped)?;
                let nodes = conn.iter().map(|n| place(*n));
                let k = each_way(&own.map_err(bad)?, conn.len());
                assembly.add(&unknowns_of(u, nodes)?, &k);
            }
        }
        let tension = assembly.finish();
        let mut out = Buckled {
            rest,
            modes: Vec::new(),
            beyond: 1.0 / strain,
            complete: true,
            keeps: false,
        };
        if strain == 0.0 {
            return Ok(out);
        }
        let turning = turning(self, u, loads, on_solids)?;
        let mut pressed = Pressed {
            held: &held,
            tension: &tension,
            turning: turning.as_ref().map(|t| &t[0]),
        };
        let wanted = Wanted {
            positive: count,
            negative: 0,
            ignored: strain,
        };
        let mut found = ends(&pressed, wanted, stopped)?;
        if turning.as_ref().is_some_and(has_other_half) {
            let own = pressed.turning.take();
            let kept = ends(&pressed, wanted, stopped)?;
            // The largest is that of the lowest factor.
            let first =
                |f: &Ends| (f.pairs.iter().map(|p| p.theta)).fold(0.0, kangal_field::larger);
            // None at all with kept directions, as where a pressure pulls: only shapes
            // that are in balance with the other half too are shapes of the model.
            let all = found.pairs.len();
            if let (true, Some(t)) = (first(&kept) == 0.0, &turning) {
                (found.pairs).retain(|p| left_out(&held.matrix, &t[1], p) <= FALSE_SHAPE);
                found.complete &= found.pairs.len() == all;
            }
            out.keeps = first(&kept) > first(&found) || (all > 0 && found.pairs.is_empty());
            match out.keeps {
                true => found = kept,
                false => pressed.turning = own,
            }
        }
        out.complete = found.complete;
        out.modes = found
            .pairs
            .iter()
            .map(|pair| {
                let (mut a, mut g) = (vec![0.0; u.free], vec![0.0; u.free]);
                pressed.metric(&pair.vector, &mut a);
                pressed.load(&pair.vector, &mut g);
                a.iter_mut().for_each(|a| *a *= pair.theta);
                let mut shape = u.spread(&pair.vector, false);
                let (points, nodes) = shape[..u.of_places()].split_at(u.of_points());
                let largest = (points.chunks_exact(6))
                    .chain(nodes.chunks_exact(3))
                    .map(|p| DVec3::from_slice(&p[..3]).length())
                    .fold(f64::MIN_POSITIVE, f64::max);
                shape.iter_mut().for_each(|x| *x /= largest);
                BucklingMode {
                    factor: 1.0 / pair.theta,
                    shape,
                    remainder: off(&a, &g),
                }
            })
            .collect();
        Ok(out)
    }
}

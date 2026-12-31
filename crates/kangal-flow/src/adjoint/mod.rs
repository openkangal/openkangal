// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a result of a settled flow changes when its walls move, for every place of the walls
//! at once, by one more solution: the discrete adjoint of the balances the flow was
//! computed with (docs/design/adjoint.md).
//!
//! 1. [`Movable::build`] makes the cells and remembers where they came from.
//! 2. [`Movable::change`] settles the flow, solves the transposed equations (`rounds.rs`),
//!    and brings the answer back over the shape of the cells (`shape.rs`) and their
//!    distances to the wall (`grid/moving.rs`) to the walls.
//! 3. [`Movable::weighed`] tells as well which cells the result cares for (`halves.rs`).

mod back;
mod eddies;
mod goal;
mod halves;
mod rest;
mod rounds;
mod settled;
mod shape;
mod tape;
mod turning;
mod warm;
mod warm_goal;
mod warm_shape;

pub use goal::Goal;
pub use halves::Weighed;

use crate::grid::{build_followed, ByMesh, Followed};
use crate::heat::Warm;
use crate::solve::{check, Meets, Solver, STRAIGHT, STRAIGHT_TURBULENT};
use crate::{
    Case, Changes, Condition, Corrections, Fineness, Flow, FlowError, Heat, Mesh, Motion, Opening,
    Options, Place, Region, Room, Rule, Turbulence, Walls, Watch,
};
use glam::DVec3;
use settled::Settled;
use warm::Warmth;

/// The flow has to stand still better than for its own sake.
const TOLERANCE: f64 = 1e-6;
/// The transposed equations count as solved below this part of their start.
const SOLVED: f64 = 1e-3;
/// The equations of the turbulence have to balance to this part of what dies away.
const CALM: f64 = 1e-3;

/// The cells of a region whose walls can be thought to move.
pub struct Movable {
    pub region: Region,
    openings: Vec<Opening>,
    followed: Followed,
}

/// How a result changes with the walls.
#[derive(Clone, Debug)]
pub struct Change {
    /// The result as it is.
    pub value: f64,
    /// By piece of the boundary of the mesh: how much the result changes for each metre that
    /// piece moves out of the material, in the unit of the result. Zero where it is no wall.
    pub by_piece: Vec<f64>,
    /// Walls it cannot be told for, since they let the fluid slip.
    pub held: Vec<Place>,
    /// The flow it was computed for.
    pub flow: Flow,
    /// What was left of the transposed equations, as a part of the start.
    pub left: f64,
}

impl Movable {
    /// As [`crate::build`].
    pub fn build(
        walls: &dyn Walls,
        room: &Room,
        fine: &Fineness,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Movable, FlowError> {
        let openings = match room {
            Room::Inside(openings) | Room::Box { openings, .. } => openings.clone(),
            Room::Around(_) => return Err(FlowError::Untold("in a part of a ring")),
        };
        if fine.layers.is_some() {
            return Err(FlowError::Untold("with flat cells along the walls"));
        }
        let (region, followed) = build_followed(walls, room, fine, stopped)?;
        Ok(Movable {
            region,
            openings,
            followed,
        })
    }

    /// `walls`: those the cells were made with.
    pub fn change(
        &self,
        walls: &dyn Walls,
        case: &Case,
        options: &Options,
        goal: &Goal,
        watch: &mut Watch,
    ) -> Result<Change, FlowError> {
        let (change, _) = self.looked_at((walls, None), case, options, goal, watch)?;
        Ok(change)
    }

    /// The same, and what each cell counts for in the result. `halved`: of
    /// [`Movable::halved`]. Only of a laminar flow, for a result that is not one of its heat.
    pub fn weighed(
        &self,
        (walls, halved): (&dyn Walls, &Mesh),
        case: &Case,
        options: &Options,
        goal: &Goal,
        watch: &mut Watch,
    ) -> Result<(Change, Weighed), FlowError> {
        if case.turbulence != Turbulence::Laminar || goal.asks_heat().is_some() {
            return Err(FlowError::Untold(
                "with the cells it cares for, but for a laminar flow and not for its heat",
            ));
        }
        let (change, weighed) =
            self.looked_at((walls, Some(halved)), case, options, goal, watch)?;
        let weighed = weighed.ok_or(FlowError::BadInput("the halved cells"))?;
        Ok((change, weighed))
    }

    fn looked_at(
        &self,
        (walls, halved): (&dyn Walls, Option<&Mesh>),
        case: &Case,
        options: &Options,
        goal: &Goal,
        watch: &mut Watch,
    ) -> Result<(Change, Option<Weighed>), FlowError> {
        if options.time.is_some() {
            return Err(FlowError::Untold("for a flow over time"));
        }
        let stirred = match case.turbulence {
            Turbulence::Laminar => false,
            Turbulence::Sst | Turbulence::Tunable(_) => true,
            Turbulence::Quick | Turbulence::Stresses | Turbulence::Followed(_) => {
                return Err(FlowError::Untold(
                    "with these equations of the turbulence: only with those for k and omega",
                ))
            }
        };
        if stirred && case.corrections != Corrections::default() {
            return Err(FlowError::Untold(
                "with corrections of the turbulence for bends, corners or warm layers",
            ));
        }
        if matches!(case.heat, Heat::Rising { .. }) {
            return Err(FlowError::Untold("for a fluid that rises where it is warm"));
        }
        if !case.rotors.is_empty() {
            return Err(FlowError::Untold("where discs of blades turn"));
        }
        if case.burning.is_some() {
            return Err(FlowError::Untold("for a gas that burns"));
        }
        if case.changes != Changes::default() || !case.others.is_empty() {
            return Err(FlowError::Untold(
                "for a fluid that changes with its temperature or shear, or for several fluids",
            ));
        }
        let warms = goal.asks_heat().is_some();
        if warms && case.heat == Heat::None {
            return Err(FlowError::BadInput("the heat of a flow without it"));
        }
        if warms && case.shine.is_some() {
            return Err(FlowError::Untold(
                "for heat where walls shine at each other",
            ));
        }
        if case.fed.is_some() {
            return Err(FlowError::Untold(
                "where the flow feels what flies through it",
            ));
        }
        if warms && case.rubs_warm {
            return Err(FlowError::Untold("for the heat that friction makes"));
        }
        if case.gases.as_ref().is_some_and(|g| g.weighs.is_some()) {
            return Err(FlowError::Untold("for gases whose weight moves the flow"));
        }
        if (case.zones.iter()).any(|z| matches!(z.rule, Rule::FanCurve(_))) {
            return Err(FlowError::Untold("for a fan that follows its curve"));
        }
        // Told by three quarters only on a ball that turns, against the same ball a little larger
        // (`the_moment_on_a_ball_that_turns_grows_with_its_size`).
        let turns = |c: &Condition| matches!(c, Condition::Wall(w) if matches!(w.motion, Motion::Turning(_)));
        if case.conditions.iter().any(|(_, c)| turns(c)) {
            return Err(FlowError::Untold("where a wall turns"));
        }
        let told = |c: &Condition| {
            matches!(c, Condition::Grille { loss, .. } if *loss != 0.0)
                || matches!(c, Condition::MeanPressure(..))
        };
        if case.conditions.iter().any(|(_, c)| told(c)) {
            return Err(FlowError::Untold(
                "where an end has a grille or a pressure that holds on average only",
            ));
        }
        let mesh = &self.region.mesh;
        // What is only carried does not move the flow.
        let mut case = case.clone();
        if !warms {
            case.heat = Heat::None;
        } else if mesh.fluid < mesh.cells() {
            return Err(FlowError::Untold("for heat that runs through the bodies"));
        }
        case.shine = None;
        case.rubs_warm = false;
        case.substance = None;
        case.gases = None;
        case.age = false;
        let options = Options {
            tolerance: options.tolerance.min(TOLERANCE),
            ..options.clone()
        };
        check(mesh, &case, &options)?;
        let straight = match (options.first_order, stirred) {
            (true, _) => None,
            (false, true) => Some(STRAIGHT_TURBULENT),
            (false, false) => Some(STRAIGHT),
        };
        let mut solver = Solver::new(mesh, &case, options)?;
        solver.steady(watch)?;
        if stirred && solver.converged && !solver.stand_still(watch)? {
            return Err(FlowError::Untold(
                "for this flow: it has settled but its turbulence goes on changing",
            ));
        }
        if warms && !solver.warm_again(watch)? {
            return Err(FlowError::Untold(
                "for this flow: it has settled but the heat it carries has not",
            ));
        }
        let flow = solver.outcome();
        if !flow.converged {
            return Err(FlowError::Untold(
                "for a flow that has not settled: more rounds or smaller cells may help, unless \
                 it swings by itself",
            ));
        }
        let walls_rub: Vec<bool> = solver.edges.meets.iter().map(|m| m.is_wall()).collect();
        let stirs =
            (solver.stirred.as_ref()).and_then(|t| t.model.followed(&solver.cells, &walls_rub));
        if stirred != stirs.is_some() {
            return Err(FlowError::Untold("with these equations of the turbulence"));
        }
        let mut of = Settled::new(
            (&solver.cells, &solver.edges, &solver.zones, &solver.slopes),
            case.fluid,
            straight,
            solver.state.clone(),
            case.drive,
            solver.rises.clone(),
            stirs,
        );
        of.goes = turning::goes(&case, &solver.cells);
        if (of.eddies.as_ref()).is_some_and(|e| e.off(&of).is_nan() || e.off(&of) > CALM) {
            return Err(FlowError::Untold(
                "for this flow: the equations of its turbulence do not balance",
            ));
        }
        let mut found = flow.walls.iter().map(|w| w.shear);
        let shear: Vec<DVec3> = (of.edges.meets.iter())
            .map(|m| match m {
                Meets::Wall(_) | Meets::Slip => found.next().unwrap_or_default(),
                _ => DVec3::ZERO,
            })
            .collect();
        let warm = match (warms, &solver.heat) {
            (true, Some(h)) => {
                let mut made = vec![0.0; of.cells.count()];
                of.zones.heat(of.cells, &mut made);
                let brings = of.edges.entering.iter().map(|e| e.temperature).collect();
                let known = (h.temperature().to_vec(), h.at().to_vec());
                let warm = Warmth::new(&of, &case.fluid, known, h.edges().to_vec(), brings, made);
                if !warm.balances(&of) {
                    return Err(FlowError::Untold(
                        "for this flow: the heat it carries does not balance",
                    ));
                }
                Some(warm)
            }
            _ => None,
        };
        let mut aim = goal.aim(&of, &shear, warm.as_ref())?;
        let mut of_heat = None;
        if let (Some(warm), Some(seeds)) = (&warm, &aim.warm) {
            let (z, left) = warm.weights(&of, seeds, watch)?;
            if left.is_nan() || left > SOLVED {
                return Err(FlowError::Untold(
                    "for this flow: the equations behind its heat did not settle",
                ));
            }
            let back = warm.back(&of, &z, Some(seeds));
            warm.into_flow(&of, &z, &back, &mut aim.seeds);
            of_heat = Some((warm, z, back, seeds));
        }
        let (weights, left) = rounds::weights(&of, &aim.seeds, watch)?;
        if left.is_nan() || left > SOLVED {
            return Err(FlowError::Untold(
                "for this flow: the equations behind it did not settle",
            ));
        }
        let weighed = match halved {
            Some(new) => {
                let own = (&aim.seeds, &weights);
                Some(halves::weigh(
                    &of,
                    own,
                    (mesh, new),
                    walls,
                    &case,
                    goal,
                    watch,
                )?)
            }
            None => None,
        };
        let volume: Vec<bool> = (mesh.bounds.iter())
            .map(|b| matches!(case.condition(b.place), Some(Condition::VolumeFlow(..))))
            .collect();
        let (_, mid) = of.back(&weights, Some(&aim.seeds));
        let mut shape = of.by_shape(&weights, &aim.seeds, &aim.given, &mid, &volume);
        if let Some((warm, z, back, seeds)) = &of_heat {
            warm.by_shape(&of, z, (back, *seeds), &mut shape);
        }
        let of_heat = of_heat.as_ref().map(|(w, z, back, _)| (*w, &z[..], back));
        of.swept_ways(&weights, of_heat, &mut shape);
        let pieces = shape.bounds.iter_mut().zip(&aim.by_area);
        pieces.for_each(|(by, own)| by[0] += *own);
        let places = shape.places.iter_mut().zip(&aim.by_place);
        places.for_each(|(by, own)| *by += *own);
        let volumes = shape.volume.iter_mut().zip(&aim.by_volume);
        volumes.for_each(|(by, own)| *by += *own);
        let by = ByMesh {
            volume: &shape.volume,
            faces: &shape.faces,
            bounds: &shape.bounds,
            centre: &shape.centre,
            places: &shape.places,
        };
        let by_piece = (self.followed)
            .by_walls(walls, &self.openings, mesh, &by, watch.stopped)
            .ok_or(FlowError::Stopped)?;
        let mut out = Change {
            value: aim.value,
            by_piece,
            held: Vec::new(),
            flow,
            left,
        };
        out.hold(&of);
        Ok((out, weighed))
    }
}

impl Change {
    /// Leaves out walls without friction.
    fn hold(&mut self, of: &Settled) {
        for (b, m) in of.cells.bounds.iter().zip(&of.edges.meets) {
            let slips = matches!(m, Meets::Slip) && matches!(b.place, Place::Wall(_));
            if slips && !self.held.contains(&b.place) {
                self.held.push(b.place);
            }
        }
        for (b, v) in of.cells.bounds.iter().zip(&mut self.by_piece) {
            if self.held.contains(&b.place) {
                *v = 0.0;
            }
        }
    }
}

#[cfg(test)]
#[path = "../adjoint_tests.rs"]
mod tests;

#[cfg(test)]
#[path = "../adjoint_moved_tests.rs"]
mod moved_tests;

#[cfg(test)]
#[path = "../adjoint_eddies_tests.rs"]
mod eddies_tests;

// SPDX-License-Identifier: AGPL-3.0-or-later
//! The state in which the flow and the bodies it bends both stand still.
//!
//! In turns: the flow around the walls as they stand, its push on the bodies, the
//! displacement they take under it, and out of all turns so far the next place of the walls
//! ([`Agreement`]).

use super::touch::{turned, Touch};
use super::{apart, held_back, longest, Against, FlowStructure, CELLS_A_ROUND};
use crate::flow::moved::MovedRoom;
use crate::flow::{FlowOutcome, PER_MM};
use crate::structure::{compute_structure_on, Load, PointForce, StructureResult};
use crate::{AnalysisError, Stage, Watch};
use glam::DVec3;
use kangal_flow::Agreement;
use std::sync::Arc;

/// Both stand still when no place of the walls moves by more than this part of the largest
/// displacement,
const STILL: f64 = 1e-3;
/// or than this part of a cell at the walls: the flow does not see it.
const UNSEEN: f64 = 1e-3;
/// The part of the first answer that is taken.
const FIRST: f64 = 0.7;

/// One round.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Round {
    /// The largest displacement the push of the flow asks for, mm.
    pub displacement: f64,
    /// By how much it differs at most from where the walls stood in that flow, mm.
    pub left: f64,
    /// On all walls, N.
    pub force: DVec3,
}

/// Flow and bodies at rest with each other.
pub struct Bent {
    pub structure: StructureResult,
    /// Around the bent bodies.
    pub flow: FlowOutcome,
    pub stiff: Against,
    pub bends: Against,
    pub rounds: Vec<Round>,
    pub settled: bool,
    /// The largest displacement if the flow did not notice that the bodies bend, mm.
    pub one_way: f64,
    /// At the nodes of the bodies, Pa.
    pub pressure: Vec<f64>,
    pub shear: Vec<DVec3>,
    /// The push of the flow on the walls and what of it arrived at the bodies, N.
    pub pushed: [DVec3; 2],
    /// The largest angle by which the skin turns, rad, and its mean stretch if its edges
    /// were held.
    pub turned: [f64; 2],
    pub notes: Vec<String>,
}

fn displacements(r: &StructureResult) -> Vec<f64> {
    let u = r.field.displacement.iter();
    u.flat_map(DVec3::to_array).collect()
}

/// Finds it. [`Stage::Solve`] comes with each round.
pub fn steady(case: &FlowStructure, watch: &mut Watch) -> Result<Bent, AnalysisError> {
    case.check()?;
    let touch = Touch::new(&case.meshed)?;
    let mut room = MovedRoom::new(&case.flow, watch)?;
    room.bend(&|_, _| DVec3::ZERO, watch)?;
    if !(watch.stage)(Stage::Solve) {
        return Err(AnalysisError::Stopped);
    }
    let mut flow = room.steady(None, watch)?;
    let stiff = {
        let out = room.outcome(&flow);
        Against::of(&out, room.passes(&flow))
    };
    let cell = room.cell() / PER_MM;
    let mut agree = Agreement::new(FIRST);
    let mut x = vec![0.0; 3 * touch.skin.len()];
    let mut rounds: Vec<Round> = Vec::new();
    let mut settled;
    let mut one_way = 0.0;
    let structure = loop {
        let pieces = touch.pieces(&room, &x);
        let push = touch.push(&pieces, &flow)?;
        let r = bent_by(case, &touch, &push, watch)?;
        let wants = touch.on_skin(&displacements(&r));
        let round = Round {
            displacement: longest(&wants),
            left: apart(&wants, &x),
            force: flow.force(|p| room.whose(p).is_some(), DVec3::ZERO).total(),
        };
        rounds.push(round);
        if rounds.len() == 1 {
            one_way = round.displacement;
        }
        settled = round.left <= (STILL * round.displacement).max(UNSEEN * cell);
        if settled || rounds.len() >= case.rounds {
            break r;
        }
        let mut next = agree.next(&x, &wants);
        held_back(&x, &mut next, CELLS_A_ROUND * cell);
        x = next;
        let before = room.mesh.clone();
        room.bend(&|body, p| touch.at(body, p, &x), watch)
            .map_err(|e| shut(e, longest(&x)))?;
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        let from = flow.as_start_on(&before, &room.mesh);
        flow = room.steady(Some(from), watch)?;
    };
    let out = room.outcome(&flow);
    let arrived = |of: &[f64]| -> DVec3 { of.chunks_exact(3).map(DVec3::from_slice).sum() };
    let pieces = touch.pieces(&room, &x);
    let last = touch.push(&pieces, &flow)?;
    let (pressure, shear) = touch.on_nodes(&pieces, &flow);
    let field = &structure.field;
    Ok(Bent {
        pressure,
        shear,
        bends: Against::of(&out, room.passes(&flow)),
        pushed: [
            rounds.last().map_or(DVec3::ZERO, |r| r.force),
            arrived(&last),
        ],
        turned: turned(&field.nodes, &field.skin, &field.displacement),
        notes: structure.notes.clone(),
        flow: out,
        structure,
        stiff,
        rounds,
        settled,
        one_way,
    })
}

/// The bodies under their loads and `push` on their nodes.
fn bent_by(
    case: &FlowStructure,
    touch: &Touch,
    push: &[f64],
    watch: &mut Watch,
) -> Result<StructureResult, AnalysisError> {
    let mut loads = case.loads.clone();
    let mut first = 0;
    for (body, m) in case.meshed.iter().enumerate() {
        let own = first..first + m.nodes();
        first = own.end;
        let forces: Vec<PointForce> = own
            .map(|n| PointForce {
                at: touch.places()[n],
                force: DVec3::from_slice(&push[3 * n..]),
            })
            .filter(|f| f.force != DVec3::ZERO)
            .collect();
        if !forces.is_empty() {
            loads.push(Load::Points {
                body,
                forces: Arc::new(forces),
            });
        }
    }
    // Its stages are no rounds of ours.
    let mut inner = Watch {
        stage: &mut |_| true,
        stopped: watch.stopped,
    };
    compute_structure_on(case.structure, &case.meshed, &loads, &mut inner)
}

/// A room that cannot be made any more after the walls have moved so far, in words.
pub(super) fn shut(e: AnalysisError, moved: f64) -> AnalysisError {
    match e {
        AnalysisError::Condition(why) => AnalysisError::Condition(format!(
            "with walls that have moved by {moved:.3} mm there is no room for the flow any more: \
             {why}. The part is too soft for this flow, or an opening needs cells that follow its \
             rim more closely"
        )),
        e => e,
    }
}

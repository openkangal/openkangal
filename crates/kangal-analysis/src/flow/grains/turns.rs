// SPDX-License-Identifier: AGPL-3.0-or-later
//! The flow and what flies in it by turns: the grains cross the flow, the flow is computed
//! again with what they give it, until neither changes (C. T. Crowe, M. P. Sharma, D. E. Stock
//! 1977).

use super::pass::{nozzles, pass};
use crate::flow::compute::FlowRoom;
use crate::{AnalysisError, Watch};
use kangal_field::WallState;
use kangal_flow::spray::{Crowd, Fed};
use kangal_flow::Flow;

/// Turns at most; it stands when what the cells are fed with changes by less than this part.
const TURNS: usize = 20;
const STANDS: f64 = 0.01;
/// The part of what is new that is taken: all of it rings from about 0.3 kg for each kg on.
const EASE: f64 = 0.5;

/// Refuses nozzles that stand nowhere, before a long computation.
pub(in crate::flow) fn ready(of: &FlowRoom) -> Result<(), AnalysisError> {
    match &of.case.grains {
        Some(g) => nozzles(of, g).map(|_| ()),
        None => Ok(()),
    }
}

/// The flow that feels its grains, from the one that does not, and how it came about.
pub(in crate::flow) fn felt(
    of: &FlowRoom,
    walls: Option<&WallState>,
    mut flow: Flow,
    watch: &mut Watch,
) -> Result<(Flow, Option<String>), AnalysisError> {
    let pushes = |g: &&super::Grains| g.does().pushes;
    let Some(grains) = of.case.grains.as_ref().filter(pushes) else {
        return Ok((flow, None));
    };
    let (mut fed, mut crowd) = (Fed::default(), Crowd::default());
    let mut change = f64::INFINITY;
    let mut turns = 0;
    while turns < TURNS {
        let (spray, _) = pass(of, &flow, grains, &crowd);
        crowd = spray.crowd;
        change = fed.eased(&spray.fed, EASE);
        if change < STANDS {
            break;
        }
        if (watch.stopped)() {
            return Err(AnalysisError::Stopped);
        }
        let from = Some(flow.as_start());
        flow = of.solve_fed(walls, from, fed_for(of, &fed), watch)?;
        turns += 1;
    }
    let ended = match change < STANDS {
        true => format!(
            "The flow feels its grains: both were computed {turns} times by turns, until what \
             they give it stood within {} %",
            100.0 * STANDS
        ),
        false => format!(
            "The flow feels its grains, but what they give it still changed by {:.1} % of its \
             largest value after {turns} turns: take the numbers as rough, and follow more grains",
            100.0 * change
        ),
    };
    Ok((flow, Some(ended)))
}

/// What the case has equations for.
fn fed_for(of: &FlowRoom, all: &Fed) -> Fed {
    Fed {
        force: all.force.clone(),
        heat: match of.is_warm() {
            true => all.heat.clone(),
            false => Vec::new(),
        },
        vapour: match of.case.carries() {
            Some(_) => all.vapour.clone(),
            None => Vec::new(),
        },
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Networks of pipes, tanks and machines (docs/design/network.md). The size
//! of those over time is the error a step may make, as a part; their
//! elements are the steps, their nodes those of the network. A settled one
//! has nothing to refine and is computed once.

mod bottle;
mod cooler;
mod swinging_water;
mod three_tanks;

use crate::{Method, Problem, Run, Status, VerifyError};
use kangal_network::{run, How, Liquid, Network, Outcome, Start, Substance};

/// K.
const WARM: f64 = 293.15;

pub fn problems() -> Vec<Problem> {
    vec![
        three_tanks::problem(),
        cooler::problem(),
        bottle::problem(),
        swinging_water::problem(),
    ]
}

fn water() -> Network {
    Network::new(Substance::Liquid(Liquid::WATER))
}

fn once(solve: fn(f64) -> Result<Run, VerifyError>) -> Status {
    Status::Solved(Method {
        sizes: &[1e-8],
        judged_from: 0,
        solve,
    })
}

fn in_time(solve: fn(f64) -> Result<Run, VerifyError>) -> Status {
    Status::Solved(Method {
        sizes: &[1e-3, 1e-5],
        judged_from: 0,
        solve,
    })
}

fn compute(net: &Network, asked: &kangal_network::Run) -> Result<Outcome, VerifyError> {
    run(net, asked, &mut |_| true).map_err(|e| VerifyError::Engine(e.to_string()))
}

fn settle(net: &Network) -> Result<Outcome, VerifyError> {
    compute(net, &kangal_network::Run::default())
}

/// From rest to `time`, of which the end is kept.
fn follow(net: &Network, time: f64, size: f64) -> Result<Outcome, VerifyError> {
    let asked = kangal_network::Run {
        how: How::OverTime(Start::AsGiven),
        time,
        kept: 1,
        error: size,
    };
    compute(net, &asked)
}

fn measured(net: &Network, out: &Outcome, values: Vec<f64>) -> Run {
    Run {
        elements: out.steps,
        nodes: net.nodes.len(),
        values,
    }
}

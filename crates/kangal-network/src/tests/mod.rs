// SPDX-License-Identifier: AGPL-3.0-or-later
//! Networks with answers known by hand, from water pipes, ventilation,
//! cooling, hydraulics and machines on a shaft.

mod boiling;
mod gas;
mod liquid;
mod machines;
mod mixtures;
mod oil;
mod warmth;

use crate::outcome::Warning;
use crate::*;

const WARM: f64 = 293.15;

fn settled(net: &Network) -> Moment {
    let out = run(net, &Run::default(), &mut |_| true).unwrap_or_else(|e| panic!("{e}"));
    out.moments[0].clone()
}

fn over(net: &Network, time: f64, kept: usize, start: Start) -> Outcome {
    within(net, time, kept, start, 1e-4)
}

/// `error`: that of one step, of the whole value; those of all steps add up.
fn within(net: &Network, time: f64, kept: usize, start: Start, error: f64) -> Outcome {
    let asked = Run {
        how: How::OverTime(start),
        time,
        kept,
        error,
    };
    let out = run(net, &asked, &mut |_| true).unwrap_or_else(|e| panic!("{e}"));
    println!("{} steps", out.steps);
    out
}

fn near(found: f64, known: f64, part: f64) {
    let off = (found - known).abs();
    assert!(off <= part * known.abs(), "{found} instead of {known}");
}

/// Mass and energy go nowhere: what comes in at open ends leaves at others.
fn balanced(m: &Moment) {
    let comes: f64 = m.nodes.iter().map(|n| n.outside).sum::<f64>()
        + m.links.iter().map(|l| l.added).sum::<f64>();
    let most = m.links.iter().map(|l| l.mass.abs()).fold(1e-9, f64::max);
    assert!(comes.abs() < 1e-5 * most, "{comes} of {most}");
}

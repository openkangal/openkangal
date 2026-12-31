// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a reader must know of a gas that is pressed together: how far it is from a thin one,
//! how good its law is, and whether it would rather be a liquid (docs/design/flow-gas.md).

use super::compute::FlowRoom;
use super::{KELVIN, PER_MM};
use kangal_burn::{carbon_dioxide_density, Cubic, AIR, CARBON_DIOXIDE};
use kangal_flow::{Flow, Gas};

/// A thin gas is off by no more than this where its law is trusted.
const THIN: f64 = 0.02;

/// Pressure times volume over that of a thin gas.
fn thinness(gas: &Gas, p: f64, t: f64) -> f64 {
    p / (gas.density_at(p, t) * gas.gas_constant * t)
}

pub(super) fn remarks(of: &FlowRoom, flow: &Flow) -> Vec<String> {
    let mut out = Vec::new();
    let Some(fast) = &of.case.gas else {
        return out;
    };
    let gas = fast.gas;
    let cells = of.region.mesh.fluid.min(flow.pressure.len());
    let state = |i: usize| (flow.pressure[i] + fast.around, flow.temperature[i] + KELVIN);
    let farthest = |gas: &Gas| {
        let off = (0..cells).map(|i| {
            let (p, t) = state(i);
            (i, (thinness(gas, p, t) - 1.0).abs())
        });
        off.filter(|v| v.1.is_finite())
            .fold((0, 0.0), |m, v| if v.1 > m.1 { v } else { m })
    };
    if gas.dense.is_none() {
        // Of air the point is known by which a dense gas is told.
        let [t, p, w] = AIR;
        let mut own = gas;
        own.dense = Cubic::new(gas.gas_constant, t, p, w);
        if gas == Gas::AIR && farthest(&own).1 > THIN {
            out.push(format!(
                "Air this dense or cold is off by up to {:.0} % of the law of a thin gas: choose Under \
                 pressure as Law of the gas",
                100.0 * farthest(&own).1
            ));
        }
        return out;
    }
    let (at, most) = farthest(&gas);
    let (p, t) = state(at);
    let mut told = format!(
        "By the law of a thin gas its density would be off by up to {:.1} %",
        100.0 * most
    );
    let is_carbon = {
        let [t, p, w, _] = CARBON_DIOXIDE;
        gas.dense == Cubic::new(gas.gas_constant, t, p, w)
    };
    let own = gas.density_at(p, t);
    let true_one = is_carbon
        .then(|| carbon_dioxide_density(t, p, own))
        .flatten();
    told.push_str(&match true_one {
        Some(d) => format!(
            ". There the law used is itself {:.1} % off what was measured of carbon dioxide",
            100.0 * (own / d - 1.0).abs()
        ),
        None => {
            "; the law used is itself good to some 1 to 3 %, and worse beside the critical point \
                 and near boiling"
                .to_owned()
        }
    });
    out.push(told);
    let wet: Vec<usize> = (0..cells)
        .filter(|i| {
            let (p, t) = state(*i);
            gas.condenses(p, t)
        })
        .collect();
    if let Some(first) = wet.first() {
        let volume = &of.region.mesh.volume;
        let all: f64 = volume[..cells].iter().sum();
        let own: f64 = wet.iter().map(|i| volume[*i]).sum();
        let at = of.region.mesh.centre[*first] / PER_MM;
        out.push(format!(
            "In {:.1} % of the room, such as near ({:.1}, {:.1}, {:.1}) mm, the gas would turn to \
             liquid. It is computed as one that stays a gas, as it does for a short while only: \
             behind that place the result is a guess",
            100.0 * own / all,
            at.x,
            at.y,
            at.z
        ));
    }
    out.push(
        "Its viscosity and what it conducts are those typed, and do not grow with the pressure"
            .into(),
    );
    out
}

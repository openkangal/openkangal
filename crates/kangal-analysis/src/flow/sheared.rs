// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is to be known of a liquid whose viscosity follows its shear: how fast it is sheared
//! where that counts, how much of it stands, and what its loss would warm it by.

use super::compute::FlowRoom;
use kangal_flow::{Flow, WallValue};

/// Pa: melts and pastes are known to slip along walls from about here on.
const SLIPS: f64 = 1e5;
/// K: less warming than this is not worth a word.
const WARMS: f64 = 2.0;

pub(super) fn remarks(of: &FlowRoom, flow: &Flow) -> Vec<String> {
    let Some(law) = of.case.matter.changes.shear else {
        return Vec::new();
    };
    let mut out = Vec::new();
    let Some(most) = hardest(&flow.walls) else {
        return out;
    };
    let follows = of.case.matter.changes.warmth.is_some();
    if !follows {
        let rate = law.rate_under(most);
        out.push(format!(
            "The liquid is sheared by up to {} 1/s at its walls and is {} Pa·s thick there: the \
             numbers of its viscosity should come from measurements that go as far",
            short(rate),
            short(law.viscosity(rate))
        ));
    }
    if most > SLIPS {
        out.push(format!(
            "It rubs its walls with up to {} MPa. Melts and pastes begin to slip along walls from \
             about 0.1 MPa on, which is not counted: the true loss is lower then",
            short(1e-6 * most)
        ));
    }
    let pressures = || flow.openings.iter().map(|o| o.total_pressure);
    let (low, high) = pressures().fold((f64::INFINITY, f64::NEG_INFINITY), |(l, h), p| {
        (l.min(p), h.max(p))
    });
    let fluid = &of.case.fluid;
    let warms = (high - low) / (fluid.density * fluid.heat_capacity);
    let counted = of.case.matter.rubs_warm;
    if !counted && warms.is_finite() && warms > WARMS {
        out.push(format!(
            "What the flow loses warms the liquid by about {} K, which is not counted: with heat \
             and \"Its friction warms it\" it is",
            short(warms)
        ));
    }
    out
}

/// The strongest pull along a wall that a hundredth of the walls has, Pa: a corner of a
/// single cell says nothing.
fn hardest(walls: &[WallValue]) -> Option<f64> {
    let mut all: Vec<(f64, f64)> = (walls.iter())
        .map(|w| (w.shear.length(), w.area.length()))
        .filter(|w| w.0.is_finite())
        .collect();
    all.sort_by(|a, b| b.0.total_cmp(&a.0));
    let whole: f64 = all.iter().map(|w| w.1).sum();
    let mut passed = 0.0;
    let found = all.iter().find(|w| {
        passed += w.1;
        passed >= 0.01 * whole
    });
    found.map(|w| w.0).filter(|s| *s > 0.0)
}

/// Two or three digits.
fn short(v: f64) -> String {
    if !(v > 0.0 && v.is_finite()) {
        return "0".to_owned();
    }
    let digits = (2 - v.log10().floor() as i32).max(0) as usize;
    let step = 10f64.powi(v.log10().floor() as i32 - 2);
    format!("{:.digits$}", (v / step).round() * step)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn numbers_are_told_short() {
        assert_eq!(short(1234.0), "1230");
        assert_eq!(short(0.01234), "0.0123");
        assert_eq!(short(f64::NAN), "0");
    }
}

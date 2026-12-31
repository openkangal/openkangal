// SPDX-License-Identifier: AGPL-3.0-or-later
//! A tube cut to its length and bent on a machine
//! (docs/design/manufacturability.md, "Tube").

use super::{Blank, Charge, Estimate, Item};
use crate::shop::{Limit, Shop};
use crate::tube::Tube;

/// Two cuts, every bend, and setting up once a batch.
pub fn tube(shop: &Shop, tube: &Tube, density: f64) -> Estimate {
    let mut out = Estimate::new(shop);
    let get = |l: Limit| shop.get(l);
    let length = tube.length() + get(Limit::TubeWaste);
    let blank = Blank {
        size: [length, tube.diameter, tube.diameter],
        ..Blank::loose(tube.section() * length * 1e-9 * density)
    };
    let charge = Charge::Stuff(blank, Limit::TubePrice);
    out.add(Item::Material, charge, &[Limit::TubeWaste]);
    let rate = Limit::TubeRate;
    let minutes = 2.0 * get(Limit::TubeCut) / 60.0;
    out.timed(
        Item::Cutting,
        minutes,
        Charge::Each(rate),
        &[Limit::TubeCut],
    );
    let rows = tube.table().rows;
    if !rows.is_empty() {
        let minutes = rows.len() as f64 * get(Limit::TubeBend) / 60.0;
        out.timed(
            Item::Bending,
            minutes,
            Charge::Each(rate),
            &[Limit::TubeBend],
        );
    }
    let minutes = get(Limit::TubeSetup);
    out.timed(
        Item::Setup,
        minutes,
        Charge::Batch(rate),
        &[Limit::TubeSetup],
    );
    out
}

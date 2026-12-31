// SPDX-License-Identifier: AGPL-3.0-or-later
//! Drilled holes: depth over diameter, size.

use super::drills;
use crate::finding::{Change, Finding, Place, Rule, Weight};
use crate::round::Hole;
use crate::shop::{Limit, Shop, Unit};

pub fn check(shop: &Shop, holes: &[Hole]) -> Vec<Finding> {
    let mut found = Vec::new();
    for h in holes {
        let place = || Place::faces(h.faces.clone(), h.middle());
        let d = h.diameter;
        let ratio = h.depth() / d;
        let limit = shop.get(Limit::DrillDepth);
        if ratio > limit {
            let most = shop.get(Limit::DrillDeepest);
            let (weight, limit) = match ratio > most {
                true => (Weight::Cannot, most),
                false => (Weight::Costly, limit),
            };
            let wider = drills::nearest(shop, h.depth() / limit);
            let deep = Finding::new(Rule::DeepHole, weight, place(), [ratio, limit], Unit::Ratio);
            found.push(deep.with(Change::Diameter {
                faces: h.faces.clone(),
                diameter: wider,
            }));
        }
        let least = shop.get(Limit::DrillSmallest);
        if d < least * (1.0 - 1e-6) {
            let small = Finding::new(
                Rule::SmallHole,
                Weight::Costly,
                place(),
                [d, least],
                Unit::Length,
            );
            found.push(small.with(Change::Diameter {
                faces: h.faces.clone(),
                diameter: least,
            }));
        } else if d <= shop.get(Limit::DrillLargest) && !drills::is_standard(shop, d) {
            let near = drills::nearest(shop, d);
            let odd = Finding::new(
                Rule::OddHole,
                Weight::Costly,
                place(),
                [d, near],
                Unit::Length,
            );
            found.push(odd.with(Change::Diameter {
                faces: h.faces.clone(),
                diameter: near,
            }));
        }
    }
    found
}

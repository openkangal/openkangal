// SPDX-License-Identifier: AGPL-3.0-or-later
//! Walls and floors that bend away from the tool.

use super::corners::distinct;
use super::reach::FLOOR;
use super::setups::Plan;
use crate::finding::{Change, Finding, Place, Rule, Weight};
use crate::part::Part;
use crate::shop::Unit;
use crate::walls::{nearer, Opposite};

pub fn check(part: &Part, plan: &Plan, through: &Opposite, limit: f64) -> Vec<Finding> {
    let pairs = nearer(part, through, limit).into_iter();
    pairs
        .map(|b| {
            let floor = plan.ways().any(|d| b.n.dot(d).abs() > FLOOR);
            let rule = match floor {
                true => Rule::ThinFloor,
                false => Rule::ThinWall,
            };
            let place = Place::faces(distinct(&b.faces), b.at);
            let thin = Finding::new(rule, Weight::Cannot, place, [b.least, limit], Unit::Length);
            thin.with(Change::Thicken {
                faces: vec![b.faces[0]],
                by: limit - b.least,
            })
        })
        .collect()
}

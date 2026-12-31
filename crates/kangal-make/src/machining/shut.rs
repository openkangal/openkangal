// SPDX-License-Identifier: AGPL-3.0-or-later
//! Faces no tool gets to, and why: from everywhere something of the part is in
//! the way, or only the holder of the tool is, or what holds the part.

use super::reach::Tool;
use super::setups::Plan;
use crate::finding::{Finding, Place, Rule, Weight};
use crate::part::{Part, Spot};
use crate::round::Corner;
use crate::shop::{Cutter, Unit};
use glam::DVec3;
use kangal_kernel::brep::FaceId;
use kangal_kernel::parallel;

/// A face with more of it unreached than this is said to be so; less is the
/// corner a round tool leaves, which has rules of its own.
const LEFT: f64 = 0.05;
/// So many spots of a face are looked at for the holder.
const LOOKED: usize = 24;
/// The holder keeps so far from the part, mm.
const CLEAR: f64 = 2.0;

/// How far `cutter` stands out of the first wider step, and the radius of the
/// widest one.
fn holder(cutter: &Cutter) -> Option<[f64; 2]> {
    let wider = |s: &[f64; 2]| s[1] > cutter.radius() * (1.0 + 1e-6);
    let from = cutter.stations().find(wider)?[0];
    let widest = cutter.stations().map(|s| s[1]).fold(0.0, f64::max);
    Some([from, widest])
}

/// The least any of `cutters` must stand out of its holder to get to all these
/// spots, beside how far it does now; `None`: none does.
fn longer(part: &Part, spots: &[&Spot], ways: &[DVec3], cutters: &[Cutter]) -> Option<[f64; 2]> {
    let one = |c: &Cutter| -> Option<[f64; 2]> {
        let [now, widest] = holder(c)?;
        let bare = Cutter::plain(2.0 * c.radius());
        let tools: Vec<Tool> = ways.iter().map(|d| Tool::new(*d, &bare)).collect();
        let needed = parallel::map(spots.len(), |i| {
            let each = tools
                .iter()
                .filter_map(|t| t.stands_out(part, spots[i], widest));
            each.min_by(f64::total_cmp)
        });
        let most = needed
            .into_iter()
            .try_fold(0.0, |m, n| Some(f64::max(m, n?)))?;
        // It does stand out so far: something else is in the way.
        Some([now, most + CLEAR]).filter(|l| l[1] > l[0])
    };
    // The one that has to grow least.
    let all = cutters.iter().filter_map(one);
    all.min_by(|a, b| (a[1] - a[0]).total_cmp(&(b[1] - b[0])))
}

pub fn check(
    part: &Part,
    plan: &Plan,
    rounds: &[Corner],
    cutters: &[Cutter],
    tried: &[DVec3],
) -> Vec<Finding> {
    let radius = cutters
        .iter()
        .map(Cutter::radius)
        .fold(f64::INFINITY, f64::min);
    let mut found = Vec::new();
    for face in 0..part.solid.faces.len() {
        // A round smaller than the tool has a finding of its own.
        if rounds.iter().any(|c| c.face == face && c.radius < radius) {
            continue;
        }
        let left = 1.0 - plan.share(part, face);
        if left > LEFT {
            found.push(one(part, plan, (face, left), cutters, tried));
        }
    }
    found
}

fn one(
    part: &Part,
    plan: &Plan,
    (face, left): (FaceId, f64),
    cutters: &[Cutter],
    tried: &[DVec3],
) -> Finding {
    let spots = part.spots.iter().zip(&plan.reached).enumerate();
    let own: Vec<(usize, &Spot)> = spots
        .filter(|(_, (s, r))| s.face == face && !**r)
        .map(|(i, (s, _))| (i, s))
        .collect();
    let at = own.first().map_or(part.middle(face), |s| s.1.p);
    let place = Place::faces(vec![face], at);
    let percent = [100.0 * left, 0.0];
    let cannot =
        |rule, place, values, unit| Finding::new(rule, Weight::Cannot, place, values, unit);
    // A tool gets there, but not past what holds the part.
    let area = |s: &&(usize, &Spot)| s.1.area;
    let all: f64 = own.iter().map(|s| area(&s)).sum();
    let open = |s: &&(usize, &Spot)| plan.open.get(s.0).copied().unwrap_or(false);
    let shut: f64 = own.iter().filter(open).map(|s| area(&s)).sum();
    if shut > 0.5 * all {
        return cannot(Rule::NotHeld, place, percent, Unit::Percent);
    }
    let skip = own.len().div_ceil(LOOKED).max(1);
    let some: Vec<&Spot> = own.iter().step_by(skip).map(|s| s.1).collect();
    match longer(part, &some, tried, cutters) {
        Some(lengths) => cannot(Rule::HolderMeets, place, lengths, Unit::Length),
        None => cannot(Rule::Unreached, place, percent, Unit::Percent),
    }
}

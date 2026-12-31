// SPDX-License-Identifier: AGPL-3.0-or-later
//! Printing in layers (docs/design/manufacturability.md, "Printing"):
//! overhangs, bridges, thin walls and gaps, what stays inside, the size of
//! the machine and the best way up.

pub mod grid;
pub mod orient;
pub mod overhang;
pub mod plate;
pub mod search;
mod trapped;
pub mod wishes;

pub use orient::{way, ways, Way};
pub use overhang::{Hanging, Overhangs};
pub use wishes::{Against, NotDown, Wishes};

use crate::finding::{sorted, Change, Finding, Place, Rule, Weight};
use crate::part::Part;
use crate::round::holes_and_corners;
use crate::shop::{PrintLimits, Printing, Shop, Unit};
use crate::walls::{nearer, over, through};
use glam::DVec3;

/// What printing a part comes to.
#[derive(Clone, Debug)]
pub struct Printed {
    pub findings: Vec<Finding>,
    pub way: Way,
}

/// `best`: another way up to offer where this one asks for support.
pub fn check(part: &Part, shop: &Shop, kind: Printing, up: DVec3, best: Option<DVec3>) -> Printed {
    let limits = PrintLimits::of(shop, kind);
    let up = up.normalize_or(DVec3::Z);
    let own = way(part, &limits, up);
    let turn = best
        .filter(|b| b.dot(up) < 0.9999)
        .map(|up| Change::Turn { up });
    let mut findings = hanging(&own, &limits, turn.as_ref());
    findings.extend(size(part, &own, &limits, turn.as_ref()));
    findings.extend(trapped::check(part, &limits, up));
    findings.extend(thin(part, &limits));
    Printed {
        findings: sorted(findings),
        way: own,
    }
}

fn hanging(own: &Way, limits: &PrintLimits, turn: Option<&Change>) -> Vec<Finding> {
    let all = own.hanging.hanging.iter();
    all.map(|h| {
        let place = Place::faces(vec![h.face], h.at);
        let (rule, values, unit) = match h.span {
            Some(span) if h.is_bridge() => (Rule::Bridge, [span, limits.bridge], Unit::Length),
            _ => (Rule::Overhang, [h.angle, limits.overhang], Unit::Angle),
        };
        let mut f = Finding::new(rule, Weight::Costly, place, values, unit);
        f.change = turn.cloned();
        f
    })
    .collect()
}

fn size(part: &Part, own: &Way, limits: &PrintLimits, turn: Option<&Change>) -> Option<Finding> {
    if own.fits {
        return None;
    }
    // The side that is over by most.
    let mut sides = [own.size[0], own.size[1]];
    let mut table = [limits.size[0], limits.size[1]];
    sides.sort_by(f64::total_cmp);
    table.sort_by(f64::total_cmp);
    let pairs = [
        [own.size[2], limits.size[2]],
        [sides[0], table[0]],
        [sides[1], table[1]],
    ];
    let worst = pairs.into_iter().max_by(|a, b| {
        let over = |p: &[f64; 2]| p[0] / p[1];
        over(a).total_cmp(&over(b))
    })?;
    let place = Place::faces(Vec::new(), 0.5 * (part.lo + part.hi));
    let mut f = Finding::new(Rule::TooLarge, Weight::Cannot, place, worst, Unit::Length);
    f.change = turn.cloned();
    Some(f)
}

/// Walls, gaps and holes that are too small.
fn thin(part: &Part, limits: &PrintLimits) -> Vec<Finding> {
    let mut found = Vec::new();
    for b in nearer(part, &through(part), limits.wall) {
        let place = Place::faces(b.faces.to_vec(), b.at);
        let values = [b.least, limits.wall];
        let thin = Finding::new(Rule::ThinWall, Weight::Cannot, place, values, Unit::Length);
        found.push(thin.with(Change::Thicken {
            faces: vec![b.faces[0]],
            by: limits.wall - b.least,
        }));
    }
    let (holes, _) = holes_and_corners(part);
    let in_hole = |f: usize| holes.iter().any(|h| h.faces.contains(&f));
    for b in nearer(part, &over(part), limits.gap) {
        if b.faces.iter().any(|f| in_hole(*f)) {
            continue;
        }
        let place = Place::faces(b.faces.to_vec(), b.at);
        let values = [b.least, limits.gap];
        found.push(Finding::new(
            Rule::SmallGap,
            Weight::Cannot,
            place,
            values,
            Unit::Length,
        ));
    }
    for h in holes
        .iter()
        .filter(|h| h.diameter < limits.hole * (1.0 - 1e-6))
    {
        let place = Place::faces(h.faces.clone(), h.middle());
        let values = [h.diameter, limits.hole];
        let small = Finding::new(Rule::SmallHole, Weight::Costly, place, values, Unit::Length);
        found.push(small.with(Change::Diameter {
            faces: h.faces.clone(),
            diameter: limits.hole,
        }));
    }
    found
}

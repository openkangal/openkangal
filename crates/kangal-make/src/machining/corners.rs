// SPDX-License-Identifier: AGPL-3.0-or-later
//! Inner corners and narrow places: what the round shape of an end mill
//! leaves, and how far it has to stick out of its holder.

use super::reach::FLOOR;
use super::setups::{left_sharp, Plan};
use super::turning::Turned;
use crate::finding::{Change, Finding, Place, Rule, Weight};
use crate::part::{Fold, Part};
use crate::round::Corner;
use crate::shop::{Cutter, Limit, Shop, Unit};
use crate::walls::{nearer, Opposite};
use glam::DVec3;
use kangal_kernel::brep::FaceId;

/// A wall runs along a tool when its normal is this square to it (sine).
const ALONG: f64 = 0.02;

/// The end mills of a shop, and how deep they go.
pub struct Mills {
    pub cutters: Vec<Cutter>,
    /// The smallest radius.
    pub smallest: f64,
    /// Depths over the diameter: up to the first as usual, up to the second
    /// at a price.
    usual: f64,
    most: f64,
    /// Are they known with their necks and holders? Then these say how deep
    /// each goes, and not the second ratio.
    known: bool,
}

impl Mills {
    pub fn of(shop: &Shop) -> Mills {
        let cutters = shop.cutters();
        let radii = cutters.iter().map(Cutter::radius);
        Mills {
            smallest: radii.fold(f64::INFINITY, f64::min),
            cutters,
            usual: shop.get(Limit::MillDepth),
            most: shop.get(Limit::MillDeepest),
            known: !shop.tables.cutters.is_empty(),
        }
    }

    /// The round a corner so deep is proposed with: that of the smallest tool
    /// that gets down there, as usual.
    fn round_for(&self, depth: f64) -> f64 {
        let deep = self.cutters.iter().filter(|c| c.along_wall() >= depth);
        let least = deep.map(Cutter::radius).fold(f64::INFINITY, f64::min);
        let least = if least.is_finite() {
            least
        } else {
            self.smallest
        };
        nice(least.max(0.5 * depth / self.usual))
    }

    /// How a round of a corner is judged that is so deep; `None`: as usual.
    /// The tool stands off both walls by its own radius.
    fn corner(&self, radius: f64, depth: f64) -> Option<(Weight, f64)> {
        let fitting = self.cutters.iter();
        let fitting = fitting.filter(|c| c.radius() <= radius * (1.0 + 1e-6));
        self.judged(2.0 * radius, depth, fitting.map(Cutter::along_wall))
    }

    /// The same for a gap so wide.
    fn gap(&self, width: f64, depth: f64) -> Option<(Weight, f64)> {
        let deepest = self.cutters.iter().filter_map(|c| c.deepest(0.5 * width));
        self.judged(width, depth, deepest)
    }

    /// The diameter and the length out of the holder of the tool a wall so high is
    /// cut with: of the known ones the stiffest that gets down, else one of
    /// the usual depth.
    pub(super) fn along(&self, height: f64) -> [f64; 2] {
        let out = |c: &Cutter| c.along_wall().max(height);
        let slack = |c: &&Cutter| out(c).powi(3) / c.radius().powi(4);
        let deep = self.cutters.iter().filter(|c| c.along_wall() >= height);
        let stiff = deep.min_by(|a, b| slack(a).total_cmp(&slack(b)));
        match stiff.filter(|_| self.known) {
            Some(c) => [2.0 * c.radius(), c.along_wall()],
            None => [f64::max(2.0 * self.smallest, height / self.usual), height],
        }
    }

    /// The largest radius of any step.
    fn widest(&self) -> f64 {
        let all = self.cutters.iter().flat_map(|c| c.stations());
        all.map(|s| s[1]).fold(0.0, f64::max)
    }

    fn judged(
        &self,
        width: f64,
        depth: f64,
        reaches: impl Iterator<Item = f64>,
    ) -> Option<(Weight, f64)> {
        let ratio = depth / width;
        let most = match self.known {
            true => reaches.fold(0.0, f64::max) / width,
            false => self.most,
        };
        let eased = if self.known {
            most * (1.0 + 1e-6)
        } else {
            most
        };
        match ratio {
            r if r > eased => Some((Weight::Cannot, most)),
            r if r > self.usual * (1.0 + 1e-6) => Some((Weight::Costly, self.usual)),
            _ => None,
        }
    }
}

/// Inner corners without a round that no way of the tool leaves sharp.
pub fn sharp(
    part: &Part,
    shop: &Shop,
    mills: &Mills,
    plan: &Plan,
    turned: Option<&Turned>,
) -> Vec<Finding> {
    let mut found: Vec<Finding> = Vec::new();
    let small = mills.smallest;
    for j in part.joints.iter().filter(|j| j.fold == Fold::Concave) {
        let place = Place::edges(vec![j.edge], j.at);
        if turned.is_some_and(|t| j.faces.iter().all(|f| t.faces[*f])) {
            let nose = shop.get(Limit::TurnNose);
            if nose > 0.0 {
                let left = Finding::new(
                    Rule::SharpCorner,
                    Weight::Note,
                    place,
                    [0.0, nose],
                    Unit::Length,
                );
                found.push(left.with(Change::Fillet {
                    edges: vec![j.edge],
                    radius: nose,
                }));
            }
            continue;
        }
        if plan.ways().any(|d| left_sharp(part, j, d)) {
            continue;
        }
        // The corner is as deep as its edge is long: a radius that a tool of
        // the usual reach makes, never below the smallest one's.
        let e = &part.solid.edges[j.edge];
        let along = plan.ways().any(|d| d.dot(j.along).abs() > FLOOR);
        let depth = match along {
            true => e.eval(e.t0).distance(e.eval(e.t1)),
            false => 0.0,
        };
        let radius = mills.round_for(depth);
        let sharp = Finding::new(
            Rule::SharpCorner,
            Weight::Cannot,
            place,
            [0.0, small],
            Unit::Length,
        );
        found.push(sharp.with(Change::Fillet {
            edges: vec![j.edge],
            radius,
        }));
    }
    together(found)
}

/// Rounded up to a tenth of a millimetre, with a little room for the tool to
/// roll through the corner.
fn nice(radius: f64) -> f64 {
    (radius * 1.05 * 10.0).ceil() / 10.0
}

/// Rounds smaller than the smallest tool, or deep for the tool that fits.
pub fn rounds(part: &Part, mills: &Mills, plan: &Plan, corners: &[Corner]) -> Vec<Finding> {
    let mut found = Vec::new();
    let small = mills.smallest;
    for c in corners {
        // Only a round along the tool limits it; one along a floor is made
        // by the tool's own corner.
        let middle = part.middle(c.face);
        let from = middle + part.normal(c.face, middle) * part.off();
        let along = |d: DVec3| d.dot(c.axis).abs() > FLOOR && part.open(from, d);
        if !plan.ways().any(along) {
            continue;
        }
        let place = Place::faces(vec![c.face], middle);
        let wanted = mills.round_for(c.length);
        let change = Change::Radius {
            faces: vec![c.face],
            radius: wanted,
        };
        if c.radius < small * (1.0 - 1e-6) {
            let tight = [c.radius, small];
            let weight = Weight::Cannot;
            found.push(
                Finding::new(Rule::SmallCorner, weight, place, tight, Unit::Length).with(change),
            );
            continue;
        }
        let ratio = c.length / (2.0 * c.radius);
        if let Some((weight, limit)) = mills.corner(c.radius, c.length) {
            let deep = [ratio, limit];
            found.push(
                Finding::new(Rule::DeepCorner, weight, place, deep, Unit::Ratio).with(change),
            );
        }
    }
    together(found)
}

/// Slots and pockets that are deep for their width.
pub fn gaps(
    part: &Part,
    mills: &Mills,
    plan: &Plan,
    over: &Opposite,
    is_hole: &[bool],
) -> Vec<Finding> {
    let mut found = Vec::new();
    // No gap wider than the part is high against the usual depth.
    // Where the holders are known they stop a tool sooner.
    let holder = match mills.known {
        true => 2.0 * mills.widest(),
        false => 0.0,
    };
    let widest = f64::max(part.size() / mills.usual, holder);
    for b in nearer(part, over, widest) {
        if b.faces.iter().any(|f| is_hole[*f]) {
            continue;
        }
        // The way in runs along the walls: the tool is as long as the lower.
        let depth = |d: DVec3| {
            let tops = b.faces.map(|f| part.reach(f, d));
            let floor = f64::min(tops[0][0], tops[1][0]);
            f64::min(tops[0][1], tops[1][1]) - floor
        };
        let from = b.at + b.n * part.off();
        let ways = plan
            .ways()
            .filter(|d| b.n.dot(*d).abs() < ALONG && part.open(from, *d));
        let least = ways.map(depth).fold(f64::INFINITY, f64::min);
        if !least.is_finite() {
            continue;
        }
        let ratio = least / b.least;
        if let Some((weight, limit)) = mills.gap(b.least, least) {
            let place = Place::faces(distinct(&b.faces), b.at);
            found.push(Finding::new(
                Rule::NarrowGap,
                weight,
                place,
                [ratio, limit],
                Unit::Ratio,
            ));
        }
    }
    found
}

pub fn distinct(faces: &[FaceId; 2]) -> Vec<FaceId> {
    match faces[0] == faces[1] {
        true => vec![faces[0]],
        false => faces.to_vec(),
    }
}

/// Findings of one rule with the same value, limit and change are one with
/// several places: the four corners of a pocket.
pub fn together(all: Vec<Finding>) -> Vec<Finding> {
    let mut out: Vec<Finding> = Vec::new();
    for f in all {
        let like = |o: &&mut Finding| {
            o.rule == f.rule
                && o.weight == f.weight
                && (o.value - f.value).abs() < 1e-6
                && (o.limit - f.limit).abs() < 1e-6
                && same_change(o.change.as_ref(), f.change.as_ref())
        };
        match out.iter_mut().find(like) {
            Some(o) => {
                o.place.faces.extend(&f.place.faces);
                o.place.edges.extend(&f.place.edges);
                match (&mut o.change, f.change) {
                    (
                        Some(Change::Fillet { edges, .. }),
                        Some(Change::Fillet { edges: more, .. }),
                    ) => {
                        edges.extend(more);
                    }
                    (
                        Some(Change::Radius { faces, .. }),
                        Some(Change::Radius { faces: more, .. }),
                    ) => {
                        faces.extend(more);
                    }
                    _ => {}
                }
            }
            None => out.push(f),
        }
    }
    out
}

fn same_change(a: Option<&Change>, b: Option<&Change>) -> bool {
    let near = |a: &f64, b: &f64| (a - b).abs() < 1e-6;
    match (a, b) {
        (None, None) => true,
        (Some(Change::Fillet { radius: a, .. }), Some(Change::Fillet { radius: b, .. }))
        | (Some(Change::Radius { radius: a, .. }), Some(Change::Radius { radius: b, .. })) => {
            near(a, b)
        }
        (Some(Change::Bend { radius: a }), Some(Change::Bend { radius: b })) => near(a, b),
        _ => false,
    }
}

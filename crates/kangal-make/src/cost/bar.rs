// SPDX-License-Identifier: AGPL-3.0-or-later
//! A part cut from a profile, a tube or a bar (docs/design/cost.md, "Cut from
//! a bar"): its section is the same all along, so it costs saw cuts and holes
//! and no milling.

use super::{Blank, Charge, Estimate, Item};
use crate::machining::Machined;
use crate::part::Part;
use crate::round::Hole;
use crate::shop::{Limit, Shop, Stuff};
use glam::DVec3;
use kangal_kernel::curve::Curve;
use kangal_kernel::measure::face_properties;
use kangal_kernel::surface::Surface;

/// The sine of an angle no saw or drawing means.
const STRAIGHT: f64 = 1e-6;

/// How a part comes off its bar.
#[derive(Clone, Debug, PartialEq)]
pub struct Bar {
    /// Unit, along the bar.
    pub axis: DVec3,
    /// From the one end to the other at the longest, mm.
    pub length: f64,
    /// Of the section, mm².
    pub section: f64,
    /// The sides of the box around the section, mm.
    pub size: [f64; 2],
    /// Of the saw cuts at both ends, mm².
    pub cut: f64,
    /// The numbers of the holes that are drilled.
    pub holes: Vec<usize>,
}

/// `part` as a piece of a bar: two flat ends, sides that run straight from one
/// to the other, and round holes in them. `None`: it is another shape, or so
/// short that it is milled from a block.
pub fn bar(part: &Part, shop: &Shop, made: &Machined) -> Option<Bar> {
    let flat = |f: usize| {
        part.solid.faces[f]
            .plane()
            .map(|_| part.normal(f, part.middle(f)))
    };
    // Its axis is that of a round side or the edge of a flat one: both ends
    // may be cut slanted, so it is not asked of them.
    let mut axes: Vec<DVec3> = Vec::new();
    let straight = part.solid.edges.iter().filter_map(|e| match &e.curve {
        Curve::Line(_) => (e.eval(e.t1) - e.eval(e.t0)).try_normalize(),
        _ => None,
    });
    let round = part.solid.faces.iter().filter_map(|f| match &f.surface {
        Surface::Cylinder(c) => Some(c.frame.z),
        _ => None,
    });
    for d in straight.chain(round) {
        if axes.iter().all(|a| a.cross(d).length() > STRAIGHT) {
            axes.push(d);
        }
    }
    let least = shop.get(Limit::BarSlender);
    let found = axes.into_iter().filter_map(|axis| {
        let across = axis.any_orthonormal_vector();
        let spans = part.spans(&[axis, across, axis.cross(across)]);
        let [length, a, b] = [0, 1, 2].map(|k| spans[k][1] - spans[k][0]);
        (length >= least * a.max(b)).then_some((axis, length))
    });
    let mut found: Vec<(DVec3, f64)> = found.collect();
    found.sort_by(|a, b| b.1.total_cmp(&a.1));
    found.into_iter().find_map(|(axis, length)| {
        // A bore along the bar is part of its section.
        let along = |h: &Hole| h.axis.cross(axis).length() < STRAIGHT;
        let through = |h: &Hole| along(h) && h.open == [true; 2];
        let holes: Vec<usize> = (0..made.holes.len())
            .filter(|h| !through(&made.holes[*h]))
            .collect();
        let mut drilled = vec![false; part.solid.faces.len()];
        for f in holes.iter().flat_map(|h| &made.holes[*h].faces) {
            drilled[*f] = true;
        }
        let mut ends: Vec<(usize, f64)> = Vec::new();
        for f in (0..part.solid.faces.len()).filter(|f| !drilled[*f]) {
            let lean = flat(f).map_or(0.0, |n| n.dot(axis));
            if lean.abs() > 0.1 {
                ends.push((f, lean));
            }
        }
        let [(first, a), (last, b)] = ends[..] else {
            return None;
        };
        if a * b > 0.0 {
            return None;
        }
        for f in (0..part.solid.faces.len()).filter(|f| !drilled[*f] && *f != first && *f != last) {
            let level = |s: &crate::part::Spot| s.n.dot(axis).abs() < STRAIGHT.max(1e-5);
            if !part.on(f).iter().all(level) {
                return None;
            }
            for ce in part.solid.faces[f].loops.iter().flatten() {
                let e = &part.solid.edges[ce.edge];
                let run = (e.eval(e.t1) - e.eval(e.t0)).normalize_or_zero();
                let side = matches!(e.curve, Curve::Line(_)) && run.cross(axis).length() < 1e-6;
                let at_cut = |g: &usize| *g == first || *g == last || drilled[*g];
                if !(e.seam || side || part.solid.edge_faces(ce.edge).iter().any(at_cut)) {
                    return None;
                }
            }
        }
        // A hole that runs into an end would make its face smaller; the
        // larger one of both is whole.
        let area = |f: usize| face_properties(part.solid, f).map(|p| p.area);
        let areas = [area(first)?, area(last)?];
        let section = (areas[0] * a.abs()).max(areas[1] * b.abs());
        // The box of the section is that which stands on its longest side.
        let across = turned(part, axis);
        let spans = part.spans(&[across, axis.cross(across)]);
        Some(Bar {
            axis,
            length,
            section,
            size: [0, 1].map(|k| spans[k][1] - spans[k][0]),
            cut: areas[0] + areas[1],
            holes,
        })
    })
}

/// The normal of the largest flat side: along it the box of a section stands.
fn turned(part: &Part, axis: DVec3) -> DVec3 {
    let side = |f: usize| {
        let n = part.solid.faces[f].plane()?.normal();
        (n.dot(axis).abs() < STRAIGHT).then(|| (part.area(f), n))
    };
    let all = (0..part.solid.faces.len()).filter_map(side);
    let best = all.max_by(|a, b| a.0.total_cmp(&b.0));
    best.map_or(axis.any_orthonormal_vector(), |b| b.1)
}

impl Bar {
    /// Sawing off, and drilling what holes there are.
    pub fn estimate(
        &self,
        shop: &Shop,
        stuff: Stuff,
        density: f64,
        made: &Machined,
        mill: Limit,
    ) -> Estimate {
        let mut out = Estimate::new(shop);
        let get = |l: Limit| shop.get(l);
        let [_, _, price] = stuff.limits();
        let length = self.length + get(Limit::SawWidth);
        let blank = Blank {
            size: [length, self.size[0], self.size[1]],
            ..Blank::loose(self.section * length * 1e-9 * density)
        };
        out.add(
            Item::Material,
            Charge::Stuff(blank, price),
            &[Limit::BarSlender, Limit::SawWidth],
        );
        // The cut at the one end is that at the other of the next piece.
        let saw = Limit::SawHour;
        let minutes = 0.5 * self.cut / 100.0 / get(Limit::SawRate);
        out.timed(Item::Sawing, minutes, Charge::Each(saw), &[Limit::SawRate]);
        let setup = &[Limit::SawSetup];
        out.timed(Item::Setup, get(Limit::SawSetup), Charge::Batch(saw), setup);
        if self.holes.is_empty() {
            return out;
        }
        let holes = || self.holes.iter().map(|h| &made.holes[*h]);
        let depth: f64 = holes().map(Hole::depth).sum();
        let minutes = depth / get(Limit::DrillFeed);
        let from = [Limit::DrillFeed];
        out.timed(Item::Drilling, minutes, Charge::Each(mill), &from);
        // Clamped anew for every direction a drill has to come from.
        let mut ways: Vec<DVec3> = Vec::new();
        for h in holes() {
            let mut own = h.ways().peekable();
            let first = own.peek().copied();
            let met = own.any(|w| ways.iter().any(|o| o.dot(w) > 1.0 - 1e-9));
            if let (false, Some(way)) = (met, first) {
                ways.push(way);
            }
        }
        let setups = ways.len().max(1) as f64;
        let minutes = setups * get(Limit::LoadTime);
        let from = [Limit::LoadTime];
        out.timed(Item::Loading, minutes, Charge::Each(mill), &from);
        let minutes = setups * get(Limit::SetupTime);
        let from = [Limit::SetupTime];
        out.timed(Item::Setup, minutes, Charge::Batch(mill), &from);
        out
    }
}

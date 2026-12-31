// SPDX-License-Identifier: AGPL-3.0-or-later
//! Volumes of the solids against formulas of their own.

use super::{choices, volume};
use crate::catalogue::{data, family};
use crate::family::Choice;
use crate::part::Data;
use crate::thread::metric;
use std::f64::consts::PI;

pub(super) fn cylinder(d: f64, h: f64) -> f64 {
    PI / 4.0 * d * d * h
}

pub(super) fn frustum(a: f64, b: f64, h: f64) -> f64 {
    PI / 12.0 * h * (a * a + a * b + b * b)
}

pub(super) fn hexagon(s: f64, h: f64) -> f64 {
    0.5 * 3f64.sqrt() * s * s * h
}

/// What turning a hexagon's corners off at 30 degrees takes away at one
/// end: the slices of the hexagon outside the cone, summed.
pub(super) fn corners(s: f64) -> f64 {
    let (flat, slope) = (0.5 * s, 30f64.to_radians().tan());
    let (from, to) = (0.475 * s, flat * 2.0 / 3f64.sqrt());
    let outside = |r: f64| {
        let round = PI * r * r;
        let cut = if r > flat {
            6.0 * (r * r * (flat / r).acos() - flat * (r * r - flat * flat).sqrt())
        } else {
            0.0
        };
        hexagon(s, 1.0) - (round - cut)
    };
    let n = 20_000;
    let step = (to - from) / f64::from(n);
    let sum: f64 = (0..n)
        .map(|k| outside(from + (f64::from(k) + 0.5) * step))
        .sum();
    sum * step * slope
}

/// The shank with its chamfer at the end.
pub(super) fn shank(d: f64, size: &str, length: f64) -> f64 {
    let root = metric(size).unwrap().minor_external();
    let c = 0.5 * (d - root);
    cylinder(d, length - c) + frustum(d, root, c)
}

pub(super) fn compare(id: &str, formula: impl Fn(&Data, &Choice) -> f64) {
    for choice in choices(family(id).unwrap()) {
        let d = data(&choice).unwrap();
        let (found, expected) = (volume(&choice), formula(&d, &choice));
        let off = (found - expected).abs() / expected;
        assert!(off < 1e-5, "{choice:?}: {found} instead of {expected}");
    }
}

#[test]
fn hexagon_screws() {
    for id in ["hexagon_screw", "hexagon_bolt"] {
        compare(id, |d, c| {
            let of = |symbol| d.dimension(symbol).unwrap();
            hexagon(of("s"), of("k")) - corners(of("s")) + shank(of("d"), &c.size, of("l"))
        });
    }
}

#[test]
fn cap_and_countersunk_screws() {
    for id in ["socket_head_screw", "low_head_screw"] {
        compare(id, |d, c| {
            let of = |symbol| d.dimension(symbol).unwrap();
            let edge = 0.1 * of("d");
            cylinder(of("dk"), of("k") - edge) + frustum(of("dk"), of("dk") - 2.0 * edge, edge)
                - hexagon(of("s"), of("t"))
                + shank(of("d"), &c.size, of("l"))
        });
    }
    compare("countersunk_screw", |d, c| {
        let of = |symbol| d.dimension(symbol).unwrap();
        let (d0, dk) = (of("d"), of("dk"));
        let wide = dk - 0.14 * (dk - d0);
        let (rim, cone) = (0.5 * (dk - wide), 0.5 * (wide - d0));
        cylinder(wide, rim) + frustum(wide, d0, cone) - hexagon(of("s"), of("t"))
            + shank(d0, &c.size, of("l") - rim - cone)
    });
}

#[test]
fn nuts() {
    for id in ["hexagon_nut", "thin_nut", "coupling_nut"] {
        compare(id, |d, c| {
            let of = |symbol| d.dimension(symbol).unwrap();
            let bore = metric(&c.size).unwrap().minor_internal();
            let wide = 1.04 * of("d");
            let sink = 0.5 * (wide - bore);
            hexagon(of("s"), of("h"))
                - 2.0 * corners(of("s"))
                - cylinder(bore, of("h") - 2.0 * sink)
                - 2.0 * frustum(bore, wide, sink)
        });
    }
}

#[test]
fn washers() {
    let ring = |d: &Data| {
        let of = |symbol| d.dimension(symbol).unwrap();
        cylinder(of("d2"), of("h")) - cylinder(of("d1"), of("h"))
    };
    for id in ["plain_washer", "large_washer", "sealing_ring"] {
        compare(id, |d, _| ring(d));
    }
    // A cone of even thickness along the axis is a ring of that thickness.
    compare("disc_spring", |d, _| {
        let of = |symbol| d.dimension(symbol).unwrap();
        cylinder(of("de"), of("t")) - cylinder(of("di"), of("t"))
    });
    // The slot takes about its width times the section.
    for choice in choices(family("spring_washer").unwrap()) {
        let d = data(&choice).unwrap();
        let part = volume(&choice) / ring(&d);
        assert!((0.9..1.0).contains(&part), "{choice:?}: {part}");
    }
}

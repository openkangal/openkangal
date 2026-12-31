// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which way up: the directions in which the part stands on one of its flat
//! faces or along its axes, each with its height, its support and whether it
//! fits, the quickest first.

use super::grid::axes;
use super::overhang::{overhangs, Overhangs};
use crate::part::Part;
use crate::shop::PrintLimits;
use glam::DVec3;
use kangal_kernel::surface::Surface;

/// Directions closer than this are one (cosine).
const SAME: f64 = 0.9999;
/// No more directions than this are tried.
const TRIED: usize = 18;

#[derive(Clone, Debug)]
pub struct Way {
    pub up: DVec3,
    pub hanging: Overhangs,
    /// The box the part takes, its height last.
    pub size: [f64; 3],
    pub fits: bool,
    /// Hours in the printer.
    pub hours: f64,
}

/// The box of the part standing along `up`, and whether it fits the machine
/// with either side along either.
pub fn room(part: &Part, limits: &PrintLimits, up: DVec3) -> ([f64; 3], bool) {
    let spans = part.spans(&axes(up));
    let size = [0, 1, 2].map(|k| spans[k][1] - spans[k][0]);
    let [x, y, z] = limits.size;
    let within = |a: f64, b: f64| size[0] <= a + 1e-6 && size[1] <= b + 1e-6;
    let fits = size[2] <= z + 1e-6 && (within(x, y) || within(y, x));
    (size, fits)
}

/// The part standing along `up`.
pub fn way(part: &Part, limits: &PrintLimits, up: DVec3) -> Way {
    let hanging = overhangs(part, limits, up);
    let (size, fits) = room(part, limits, up);
    let volume = part.mesh.volume().abs() + limits.support * hanging.below;
    Way {
        up,
        size,
        fits,
        hours: hours(limits, volume, hanging.height),
        hanging,
    }
}

/// Hours for `volume` mm³ and a height: every layer takes its time, and so
/// does what is laid down in it.
pub fn hours(limits: &PrintLimits, volume: f64, height: f64) -> f64 {
    volume / 1000.0 / limits.speed + height / limits.rise
}

/// The directions in which a part stands along its axes or on a flat face.
pub(super) fn standing(part: &Part) -> Vec<DVec3> {
    let mut found: Vec<(DVec3, f64)> = Vec::new();
    let mut tried: Vec<(DVec3, f64)> = [
        DVec3::Z,
        -DVec3::Z,
        DVec3::X,
        -DVec3::X,
        DVec3::Y,
        -DVec3::Y,
    ]
    .map(|d| (d, 0.0))
    .to_vec();
    for (i, f) in part.solid.faces.iter().enumerate() {
        if let (Surface::Plane(_), Some(s)) = (&f.surface, part.on(i).first()) {
            tried.push((-s.n, part.area(i)));
        }
    }
    for (d, area) in tried {
        match found.iter_mut().find(|f| f.0.dot(d) > SAME) {
            Some(f) => f.1 += area,
            None => found.push((d, area)),
        }
    }
    // The six axes stay, whatever the faces.
    found[6..].sort_by(|a, b| b.1.total_cmp(&a.1));
    found.truncate(TRIED);
    found.into_iter().map(|(d, _)| d).collect()
}

/// The ways that fit first, then the quickest.
pub fn ways(part: &Part, limits: &PrintLimits) -> Vec<Way> {
    let own = standing(part).into_iter();
    let mut all: Vec<Way> = own.map(|d| way(part, limits, d)).collect();
    // What stands on nothing is worth no more than what stands on supports.
    all.sort_by(|a, b| (b.fits.cmp(&a.fits)).then(a.hours.total_cmp(&b.hours)));
    all
}

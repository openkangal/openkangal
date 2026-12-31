// SPDX-License-Identifier: AGPL-3.0-or-later
//! Round holes and inner rounds of a part, from its cylinders.

use crate::part::Part;
use glam::DVec3;
use kangal_kernel::brep::FaceId;
use kangal_kernel::surface::Surface;

/// Around an axis, the spots of a hole's faces fill at least so many of
/// [`SECTORS`]; a slot's end fills half of them.
const SECTORS: usize = 24;
const FULL: usize = 21;

/// Cylinders whose axes and radii agree so well are one (mm, and 1).
const SAME: f64 = 1e-5;

/// A whole round hole of one diameter.
#[derive(Clone, Debug)]
pub struct Hole {
    pub faces: Vec<FaceId>,
    /// The middles of its two ends.
    pub ends: [DVec3; 2],
    /// From the first end to the second.
    pub axis: DVec3,
    pub diameter: f64,
    /// Is the way out free past each end, on the axis?
    pub open: [bool; 2],
}

impl Hole {
    pub fn depth(&self) -> f64 {
        self.ends[0].distance(self.ends[1])
    }

    /// The directions a drill can come from: from the tool's point of view
    /// they lead out of the hole.
    pub fn ways(&self) -> impl Iterator<Item = DVec3> + '_ {
        let ways = [-self.axis, self.axis];
        (0..2).filter(|k| self.open[*k]).map(move |k| ways[k])
    }

    pub fn middle(&self) -> DVec3 {
        0.5 * (self.ends[0] + self.ends[1])
    }
}

/// A round along an inner corner: part of a cylinder, hollow side out.
#[derive(Clone, Debug)]
pub struct Corner {
    pub face: FaceId,
    pub axis: DVec3,
    pub radius: f64,
    /// Along the axis.
    pub length: f64,
}

struct Hollow {
    face: FaceId,
    origin: DVec3,
    axis: DVec3,
    radius: f64,
}

/// The cylinders the material lies outside of.
fn hollows(part: &Part) -> Vec<Hollow> {
    let hollow = |(face, f): (FaceId, &kangal_kernel::brep::Face)| match &f.surface {
        // The normal of a cylinder leads away from its axis.
        Surface::Cylinder(c) if f.reversed => Some(Hollow {
            face,
            origin: c.frame.origin,
            axis: c.frame.z,
            radius: c.radius,
        }),
        _ => None,
    };
    part.solid
        .faces
        .iter()
        .enumerate()
        .filter_map(hollow)
        .collect()
}

fn one(a: &Hollow, b: &Hollow) -> bool {
    let beside = (b.origin - a.origin).cross(a.axis).length();
    (a.radius - b.radius).abs() < SAME && a.axis.cross(b.axis).length() < SAME && beside < SAME
}

/// Whether the spots of `faces` go all the way round the axis.
fn goes_round(part: &Part, faces: &[FaceId], h: &Hollow) -> bool {
    let (x, y) = h.axis.any_orthonormal_pair();
    let mut met = [false; SECTORS];
    for s in faces.iter().flat_map(|f| part.on(*f)) {
        let r = s.p - h.origin;
        let turn = r.dot(y).atan2(r.dot(x)) / std::f64::consts::TAU + 0.5;
        met[((turn * SECTORS as f64) as usize).min(SECTORS - 1)] = true;
    }
    met.iter().filter(|m| **m).count() >= FULL
}

/// The holes and the inner rounds of a part.
pub fn holes_and_corners(part: &Part) -> (Vec<Hole>, Vec<Corner>) {
    let (mut holes, mut corners) = (Vec::new(), Vec::new());
    let mut left = hollows(part);
    while !left.is_empty() {
        let first = left.remove(0);
        let (mut same, rest): (Vec<Hollow>, Vec<Hollow>) =
            left.into_iter().partition(|h| one(&first, h));
        same.insert(0, first);
        left = rest;
        for run in runs(part, &same) {
            let faces: Vec<FaceId> = run.iter().map(|h| h.face).collect();
            let h = run[0];
            if goes_round(part, &faces, h) {
                holes.push(hole(part, faces, h));
            } else {
                corners.extend(run.iter().map(|h| {
                    let [lo, hi] = part.reach(h.face, h.axis);
                    Corner {
                        face: h.face,
                        axis: h.axis,
                        radius: h.radius,
                        length: hi - lo,
                    }
                }));
            }
        }
    }
    (holes, corners)
}

/// The pieces of one cylinder that reach the same length of the axis: the
/// two bores of a fork are two holes.
fn runs<'h>(part: &Part, all: &'h [Hollow]) -> Vec<Vec<&'h Hollow>> {
    let axis = all[0].axis;
    let mut spans: Vec<([f64; 2], &Hollow)> =
        all.iter().map(|h| (part.reach(h.face, axis), h)).collect();
    spans.sort_by(|a, b| a.0[0].total_cmp(&b.0[0]));
    let mut out: Vec<Vec<&Hollow>> = Vec::new();
    let mut end = f64::NEG_INFINITY;
    for ([lo, hi], h) in spans {
        match out.last_mut() {
            Some(run) if lo <= end + SAME => run.push(h),
            _ => out.push(vec![h]),
        }
        end = end.max(hi);
    }
    out
}

fn hole(part: &Part, faces: Vec<FaceId>, h: &Hollow) -> Hole {
    let reaches = faces.iter().map(|f| part.reach(*f, h.axis));
    let [lo, hi] = reaches.fold([f64::INFINITY, f64::NEG_INFINITY], |a, b| {
        [a[0].min(b[0]), a[1].max(b[1])]
    });
    let base = h.origin.dot(h.axis);
    let ends = [lo, hi].map(|t| h.origin + h.axis * (t - base));
    // From inside the hole; beside the axis, where no edge of the mesh of a
    // bottom or a cone meets.
    let (x, y) = h.axis.any_orthonormal_pair();
    let from = 0.5 * (ends[0] + ends[1]) + (0.013 * x + 0.007 * y) * h.radius;
    Hole {
        open: [-h.axis, h.axis].map(|d| part.open(from, d)),
        faces,
        ends,
        axis: h.axis,
        diameter: 2.0 * h.radius,
    }
}

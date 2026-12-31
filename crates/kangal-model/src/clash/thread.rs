// SPDX-License-Identifier: AGPL-3.0-or-later
//! A screw in its thread is no clash (docs/design/clash.md, "Threads").
//!
//! Threads are kept as data: the screw is a plain cylinder of its nominal
//! diameter, the hole one of the diameter it is drilled to, so the two share a
//! ring. That ring is the thread itself where the two stand on one axis, the
//! hole is no narrower than a hole for that thread can be, and nothing else is
//! shared.

use super::pair::{bodies, meet, pair_by, Body, Way};
use super::{Conflict, Options};
use crate::build::Shape;
use glam::DVec3;
use kangal_kernel::brep::Solid;
use kangal_kernel::hlr::ThreadCylinder;
use kangal_kernel::interrupt::Check;
use kangal_kernel::surface::Surface;
use kangal_kernel::tess::tessellate;

/// The threads of the parts a product's view shows, each in the frame of the
/// product, with the part it is on (`product::part_id`).
pub type Threads = Vec<(u64, ThreadCylinder)>;

/// Axes further from parallel than this belong to two things: half a degree.
const TURNED: f64 = 0.5 * std::f64::consts::PI / 180.0;
/// Axes further apart than this, mm, as well.
const BESIDE: f64 = 0.05;
/// How deep a 60 degree thread is on one side, in pitches: 5/8 of the full
/// triangle, whose height is 0.8660 pitches.
const DEPTH_60: f64 = 0.5413;
/// The same of the 55 degree pipe thread. It is asked for only where both
/// sides say that they have the same thread.
const DEPTH_55: f64 = 0.6404;
/// A hole drilled this much narrower than that is still one for the thread, mm.
const DRILLED: f64 = 0.05;
/// Diameters and pitches nearer than this are the same, mm.
const SAME: f64 = 1e-3;

/// The space between a hole and the screw in it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Ring {
    origin: DVec3,
    axis: DVec3,
    hole: f64,
    screw: f64,
}

/// Where a screw of one part may stand in a hole of the other.
pub(super) fn rings(a: (&[Body], &[ThreadCylinder]), b: (&[Body], &[ThreadCylinder])) -> Vec<Ring> {
    let mut out = of(a.1, b);
    out.extend(of(b.1, a));
    out
}

fn of(screws: &[ThreadCylinder], (bodies, own): (&[Body], &[ThreadCylinder])) -> Vec<Ring> {
    let mut out = Vec::new();
    for s in screws.iter().filter(|s| !s.internal) {
        let Some(axis) = s.axis.try_normalize() else {
            continue;
        };
        let middle = s.origin + axis * (0.5 * s.length);
        let on_axis = |origin: DVec3, dir: DVec3| {
            let Some(dir) = dir.try_normalize() else {
                return false;
            };
            let to = middle - origin;
            dir.cross(axis).length() <= TURNED.sin()
                && (to - dir * to.dot(dir)).length() <= BESIDE + 1e-9
        };
        let mates = own.iter().filter(|t| t.internal);
        let mates: Vec<_> = mates.filter(|t| on_axis(t.origin, t.axis)).collect();
        let same = |t: &&ThreadCylinder| {
            (t.diameter - s.diameter).abs() <= SAME && (t.pitch - s.pitch).abs() <= SAME
        };
        // A hole with another thread takes no such screw.
        if !mates.is_empty() && !mates.iter().any(same) {
            continue;
        }
        let deep = if mates.is_empty() { DEPTH_60 } else { DEPTH_55 };
        let screw = 0.5 * s.diameter;
        for face in bodies.iter().flat_map(|b| &b.solid.faces) {
            let Surface::Cylinder(c) = &face.surface else {
                continue;
            };
            let crossing = screw - c.radius;
            let fits = crossing > 0.0 && crossing <= deep * s.pitch + DRILLED;
            if fits && on_axis(c.frame.origin, c.frame.z) {
                out.push(Ring {
                    origin: middle,
                    axis,
                    hole: c.radius,
                    screw,
                });
            }
        }
    }
    out
}

/// Where a screw of one of the parts `a` and `b` of the view stands in a hole
/// of the other.
pub(crate) fn rings_of(shapes: &[Shape], all: &Threads, a: u64, b: u64) -> Vec<Ring> {
    let (of_a, of_b) = (on_part(all, a), on_part(all, b));
    if of_a.is_empty() && of_b.is_empty() {
        return Vec::new();
    }
    let (in_a, in_b) = (bodies(shapes, a), bodies(shapes, b));
    rings((&in_a, &of_a), (&in_b, &of_b))
}

/// How much wider than its hole a screw of one of the parts is drawn in the
/// other, on one side; 0 where there is none.
pub fn thread_wall(shapes: &[Shape], all: &Threads, a: u64, b: u64) -> f64 {
    let rings = rings_of(shapes, all, a, b);
    rings.iter().map(|r| r.screw - r.hole).fold(0.0, f64::max)
}

impl Ring {
    /// Does its axis run along `d`, a unit direction?
    pub(crate) fn along(&self, d: DVec3) -> bool {
        self.axis.cross(d).length() <= TURNED.sin()
    }

    /// Is `p` between the hole and the screw, looked at along the axis?
    pub(crate) fn has(&self, p: DVec3) -> bool {
        let to = p - self.origin;
        let far = (to - self.axis * to.dot(self.axis)).length();
        far <= self.screw + 0.01 + BESIDE && far >= 0.98 * self.hole - 0.01 - BESIDE
    }

    /// Does the ring hold this triangle? The chords of round faces run a
    /// little inside of them, and the two axes may stand apart by a little.
    fn holds(&self, t: &[DVec3; 3]) -> bool {
        let flat = t.map(|p| {
            let to = p - self.origin;
            to - self.axis * to.dot(self.axis)
        });
        let far = flat.iter().map(|p| p.length()).fold(0.0, f64::max);
        far <= self.screw + 0.01 + BESIDE && nearest(&flat) >= 0.98 * self.hole - 0.01 - BESIDE
    }
}

/// How near a triangle in a plane through the origin comes to the origin.
/// One seen on its edge is a line.
fn nearest(t: &[DVec3; 3]) -> f64 {
    let edge = |i: usize| (t[i], t[(i + 1) % 3]);
    let turns: [DVec3; 3] = std::array::from_fn(|i| edge(i).0.cross(edge(i).1));
    let area = (turns[0] + turns[1] + turns[2]).length();
    let inside = area > 1e-12
        && turns[0].dot(turns[1]) >= 0.0
        && turns[1].dot(turns[2]) >= 0.0
        && turns[2].dot(turns[0]) >= 0.0;
    if inside {
        return 0.0;
    }
    let to_edge = |i: usize| {
        let (p, q) = edge(i);
        let along = q - p;
        let long = along.length_squared();
        let at = if long > 0.0 {
            (-p.dot(along) / long).clamp(0.0, 1.0)
        } else {
            0.0
        };
        (p + along * at).length()
    };
    (0..3).map(to_edge).fold(f64::INFINITY, f64::min)
}

/// The threads of part `part`.
pub(crate) fn on_part(all: &Threads, part: u64) -> Vec<ThreadCylinder> {
    let own = all.iter().filter(|t| t.0 == part);
    own.map(|t| t.1).collect()
}

/// What two parts do, a screw in its thread left out; `true`: it was.
pub(super) fn pair_in_threads(
    a: (&[Body], &[ThreadCylinder]),
    b: (&[Body], &[ThreadCylinder]),
    o: &Options,
    late: Option<&Check>,
) -> (Option<Conflict>, bool) {
    pair_in_threads_by(a, b, o, &|a, b, limits| meet(a, b, limits, late))
}

/// [`pair_in_threads`], the bodies looked at by `way`.
pub(super) fn pair_in_threads_by(
    a: (&[Body], &[ThreadCylinder]),
    b: (&[Body], &[ThreadCylinder]),
    o: &Options,
    way: Way,
) -> (Option<Conflict>, bool) {
    let row = pair_by(a.0, b.0, o, way);
    let common = row.as_ref().map_or(&[][..], |r| &r.common);
    if common.is_empty() || (a.1.is_empty() && b.1.is_empty()) {
        return (row, false);
    }
    match is_thread(common, &rings(a, b)) {
        true => (None, true),
        false => (row, false),
    }
}

/// Is all that the two parts share, `common`, thread? What a screw longer
/// than its hole shares below the hole reaches to the axis, what one beside
/// its hole shares lies outside of it: neither is.
pub(super) fn is_thread(common: &[Solid], rings: &[Ring]) -> bool {
    !common.is_empty()
        && !rings.is_empty()
        && common.iter().all(|s| {
            let mesh = tessellate(s);
            let mut all = mesh.tris.iter();
            !mesh.tris.is_empty() && all.all(|t| rings.iter().any(|r| r.holds(&t.p)))
        })
}

#[cfg(test)]
#[path = "thread_tests.rs"]
mod tests;

// SPDX-License-Identifier: AGPL-3.0-or-later
//! The minimum distance of two parts, for Distance Analysis and Distance in
//! Motion: exact, or by their triangles with the accuracy of that when the
//! kernel refuses them (docs/design/clash.md).

use super::by_triangles::Limits;
use super::pair::{bodies, meet, Body, Met};
use crate::build::Shape;
use crate::clash_mesh;
use glam::DVec3;
use kangal_kernel::geom::Mesh;
use kangal_kernel::transform::Transform;

/// What Distance Analysis finds between two parts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gap {
    /// The minimum distance, mm; 0 when the parts touch or overlap.
    pub distance: f64,
    /// The closest points (on the first part, on the second); `None` when
    /// the parts overlap (no single pair of points tells it).
    pub points: Option<(DVec3, DVec3)>,
    pub overlap: bool,
    /// How far off the distance may be, mm, when it was measured on the
    /// triangles of the parts; `None`: it is exact.
    pub accuracy: Option<f64>,
}

impl Gap {
    /// The nearer of two gaps, its accuracy such that it covers the other
    /// one as well: that may be the nearer in truth.
    #[must_use]
    pub fn nearer(self, other: Gap) -> Gap {
        let (near, far) = match other.distance < self.distance {
            true => (other, self),
            false => (self, other),
        };
        let open = near.distance - (far.distance - far.accuracy.unwrap_or(0.0));
        let accuracy = match near.accuracy {
            Some(off) => Some(off.max(open)),
            None => (open > 0.0).then_some(open),
        };
        Gap { accuracy, ..near }
    }
}

/// The minimum distance between parts `a` and `b` (`parts_below` ids): the
/// exact face-to-face distance of their solids, the triangles' for an
/// imported mesh. `None` when either has nothing solid shown.
pub fn min_distance(shapes: &[Shape], a: u64, b: u64) -> Option<Gap> {
    nearest(&bodies(shapes, a), &bodies(shapes, b))
}

/// [`min_distance`] with each part moved from where the view has it.
pub fn min_distance_moved(
    shapes: &[Shape],
    (a, to_a): (u64, &Transform),
    (b, to_b): (u64, &Transform),
) -> Option<Gap> {
    // Only `b` is moved, as `a` sees it.
    let seen = to_b.then(&to_a.inverse());
    let moved: Vec<Body> = bodies(shapes, b).iter().map(|x| x.moved(&seen)).collect();
    let gap = nearest(&bodies(shapes, a), &moved)?;
    let points = gap.points.map(|(p, q)| (to_a.point(p), to_a.point(q)));
    Some(Gap { points, ..gap })
}

/// They go into each other.
const OVERLAP: Gap = Gap {
    distance: 0.0,
    points: None,
    overlap: true,
    accuracy: None,
};

fn apart((distance, a, b): (f64, DVec3, DVec3)) -> Gap {
    Gap {
        distance,
        points: Some((a, b)),
        overlap: false,
        accuracy: None,
    }
}

/// The gap of two bodies that do `met`, told with `accuracy`.
fn told(met: Met, accuracy: Option<f64>, reach: f64) -> Option<Gap> {
    let gap = match met {
        // Shared by less than the triangles can tell: they touch there.
        Met::Common {
            thick,
            points: Some(at),
            ..
        } if accuracy.is_some_and(|off| thick <= off) => apart((0.0, at.0, at.0)),
        Met::Common { .. } => OVERLAP,
        Met::Apart(near) => apart(near?),
        // All that is known: some of their corners are so near.
        Met::Open(_) => {
            return Some(Gap {
                distance: reach,
                points: None,
                overlap: false,
                accuracy: Some(reach),
            })
        }
    };
    Some(Gap { accuracy, ..gap })
}

fn nearest(ba: &[Body], bb: &[Body]) -> Option<Gap> {
    let mut best: Option<Gap> = None;
    for sa in ba {
        for sb in bb {
            // An upper bound from the tessellations' corners.
            let reach = corner_gap(&sa.mesh, &sb.mesh) + 1.0;
            let gap = if sa.triangles_only || sb.triangles_only {
                let m = clash_mesh::meet(&sa.mesh, &sb.mesh, reach, true, true);
                if m.crossing {
                    Some(OVERLAP)
                } else {
                    m.nearest.map(apart)
                }
            } else {
                let limits = Limits {
                    band: 0.0,
                    clearance: None,
                    reach,
                    time: Some(super::PAIR_LIMIT),
                };
                let late = super::run::within(super::PAIR_LIMIT * super::run::ALONE);
                let met = meet(sa, sb, &limits, late.as_ref());
                met.and_then(|(met, accuracy)| told(met, accuracy, reach))
            };
            if let Some(g) = gap {
                best = Some(best.map_or(g, |b| b.nearer(g)));
            }
        }
    }
    best
}

/// The least distance between some corners of `a` and of `b`, spread over
/// each: at least the true minimum distance of the surfaces, and near it.
fn corner_gap(a: &Mesh, b: &Mesh) -> f64 {
    const MOST: usize = 1500;
    let corners = |m: &Mesh| -> Vec<DVec3> {
        let step = m.tris.len().div_ceil(MOST).max(1);
        m.tris.iter().step_by(step).map(|t| t.p[0]).collect()
    };
    let (pa, pb) = (corners(a), corners(b));
    let mut best = f64::INFINITY;
    for p in &pa {
        for q in &pb {
            best = best.min(p.distance_squared(*q));
        }
    }
    best.sqrt()
}

#[cfg(test)]
mod tests {
    use super::super::by_triangles::{judged, Ask};
    use super::super::pair::tests::ring_and_disc;
    use super::*;

    #[test]
    fn the_nearer_of_two_gaps_covers_the_other_one() {
        let gap = |d: f64, accuracy: Option<f64>| Gap {
            accuracy,
            ..apart((d, DVec3::ZERO, DVec3::X))
        };
        let least = gap(0.5, None).nearer(gap(0.52, Some(0.04)));
        assert_eq!(least.distance, 0.5);
        assert!((least.accuracy.unwrap() - 0.02).abs() < 1e-12);
        let clear = gap(0.9, Some(0.04)).nearer(gap(0.5, None));
        assert_eq!((clear.distance, clear.accuracy), (0.5, None));
    }

    #[test]
    fn a_distance_told_by_triangles_says_its_accuracy_and_keeps_it() {
        for (r, distance, overlap) in [(130.9, 0.9, false), (129.0, 0.0, true)] {
            let [ring, disc] = ring_and_disc(r);
            let limits = Limits {
                band: 0.0,
                clearance: None,
                reach: 5.0,
                time: None,
            };
            let found = judged(&ring, &disc, &limits, Ask::Long, None).unwrap();
            let (met, off) = (found.met, found.off);
            let gap = told(met, Some(off), 5.0).unwrap();
            let off = gap.accuracy.expect("not exact");
            assert_eq!(gap.overlap, overlap, "{gap:?}");
            assert!(off > 0.0 && off < 0.2, "{gap:?}");
            assert!((gap.distance - distance).abs() <= off, "{gap:?}");
            // The exact way says nothing of one.
            let exact = nearest(&[ring], &[disc]).unwrap();
            assert_eq!((exact.accuracy, exact.overlap), (None, overlap));
        }
    }
}

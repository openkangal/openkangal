// SPDX-License-Identifier: AGPL-3.0-or-later
//! What of a cloud strikes the bodies, by the tubes between its drops.

use super::Icing;
use crate::flow::case::Stream;
use crate::flow::compute::FlowRoom;
use crate::flow::PER_MM;
use crate::{AnalysisError, Watch};
use glam::DVec3;
use kangal_flow::{EvenWalls, Flight, Flow, Particle, Place, Sizes, Strike, TrackEnd, Tracks};
use kangal_ice::{tubes, Drop, Mark, Net, DROP};

/// Meshes of the net over the shorter side of the front, and in all at most.
const ACROSS: f64 = 40.0;
const MESHES: f64 = 20_000.0;
/// How often a tube at the end of the catch is cut in four: of one size, and of several.
const CUTS: [u32; 2] = [5, 3];
/// Sizes a cloud is told in, each the same mass.
const CLASSES: usize = 7;
/// The net stands so many sizes of the bodies before them, or where the room ends.
const BEFORE: f64 = 5.0;
/// A part of a cell: places water is spread to lie no farther apart.
const CLOSE: f64 = 0.5;
const MICRO: f64 = 1e-6;

/// The area of the stream whose water strikes each piece of the boundary, m².
pub(super) struct Caught {
    pub on: Vec<f64>,
    /// Some struck beyond the rim of the net, or at a place without a piece.
    pub missing: bool,
}

/// The sizes the cloud is told in, m.
pub(super) fn sizes(own: &Icing) -> Vec<f64> {
    let Some(evenness) = own.evenness else {
        return vec![own.diameter * MICRO];
    };
    // Half of the mass is coarser than the size typed.
    let law = Sizes {
        middle: own.diameter / std::f64::consts::LN_2.powf(1.0 / evenness),
        evenness,
        least: 0.0,
        most: f64::INFINITY,
    };
    let mut all = law.of(CLASSES, 0);
    all.sort_by(f64::total_cmp);
    all.into_iter().map(|d| d * MICRO).collect()
}

/// The net before the bodies, before its cuts are known.
fn net(of: &FlowRoom, way: DVec3) -> Net {
    let ways: [DVec3; 2] = way.any_orthonormal_pair().into();
    let nodes = || of.skins.nodes.iter().map(|p| *p * PER_MM);
    let along = |d: DVec3| {
        nodes()
            .map(|p| p.dot(d))
            .fold([f64::MAX, f64::MIN], |e, x| [e[0].min(x), e[1].max(x)])
    };
    let ends = ways.map(along);
    let long = ends.map(|e| (e[1] - e[0]).max(f64::MIN_POSITIVE));
    let deep = along(way);
    let size = long[0].max(long[1]).max(deep[1] - deep[0]);
    let step = (long[0].min(long[1]) / ACROSS).max((long[0] * long[1] / MESHES).sqrt());
    let middle = ways[0] * (0.5 * (ends[0][0] + ends[0][1]))
        + ways[1] * (0.5 * (ends[1][0] + ends[1][1]))
        + way * deep[0];
    // As far as the room of the fluid goes, seen from every corner of the front.
    let mesh = &of.region.mesh;
    let cells = &mesh.centre[..mesh.fluid];
    let low = cells.iter().fold(DVec3::MAX, |a, p| a.min(*p));
    let high = cells.iter().fold(DVec3::MIN, |a, p| a.max(*p));
    let mut back = BEFORE * size;
    for (a, b) in [(0, 0), (0, 1), (1, 0), (1, 1)] {
        let corner = ways[0] * ends[0][a] + ways[1] * ends[1][b] + way * deep[0];
        let corner = corner.clamp(low, high);
        for k in 0..3 {
            let to = if way[k] > 0.0 { low[k] } else { high[k] };
            if way[k].abs() > 1e-9 {
                back = back.min((corner[k] - to) / way[k]);
            }
        }
    }
    let half = long.map(|l| (0.55 * l / step).ceil() as i64);
    Net {
        middle: middle - way * (0.98 * back.max(0.0)),
        ways,
        step,
        low: half.map(|n| -n),
        high: half,
        cuts: 0,
    }
}

pub(super) fn caught(
    of: &FlowRoom,
    flow: &Flow,
    own: &Icing,
    stream: &Stream,
    watch: &mut Watch,
) -> Result<Caught, AnalysisError> {
    let mesh = &of.region.mesh;
    let tracks = Tracks::new(mesh, flow);
    let speed = stream.velocity.length();
    let way = stream.velocity / speed;
    let mirror = stream.mirror.map(Place::Side);
    let strike = move |place: Place| match Some(place) == mirror {
        true => Strike::Bounces {
            square: 1.0,
            along: 1.0,
        },
        false => Strike::Sticks,
    };
    let flight = Flight {
        fluid: of.case.fluid,
        // Beside a wall they throw drops where in truth none go.
        eddies: None,
        strike: &strike,
        seed: 0,
    };
    let sizes = sizes(own);
    let part = 1.0 / sizes.len() as f64;
    let mut out = Caught {
        on: vec![0.0; mesh.bounds.len()],
        missing: false,
    };
    let net = Net {
        cuts: CUTS[usize::from(sizes.len() > 1)],
        ..net(of, way)
    };
    let bodies = of.rows.count();
    let walls = EvenWalls::new(mesh, |w| w < bodies);
    for size in sizes {
        if (watch.stopped)() {
            return Err(AnalysisError::Stopped);
        }
        let drop = Particle {
            diameter: size,
            density: DROP,
            gravity: DVec3::ZERO,
        };
        let mut fly = |all: &[DVec3]| -> Vec<Drop> {
            let ways = tracks.flights(all.len(), &flight, |k| (all[k], drop));
            let ended = |(start, t): (&DVec3, &kangal_flow::Track)| Drop {
                mark: match (t.end, t.points.last()) {
                    (TrackEnd::At(Place::Wall(skin)), Some(at)) if skin < bodies => {
                        Some(Mark { at: *at, skin })
                    }
                    _ => None,
                },
                square: tracks.velocity(*start).dot(way) / speed,
            };
            all.iter().zip(&ways).map(ended).collect()
        };
        let made = tubes(net, &mut fly);
        out.missing |= made.cut_off;
        for patch in &made.patches {
            let cell = (walls.wide(patch.skin, patch.corners[0])).unwrap_or(net.step);
            let size = CLOSE * cell.max(0.1 * net.step);
            let apart = patch.apart(size);
            patch.spread(size, &mut |p, area| {
                let mut put = |i: usize, area: f64| out.on[i] += area;
                let laid = walls.lay(patch.skin, p, apart, part * area, &mut put);
                out.missing |= !laid;
            });
        }
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::super::tests::cloud;
    use super::*;

    #[test]
    fn half_of_the_water_is_in_smaller_drops() {
        let mut own = cloud();
        assert!(sizes(&own).len() == 1 && (sizes(&own)[0] / 20e-6 - 1.0).abs() < 1e-12);
        own.evenness = Some(3.0);
        let all = sizes(&own);
        assert_eq!(all.len(), CLASSES);
        assert!((all[CLASSES / 2] / 20e-6 - 1.0).abs() < 1e-9, "{all:?}");
        assert!(all[0] > 0.0 && all[CLASSES - 1] < 60e-6);
    }
}

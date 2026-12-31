// SPDX-License-Identifier: AGPL-3.0-or-later
//! A straight leg of a sweep whose ends are cut on the mitre
//! (docs/design/tubes.md §2): the plane through the corner square to the
//! middle of both directions. The profile goes over the corner by the smallest
//! turn from one direction to the other, so both legs meet the plane in one
//! outline and are glued there like any other two pieces.

use super::{straight, SweepError, JOIN};
use crate::boolean::{intersect, BooleanResult, Operand};
use crate::brep::{EdgeId, FaceId, Solid};
use crate::chamfer::poly::{convex_polyhedron, HalfSpace};
use crate::geom::Plane;
use crate::prism::FaceTag;
use crate::profile::Region;
use glam::DVec3;
use std::collections::HashMap;

/// A corner: its point, and the unit normal of the mitre plane along the
/// travel.
pub(super) type Mitre = (DVec3, DVec3);

/// The leg from the section in `plane`, `length` along the unit `dir`, cut at
/// its start and its end where `cuts` says; `segment` is told when it is too
/// short.
pub(super) fn leg(
    plane: &Plane,
    regions: &[Region],
    dir: DVec3,
    length: f64,
    cuts: [Option<Mitre>; 2],
    segment: usize,
) -> Result<(Solid, Vec<FaceTag>), SweepError> {
    let loops = regions
        .iter()
        .flat_map(|r| std::iter::once(&r.outer).chain(&r.holes));
    let probes: Vec<DVec3> = loops
        .flat_map(|l| l.outline())
        .map(|p| plane.point(p, 0.0))
        .collect();
    let middle = probes.iter().sum::<DVec3>() / probes.len() as f64;
    let across = |p: DVec3| {
        let d = p - middle;
        (d - dir * d.dot(dir)).length()
    };
    let wide = probes.iter().map(|p| across(*p)).fold(0.0, f64::max);
    let spare = 1.0 + wide;
    // Where the line of an outline point meets the ends, along `dir`.
    let mut ends = [0.0f64, length];
    for &p in &probes {
        let at = |cut: Option<Mitre>, else_at: f64| match cut {
            Some((c, m)) => (c - p).dot(m) / dir.dot(m),
            None => else_at,
        };
        let (from, to) = (at(cuts[0], 0.0), at(cuts[1], length));
        if to - from <= JOIN {
            return Err(SweepError::ShortLeg { segment });
        }
        ends = [ends[0].min(from), ends[1].max(to)];
    }
    if cuts[0].is_some() {
        ends[0] -= spare;
    }
    if cuts[1].is_some() {
        ends[1] += spare;
    }
    let from = Plane {
        origin: plane.origin + dir * ends[0],
        ..*plane
    };
    let (long, tags) = straight(&from, regions, dir, ends[1] - ends[0]);
    // The room between the two planes, wider than the leg.
    let side = dir.any_orthonormal_vector();
    let other = dir.cross(side);
    let tilt = probes
        .iter()
        .map(|p| (*p - middle).dot(dir).abs())
        .fold(0.0, f64::max);
    let mut planes = vec![
        match cuts[0] {
            Some((c, m)) => HalfSpace::through(c, -m),
            None => HalfSpace::through(middle + dir * (ends[0] - tilt - spare), -dir),
        },
        match cuts[1] {
            Some((c, m)) => HalfSpace::through(c, m),
            None => HalfSpace::through(middle + dir * (ends[1] + tilt + spare), dir),
        },
    ];
    for n in [side, -side, other, -other] {
        planes.push(HalfSpace::through(middle + n * (wide + spare), n));
    }
    let failed = || SweepError::Unsupported("the leg cannot be cut on the mitre");
    let center = middle + dir * (ends[0] + ends[1]) / 2.0;
    // Room for the tips the planes make at the corners of that box.
    let size = (ends[1] - ends[0]) + 12.0 * (wide + spare) + tilt;
    let (room, which) = convex_polyhedron(&planes, center, size).ok_or_else(failed)?;
    let (solid, history) = match intersect(&long, &room).map_err(|_| failed())? {
        BooleanResult::Solid { solid, history } => (solid, history),
        BooleanResult::Empty => return Err(SweepError::ShortLeg { segment }),
    };
    // What every face was; the cut ones are the caps of the region they close.
    let mut out: Vec<Option<FaceTag>> = Vec::with_capacity(solid.faces.len());
    let mut caps: Vec<(FaceId, usize)> = Vec::new();
    for (f, origin) in history.faces.iter().enumerate() {
        match origin.source.operand {
            Operand::A => out.push(Some(tags[origin.source.face].clone())),
            Operand::B => {
                let plane = which[origin.source.face];
                if plane > 1 {
                    return Err(failed());
                }
                caps.push((f, plane));
                out.push(None);
            }
        }
    }
    let mut beside: HashMap<EdgeId, Vec<FaceId>> = HashMap::new();
    for (f, face) in solid.faces.iter().enumerate() {
        for ce in face.loops.iter().flatten() {
            beside.entry(ce.edge).or_default().push(f);
        }
    }
    for (f, end) in caps {
        let edges = solid.faces[f].loops.iter().flatten();
        let curve = edges
            .flat_map(|ce| &beside[&ce.edge])
            .find_map(|&g| match &out[g] {
                Some(FaceTag::Side { curve }) => Some(*curve),
                _ => None,
            });
        let curve = curve.ok_or_else(failed)?;
        let holds = |r: &&Region| {
            let mut loops = std::iter::once(&r.outer).chain(&r.holes);
            loops.any(|l| l.src.contains(&curve))
        };
        let outer = regions.iter().find(holds).ok_or_else(failed)?;
        let outer = outer.outer.src.clone();
        out[f] = Some(match end {
            0 => FaceTag::StartCap { outer },
            _ => FaceTag::EndCap { outer },
        });
    }
    let tags = out.into_iter().collect::<Option<Vec<_>>>();
    Ok((solid, tags.ok_or_else(failed)?))
}

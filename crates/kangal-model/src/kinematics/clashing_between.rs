// SPDX-License-Identifier: AGPL-3.0-or-later
//! Clashes in Motion that also asks what happens between the steps
//! (docs/design/kinematics.md, "Between two steps").

use super::between::{Look, Placed, Seen};
use super::clashing::{border, clashing, close_of, deepest, Stretch};
use super::range::{go_on, moved, Position};
use crate::asm_flexible::AsBuilt;
use crate::clash::{depth_moved, min_distance_moved, parts_below, DEFAULT_SAG};
use crate::product::{part_of, root_item, ComponentId, Product};
use crate::progress;
use glam::DVec3;
use kangal_kernel::parallel;
use kangal_kernel::transform::Transform;

/// A part of the view: the component the mechanism carries it with, and its box.
struct Part {
    id: u64,
    by: Option<ComponentId>,
    size: (DVec3, DVec3),
}

fn parts(p: &Product, built: &AsBuilt, carried: &[ComponentId]) -> Vec<Part> {
    let below: Vec<(ComponentId, Vec<u64>)> =
        carried.iter().map(|c| (*c, built.parts(p, *c))).collect();
    let all = parts_below(p, built.shapes, root_item().0).into_iter();
    all.filter_map(|id| {
        let own = built.shapes.iter().filter(|s| part_of(s.feature) == id);
        let boxes = own.filter_map(|s| s.mesh.bounds());
        Some(Part {
            id,
            by: below.iter().find(|b| b.1.contains(&id)).map(|b| b.0),
            size: boxes.reduce(|(lo, hi), (l, h)| (lo.min(l), hi.max(h)))?,
        })
    })
    .collect()
}

/// [`clashing`], and what begins and ends between two of the `positions`; with
/// it how many stretches between two steps were left open, too much to look at.
/// `None`: stopped.
pub fn clashing_between(
    p: &Product,
    built: &AsBuilt,
    i: usize,
    positions: &[Position],
) -> Option<(Vec<Stretch>, usize)> {
    let mut out = clashing(p, built, i, positions)?;
    let operation = progress::current();
    let first = &positions.first()?.machine;
    let close = close_of(first, i)?;
    let carried: Vec<ComponentId> = first.placements().iter().map(|c| c.0).collect();
    let parts = parts(p, built, &carried);
    // Two that one component carries, or none, stay to each other as they are.
    let pairs: Vec<(&Part, &Part)> = (parts.iter().enumerate())
        .flat_map(|(k, a)| parts[k + 1..].iter().map(move |b| (a, b)))
        .filter(|(a, b)| a.by != b.by)
        .collect();
    let mut open = 0;
    for (n, &(a, b)) in pairs.iter().enumerate() {
        if !go_on(operation.as_deref(), n, pairs.len()) {
            return None;
        }
        let names = (a.id.min(b.id), a.id.max(b.id));
        // From the last step before it, as a mechanism goes on from where it is.
        let place = |k: usize, v: f64| -> Placed {
            let mut m = positions[k].machine.clone();
            if v != positions[k].value {
                m.drive(i, v, None);
            }
            [a.by, b.by].map(|c| c.map_or_else(Transform::identity, |c| moved(built, &m, c)))
        };
        let gap = |at: &Placed| {
            let gap = min_distance_moved(built.shapes, (a.id, &at[0]), (b.id, &at[1]));
            gap.map_or(0.0, |g| (g.distance - g.accuracy.unwrap_or(0.0)).max(0.0))
        };
        let depth = |at: &Placed| {
            let (one, two) = ((a.id, &at[0]), (b.id, &at[1]));
            depth_moved(built.shapes, built.threads, one, two, DEFAULT_SAG)
        };
        let met: Vec<[f64; 2]> = (out.iter())
            .filter(|s| s.parts == names)
            .map(|s| [s.from, s.to])
            .collect();
        let seen = parallel::map(positions.len() - 1, |k| {
            let (from, to) = (positions[k].value, positions[k + 1].value);
            // Where a step has met it, its borders are known already.
            if met.iter().any(|m| m[0] <= to && m[1] >= from) {
                return Seen::Clear;
            }
            let look = Look {
                boxes: [a.size, b.size],
                band: 2.0 * DEFAULT_SAG,
                place: &|v| place(k, v),
                gap: &gap,
                depth: &depth,
            };
            look.between(from, to)
        });
        open += seen.iter().filter(|s| **s == Seen::Open).count();
        for (k, seen) in seen.into_iter().enumerate() {
            let Seen::Clash(v, deep) = seen else {
                continue;
            };
            let at = |v: f64| depth(&place(k, v));
            let crosses = &mut |v: f64| at(v).is_some();
            let from = border(positions[k].value, v, close, crosses);
            let to = border(positions[k + 1].value, v, close, crosses);
            let deepest = deepest(&[(v, deep)], [from, to], &mut |v| at(v).unwrap_or(0.0));
            out.push(Stretch {
                parts: names,
                from,
                to,
                open: [false; 2],
                deepest,
            });
        }
    }
    out.sort_by(|a, b| a.parts.cmp(&b.parts).then(a.from.total_cmp(&b.from)));
    Some((out, open))
}

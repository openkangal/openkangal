// SPDX-License-Identifier: AGPL-3.0-or-later
//! How a shield came out of an impact: held, bulged, torn or through
//! (docs/design/impact-cases.md, "Shields").
//!
//! A place of what flew is through when its way crossed the shield as it was,
//! and the shield as it is now no longer lies ahead of it: in front of a dent
//! it still does. Pieces that came off the shield are not the shield any
//! more: a plug is pushed along in front of what goes through.

use super::{values, KILO};
use crate::analysis::{ShieldHole, ShieldValues, ShieldVerdict, Shielding};
use glam::DVec3;
use kangal_analysis::structure::impact::{Ending, ImpactResult, ImpactStep};
use kangal_analysis::structure::{skin_of, BodyRange};
use kangal_analysis::Meshed;
use kangal_kernel::geom::{ray_triangle, Ray, Tri};

/// More plastic strain than this is a lasting change of shape, as 0.2 % is
/// where metals are said to yield.
const LASTING: f64 = 0.002;
/// What flew is through when so much of a body is.
const MOST_OF_IT: f64 = 0.5;
/// Stress that rose by more than this part says something reached it.
const TOUCHED: f64 = 0.01;
/// So many places of a body say where it is.
const PLACES: usize = 400;
/// Over the last tenth of the time, less than this part of the energy at the
/// start was taken: the blow is over.
const LAST: f64 = 0.9;
const LITTLE: f64 = 0.01;

/// The outside of the shield, at one time.
struct Wall(Vec<Tri>);

impl Wall {
    fn of(triangles: &[[u32; 3]], range: &BodyRange, at: impl Fn(usize) -> DVec3) -> Wall {
        let own = triangles
            .iter()
            .filter(|t| range.nodes.contains(&(t[0] as usize)));
        let made = own.map(|t| {
            let p = t.map(|n| at(n as usize));
            let normal = (p[1] - p[0]).cross(p[2] - p[0]).normalize_or_zero();
            Tri { p, normal, face: 0 }
        });
        Wall(made.collect())
    }

    /// The largest piece that hangs together, by its surface.
    fn largest_piece(
        triangles: &[[u32; 3]],
        range: &BodyRange,
        at: impl Fn(usize) -> DVec3,
    ) -> Wall {
        let first = range.nodes.start;
        let mut roots: Vec<usize> = (0..range.nodes.len()).collect();
        let inside = |t: &&[u32; 3]| range.nodes.contains(&(t[0] as usize));
        let own: Vec<[u32; 3]> = triangles.iter().filter(inside).copied().collect();
        for t in &own {
            let [a, b, c] = t.map(|n| root(&mut roots, n as usize - first));
            roots[b] = a;
            let c = root(&mut roots, c);
            roots[c] = a;
        }
        let mut surface = vec![0.0; roots.len()];
        let piece: Vec<usize> = (own.iter())
            .map(|t| {
                let p = t.map(|n| at(n as usize));
                let r = root(&mut roots, t[0] as usize - first);
                surface[r] += (p[1] - p[0]).cross(p[2] - p[0]).length();
                r
            })
            .collect();
        let most = (0..surface.len()).max_by(|a, b| surface[*a].total_cmp(&surface[*b]));
        let kept = own.iter().zip(&piece).filter(|t| Some(*t.1) == most);
        let kept: Vec<[u32; 3]> = kept.map(|t| *t.0).collect();
        Wall::of(&kept, range, at)
    }

    /// Does the straight way of length `far` from `origin` meet it?
    fn is_met(&self, origin: DVec3, way: DVec3, far: f64) -> bool {
        let ray = Ray { origin, dir: way };
        let mut hits = self.0.iter().filter_map(|t| ray_triangle(&ray, t));
        hits.any(|d| d <= far)
    }
}

/// The node that stands for the piece of node `n`.
fn root(roots: &mut [usize], mut n: usize) -> usize {
    while roots[n] != n {
        roots[n] = roots[roots[n]];
        n = roots[n];
    }
    n
}

/// The part of the places that went from `from` to `to` through `before` and
/// have nothing of `now` ahead. `way`: of all of them together.
fn passed(places: &[[DVec3; 2]], way: DVec3, before: &Wall, now: &Wall) -> f64 {
    if places.is_empty() || way == DVec3::ZERO {
        return 0.0;
    }
    let through = |[from, to]: &&[DVec3; 2]| {
        let own = *to - *from;
        let far = own.length();
        far > 0.0 && before.is_met(*from, own / far, far) && !now.is_met(*to, way, f64::INFINITY)
    };
    places.iter().filter(through).count() as f64 / places.len() as f64
}

/// The verdict of the numbers.
fn verdict(v: &ShieldValues) -> ShieldVerdict {
    if v.passed >= MOST_OF_IT {
        ShieldVerdict::Through
    } else if v.broken > 0.0 {
        ShieldVerdict::Torn
    } else if v.strain > LASTING {
        ShieldVerdict::Bulged
    } else {
        ShieldVerdict::Held
    }
}

/// Was hardly anything taken for good any more at the end?
fn is_over(r: &ImpactResult) -> bool {
    let whole = matches!(r.ending, Ending::Complete | Ending::Left);
    let Some((first, last)) = r.history.first().zip(r.history.last()) else {
        return false;
    };
    let late = r.history.iter().find(|h| h.time >= LAST * last.time);
    let taken = |h: &kangal_analysis::structure::impact::HistoryPoint| {
        h.energies.plastic + h.energies.friction + h.energies.broken
    };
    let more = taken(last) - late.map_or(0.0, taken);
    whole && more <= LITTLE * first.energies.kinetic
}

/// The largest part of a body that flew which is on the other side of body
/// `shield`.
fn largest_part(
    s: &ImpactStep,
    on: &[&Meshed],
    shield: usize,
    flying: &[bool],
    there: &[bool],
) -> f64 {
    let start = skin_of(on);
    let own = &start.bodies[shield];
    let moved = |n: usize| start.nodes[n] + s.field.displacement[n];
    let before = Wall::of(&start.triangles, own, |n| start.nodes[n]);
    let now = Wall::largest_piece(&s.field.skin, own, moved);
    let bodies = start.bodies.iter().zip(flying).filter(|b| *b.1);
    let parts = bodies.map(|(body, _)| {
        let left: Vec<usize> = body.nodes.clone().filter(|n| there[*n]).collect();
        let each = left.iter().step_by(left.len() / PLACES + 1);
        let places: Vec<[DVec3; 2]> = each.map(|n| [start.nodes[*n], moved(*n)]).collect();
        let way: DVec3 = places.iter().map(|[from, to]| *to - *from).sum();
        passed(&places, way.normalize_or_zero(), &before, &now)
    });
    parts.fold(0.0, kangal_field::larger)
}

/// How body `b` came out of it; `None` when nothing reached it.
fn one(
    r: &ImpactResult,
    on: &[&Meshed],
    (b, name): (usize, &str),
    flying: &[bool],
) -> Option<ShieldValues> {
    let (first, last) = (r.steps.first()?, r.steps.last()?);
    let own = r.bodies[b].nodes.clone();
    // Held against the start: it may have been under load already.
    let more = |n: usize| r.most.von_mises[n] > first.field.von_mises[n] * (1.0 + TOUCHED);
    if !own.clone().any(more) {
        return None;
    }
    let there = values::there(on, &last.whole);
    let largest = |of: &dyn Fn(usize) -> f64| -> f64 {
        let left = own.clone().filter(|n| there[*n]);
        left.map(of).fold(0.0, kangal_field::larger)
    };
    let before: usize = on[..b].iter().map(|m| m.elements()).sum();
    let elements = last.whole.get(before..before + on[b].elements());
    let elements = elements.unwrap_or_default();
    let gone = elements.iter().filter(|w| !**w).count();
    let moved = |n: usize| last.field.displacement[n] - first.field.displacement[n];
    let mut out = ShieldValues {
        name: name.to_owned(),
        verdict: ShieldVerdict::Held,
        bulge: largest(&|n| moved(n).length()),
        strain: largest(&|n| last.plastic_strain[n]),
        broken: gone as f64 / elements.len().max(1) as f64,
        passed: largest_part(last, on, b, flying, &there),
        hole: on[b].hole(elements).map(|h| ShieldHole {
            area: h.area,
            width: h.width,
        }),
        taken: (r.history.last()).map_or(0.0, |h| values::JOULE * h.plastic[b]),
    };
    out.verdict = verdict(&out);
    Some(out)
}

/// How the bodies `shields`, by number and name, came out of it, and what the
/// user should know. No values when nothing reached any. `breaks`: elements
/// could break.
pub(super) fn judged(
    r: &ImpactResult,
    on: &[&Meshed],
    shields: &[(usize, &str)],
    flying: &[bool],
    breaks: bool,
) -> (Option<Shielding>, Vec<String>) {
    let (mut each, mut notes) = (Vec::new(), Vec::new());
    for own in shields {
        match one(r, on, *own, flying) {
            Some(v) => each.push(v),
            None => notes.push(format!(
                "nothing reached {}: when something should, follow it for longer, or look at \
                 the way it goes",
                own.1
            )),
        }
    }
    let Some(end) = r.history.last().filter(|_| !each.is_empty()) else {
        return (None, notes);
    };
    let speeds = end.speed.iter().zip(flying).filter(|s| *s.1);
    let speeds = speeds.map(|(v, _)| DVec3::from_array(*v).length());
    let out = Shielding {
        each,
        left: speeds.fold(0.0, kangal_field::larger) / KILO,
        over: is_over(r),
    };
    if !out.over && out.verdict() != ShieldVerdict::Through {
        notes.push("energy was still taken for good at the end: follow it for longer".into());
    }
    if !breaks {
        notes.push(
            "nothing breaks with these settings, so no shield can tear: type the plastic \
             strain its material breaks at"
                .into(),
        );
    }
    (Some(out), notes)
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A square of 20 across X, `out` along it at its middle.
    fn plate(out: f64, hole: bool) -> Wall {
        let corners = [[-10.0, -10.0], [10.0, -10.0], [10.0, 10.0], [-10.0, 10.0]];
        let at = |c: [f64; 2]| DVec3::new(0.0, c[0], c[1]);
        let middle = DVec3::new(out, 0.0, 0.0);
        let sides = if hole { 0..2 } else { 0..4 };
        Wall(
            sides
                .map(|i| Tri {
                    p: [middle, at(corners[i]), at(corners[(i + 1) % 4])],
                    normal: DVec3::X,
                    face: 0,
                })
                .collect(),
        )
    }

    #[test]
    fn a_dent_is_not_a_hole() {
        let before = plate(0.0, false);
        // Pushed 5 beyond where the plate was, with the plate ahead of it.
        let from = DVec3::new(-20.0, 0.5, 1.0);
        let pushed = [[from, DVec3::new(3.0, 0.5, 1.0)]];
        assert_eq!(passed(&pushed, DVec3::X, &before, &plate(5.0, false)), 0.0);
        // The same place with that part of the plate gone.
        assert_eq!(passed(&pushed, DVec3::X, &before, &plate(5.0, true)), 1.0);
        // It came back, and it went past beside the plate.
        let back = [[from, DVec3::new(-30.0, 0.5, 1.0)]];
        assert_eq!(passed(&back, -DVec3::X, &before, &plate(5.0, false)), 0.0);
        let beside = [[from + 50.0 * DVec3::Y, DVec3::new(30.0, 50.5, 1.0)]];
        assert_eq!(passed(&beside, DVec3::X, &before, &plate(0.0, false)), 0.0);
    }

    /// Two triangles that share an edge, and a small one apart.
    #[test]
    fn a_plug_is_not_the_shield_any_more() {
        let nodes = [
            DVec3::ZERO,
            DVec3::Y,
            DVec3::Z,
            DVec3::new(0.0, 1.0, 1.0),
            DVec3::new(9.0, 0.0, 0.0),
            DVec3::new(9.0, 0.5, 0.0),
            DVec3::new(9.0, 0.0, 0.5),
        ];
        // The shield is the second body: its nodes begin at 3.
        let triangles = [[0, 1, 2], [7, 8, 9], [4, 5, 3], [6, 5, 4]];
        let range = BodyRange {
            nodes: 3..10,
            skin: 1..4,
        };
        let wall = Wall::largest_piece(&triangles, &range, |n| nodes[n - 3]);
        assert_eq!(wall.0.len(), 2);
        assert!(wall.0.iter().all(|t| t.p[0].x == 0.0));
    }

    #[test]
    fn the_worst_that_happened_is_the_verdict() {
        let of = |strain, broken, passed| {
            verdict(&ShieldValues {
                strain,
                broken,
                passed,
                ..ShieldValues::default()
            })
        };
        assert_eq!(of(0.001, 0.0, 0.0), ShieldVerdict::Held);
        assert_eq!(of(0.05, 0.0, 0.0), ShieldVerdict::Bulged);
        assert_eq!(of(0.05, 0.01, 0.2), ShieldVerdict::Torn);
        assert_eq!(of(0.05, 0.01, 0.9), ShieldVerdict::Through);
    }
}

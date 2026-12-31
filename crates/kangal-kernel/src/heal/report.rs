// SPDX-License-Identifier: AGPL-3.0-or-later
//! Healing with its options and a report of what it did
//! (docs/design/gsd-depth.md §4).

use super::smooth::{sharpness, smoothed};
use super::{heal_in, Freedom};
use crate::brep::{EdgeId, Solid};
use crate::gsd_ops::Continuity;
use crate::sew::{JoinError, JoinOptions, Joined};
use crate::tol;
use glam::DVec3;

/// Samples along an edge for the readings.
const SAMPLES: usize = 24;

/// Free edges this many merging distances apart are named as a gap left.
const NEARLY: f64 = 20.0;

/// What a Healing is asked for.
#[derive(Clone, Debug)]
pub struct HealSpec {
    /// The merging distance: gaps up to it are closed.
    pub distance: f64,
    /// Gaps up to this are closed too but not named in the report. The
    /// result itself is always exact.
    pub distance_objective: f64,
    /// Gaps along part of an edge are closed wherever they are; without it
    /// only where the sheets cannot be healed otherwise.
    pub partial: bool,
    /// [`Continuity::Point`] closes gaps; [`Continuity::Tangent`] (and
    /// Curvature, which is healed no further) also smooths edges.
    pub continuity: Continuity,
    /// Edges up to this angle are smoothed, sharper ones stay (radians).
    pub tangency_angle: f64,
    /// Edges under this angle are smooth enough (radians).
    pub tangency_objective: f64,
    /// Edges to leave sharp, by part and edge.
    pub sharp: Vec<(usize, EdgeId)>,
    /// Parts that must not move.
    pub frozen: Vec<usize>,
}

impl Default for HealSpec {
    fn default() -> HealSpec {
        HealSpec {
            distance: crate::sew::MERGE_DISTANCE,
            distance_objective: 0.0,
            partial: true,
            continuity: Continuity::Point,
            tangency_angle: 0.5f64.to_radians(),
            tangency_objective: 0.05f64.to_radians(),
            sharp: Vec::new(),
            frozen: Vec::new(),
        }
    }
}

/// A gap by the edge of the result it was at.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Gap {
    pub edge: EdgeId,
    pub gap: f64,
    /// The middle of the edge.
    pub at: DVec3,
}

/// An edge two faces meet at under an angle (radians).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Crease {
    pub edge: EdgeId,
    pub before: f64,
    pub after: f64,
    pub at: DVec3,
}

/// What a Healing did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct HealReport {
    /// Edges where elements were apart by more than the distance objective,
    /// and how far.
    pub closed: Vec<Gap>,
    /// Free edges that come near another one but were not joined.
    pub open: Vec<Gap>,
    /// Edges smoothed to within the objective.
    pub smoothed: Vec<Crease>,
    /// Edges within the tangency angle that are not within the objective:
    /// neither face bends freely there.
    pub left: Vec<Crease>,
    /// Edges sharper than the tangency angle or kept by hand.
    pub sharp: Vec<Crease>,
    /// The largest distance a face moved.
    pub moved: f64,
}

/// A healed sheet and the report.
#[derive(Clone, Debug)]
pub struct Healed {
    pub joined: Joined,
    pub report: HealReport,
}

/// Heals `parts` as `spec` asks.
pub fn heal_with(parts: &[&Solid], spec: &HealSpec) -> Result<Healed, JoinError> {
    let options = JoinOptions {
        distance: spec.distance,
        ..JoinOptions::default()
    };
    let mut joined = heal_in(parts, &options, &spec.frozen, spec.partial)?;
    let frozen: Vec<bool> = joined
        .faces
        .iter()
        .map(|(k, _)| spec.frozen.contains(k))
        .collect();
    let mut report = HealReport {
        closed: closed(parts, &joined, spec.distance_objective),
        open: open(&joined.body, spec.distance),
        ..HealReport::default()
    };
    if spec.continuity != Continuity::Point {
        smooth(&mut joined, spec, &Freedom { frozen }, &mut report);
    }
    report.moved = moved(parts, &joined);
    Ok(Healed { joined, report })
}

fn points(s: &Solid, e: EdgeId) -> impl Iterator<Item = DVec3> + '_ {
    let edge = &s.edges[e];
    (0..=SAMPLES).map(move |k| edge.eval(edge.t0 + (edge.t1 - edge.t0) * k as f64 / SAMPLES as f64))
}

fn middle(s: &Solid, e: EdgeId) -> DVec3 {
    let edge = &s.edges[e];
    edge.eval(0.5 * (edge.t0 + edge.t1))
}

/// The edges the elements were apart at: the two faces of each as they were
/// given, measured along the edge.
fn closed(parts: &[&Solid], joined: &Joined, objective: f64) -> Vec<Gap> {
    let s = &joined.body;
    (0..s.edges.len())
        .filter_map(|e| {
            let [f, g] = s.edge_faces(e)[..] else {
                return None;
            };
            let ((a, i), (b, j)) = (joined.faces[f], joined.faces[g]);
            // Inside an element only what its own free edges left open.
            let (k, own) = joined.edges[e];
            if a == b && parts[k].edge_faces(own).len() != 1 {
                return None;
            }
            let (x, y) = (&parts[a].faces[i].surface, &parts[b].faces[j].surface);
            let gap = points(s, e)
                .map(|p| x.closest(p).1.distance(y.closest(p).1))
                .fold(0.0, f64::max);
            (gap > objective.max(2.0 * tol::LINEAR)).then(|| Gap {
                edge: e,
                gap,
                at: middle(s, e),
            })
        })
        .collect()
}

/// The free edges that run close to another free edge without meeting it.
fn open(s: &Solid, distance: f64) -> Vec<Gap> {
    let free = s.free_edges();
    free.iter()
        .filter_map(|&e| {
            let edge = &s.edges[e];
            let away = |p: DVec3| {
                free.iter()
                    .filter(|&&o| {
                        let other = &s.edges[o];
                        o != e
                            && ![other.start, other.end]
                                .iter()
                                .any(|v| *v == edge.start || *v == edge.end)
                    })
                    .map(|&o| crate::sew::snap::nearest_on(&s.edges[o], p).distance(p))
                    .fold(f64::INFINITY, f64::min)
            };
            // Along its whole length, not where two corners come near.
            let gap = points(s, e).map(away).fold(0.0, f64::max);
            (gap <= NEARLY * distance).then(|| Gap {
                edge: e,
                gap,
                at: middle(s, e),
            })
        })
        .collect()
}

fn smooth(joined: &mut Joined, spec: &HealSpec, freedom: &Freedom, report: &mut HealReport) {
    let s = &joined.body;
    let mut wanted = Vec::new();
    for e in 0..s.edges.len() {
        let Some(before) = sharpness(s, e).filter(|x| *x > spec.tangency_objective) else {
            continue;
        };
        let crease = Crease {
            edge: e,
            before,
            after: before,
            at: middle(s, e),
        };
        if before > spec.tangency_angle || spec.sharp.contains(&joined.edges[e]) {
            report.sharp.push(crease);
        } else {
            wanted.push(crease);
        }
    }
    if wanted.is_empty() {
        return;
    }
    let edges: Vec<EdgeId> = wanted.iter().map(|c| c.edge).collect();
    // No edge may end sharper than it was.
    let no_worse = |made: &Solid| {
        wanted
            .iter()
            .all(|c| sharpness(made, c.edge).is_some_and(|x| x <= c.before + 1e-6))
    };
    // All together; when that makes no better sheet, one by one.
    if let Some(made) = smoothed(s, &edges, freedom).filter(no_worse) {
        joined.body = made;
    } else {
        for &e in &edges {
            if let Some(made) = smoothed(&joined.body, &[e], freedom).filter(no_worse) {
                joined.body = made;
            }
        }
    }
    for mut c in wanted {
        c.after = sharpness(&joined.body, c.edge).unwrap_or(c.before);
        if c.after <= spec.tangency_objective {
            report.smoothed.push(c);
        } else {
            report.left.push(c);
        }
    }
}

/// How far the faces of the result went from those given, along their edges
/// and over their middles.
fn moved(parts: &[&Solid], joined: &Joined) -> f64 {
    let s = &joined.body;
    let mut most: f64 = 0.0;
    for (f, &(k, g)) in joined.faces.iter().enumerate() {
        let (old, new) = (&parts[k].faces[g].surface, &s.faces[f].surface);
        if old == new {
            continue;
        }
        let edges = super::edge_points(s, f);
        for p in edges.iter().chain(&super::inner_points(new)) {
            most = most.max(old.closest(*p).1.distance(*p));
        }
    }
    most
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers of a drop and an impact as the document keeps them
//! (docs/design/impact-cases.md).

use super::KILO;
use crate::analysis::{BlowMoment, BlowPoint, BlowQuality, BlowTrust, ImpactValues, Peak};
use crate::engines::room_courses::courses;
use glam::DVec3;
use kangal_analysis::structure::impact::{HistoryPoint, ImpactResult, ImpactStep, Trust};
use kangal_analysis::Meshed;
use kangal_response::channel;

/// One N mm, the energy of the engine, in J.
pub(super) const JOULE: f64 = 1e-3;

/// The largest of `all`, one per node.
fn peak(nodes: &[DVec3], all: impl Iterator<Item = f64>) -> Peak {
    let largest = all.enumerate().max_by(|a, b| a.1.total_cmp(&b.1));
    largest.map_or_else(Peak::default, |(n, value)| Peak {
        value,
        at: nodes[n].into(),
    })
}

/// Which nodes still belong to an element, body after body: the others fly
/// off with values of their own.
pub(super) fn there(on: &[&Meshed], whole: &[bool]) -> Vec<bool> {
    let mut out = Vec::new();
    let mut first = 0;
    for m in on {
        let own = whole.get(first..first + m.elements()).unwrap_or_default();
        out.extend(m.nodes_of(own));
        first += m.elements();
    }
    out
}

fn moment(s: &ImpactStep, on: &[&Meshed]) -> BlowMoment {
    let nodes = &s.field.nodes;
    let there = there(on, &s.whole);
    let left = |values: &mut dyn Iterator<Item = f64>| -> Peak {
        let own = values.zip(&there);
        peak(nodes, own.map(|(v, there)| if *there { v } else { 0.0 }))
    };
    BlowMoment {
        time: KILO * s.time,
        displacement: left(&mut s.field.displacement.iter().map(|d| d.length())),
        von_mises: left(&mut s.field.von_mises.iter().copied()),
        plastic_strain: left(&mut s.plastic_strain.iter().copied()),
    }
}

fn point(h: &HistoryPoint) -> BlowPoint {
    // The wall when there is one, else what holds the body that is hit.
    let push = h.floors.first().unwrap_or(&h.held);
    let e = &h.energies;
    BlowPoint {
        time: KILO * h.time,
        motion: e.kinetic * JOULE,
        elastic: e.elastic * JOULE,
        taken: (e.plastic + e.friction + e.broken) * JOULE,
        force: DVec3::from_array(*push).length(),
        filtered: None,
    }
}

/// Reads the force through the filter of a channel class, 0 for none; `false`: the
/// points are too far apart for it.
pub(super) fn filter(values: &mut ImpactValues, r: &ImpactResult, class: u32) -> bool {
    let Some((first, last)) = r.history.first().zip(r.history.last()) else {
        return true;
    };
    if class == 0 || r.history.len() < 3 {
        return true;
    }
    let forces: Vec<f64> = values.history.iter().map(|p| p.force).collect();
    let step = (last.time - first.time) / (forces.len() - 1) as f64;
    let Some(filtered) = channel::filtered(&forces, step, f64::from(class)) else {
        return false;
    };
    let each = values.history.iter_mut().zip(filtered);
    each.for_each(|(p, f)| p.filtered = Some(f));
    true
}

/// Leaves about `most` points: the force is the mean of those it stands for, the
/// filtered one their largest, the rest is as at the last of them.
pub(super) fn thin(history: &mut Vec<BlowPoint>, most: usize) {
    let some = history.len().div_ceil(most + 1);
    if some < 2 {
        return;
    }
    let Some((first, rest)) = history.split_first() else {
        return;
    };
    let mut out = vec![*first];
    out.extend(rest.chunks(some).map(|own| BlowPoint {
        force: own.iter().map(|p| p.force).sum::<f64>() / own.len() as f64,
        filtered: own.iter().filter_map(|p| p.filtered).reduce(f64::max),
        ..own[own.len() - 1]
    }));
    *history = out;
}

/// The momentum afterwards against that before, 0 when it goes on or stays.
fn rebound(history: &[HistoryPoint]) -> f64 {
    let Some((first, last)) = history.first().zip(history.last()) else {
        return 0.0;
    };
    let [before, after] = [first, last].map(|h| DVec3::from_array(h.momentum));
    let whole = before.length_squared();
    if whole > 0.0 {
        (-after.dot(before) / whole).max(0.0)
    } else {
        0.0
    }
}

/// The verdict of the engine with the energy that is off, for the file: a
/// number without bound is left out.
fn quality(r: &ImpactResult) -> BlowQuality {
    let finite = |v: f64| v.is_finite().then_some(v);
    BlowQuality {
        trust: match r.verdict.trust {
            Trust::Good => BlowTrust::Good,
            Trust::Fair => BlowTrust::Fair,
            Trust::Poor => BlowTrust::Poor,
        },
        off: finite(r.balance.off * JOULE),
        share: finite(r.balance.share()),
        at: KILO * r.balance.time,
        doubts: r.verdict.doubts.iter().map(ToString::to_string).collect(),
    }
}

/// `thrown`: a turning body let it go, so there is no one way back.
pub(super) fn values(
    r: &ImpactResult,
    on: &[&Meshed],
    speed: f64,
    thrown: bool,
    ended: Option<String>,
) -> ImpactValues {
    let history: Vec<BlowPoint> = r.history.iter().map(point).collect();
    let mut pushed = history.iter().filter(|p| p.force > 0.0).map(|p| p.time);
    let first = pushed.next();
    let contact = first.map(|t| [t, pushed.last().unwrap_or(t)]);
    let (stress, at) = &r.largest;
    let times: Vec<f64> = r.history.iter().map(|h| KILO * h.time).collect();
    ImpactValues {
        speed,
        von_mises: Peak {
            value: stress.value,
            at: stress.at,
        },
        stressed_at: KILO * at,
        contact,
        rebound: if thrown || r.ending.broke_down() {
            0.0
        } else {
            rebound(&r.history)
        },
        shield: None,
        left: None,
        bearings: Vec::new(),
        rooms: courses(&r.rooms, &times),
        broken: r.history.last().map_or(0.0, |h| h.broken),
        quality: Some(quality(r)),
        ended,
        moments: r.steps.iter().map(|s| moment(s, on)).collect(),
        history,
    }
}

#[cfg(test)]
mod tests {
    use super::{thin, BlowPoint};
    use crate::analysis::BROKE_DOWN;
    use kangal_analysis::structure::impact::Doubt;

    /// The push, force times time, stays.
    #[test]
    fn a_long_history_is_thinned() {
        let mut all: Vec<BlowPoint> = (0..=1000)
            .map(|i| BlowPoint {
                time: f64::from(i),
                force: if i == 0 { 0.0 } else { f64::from(i % 10) },
                filtered: Some(f64::from(i)),
                ..BlowPoint::default()
            })
            .collect();
        thin(&mut all, 100);
        assert_eq!(all.len(), 101);
        assert!(all[1..].iter().all(|p| (p.force - 4.5).abs() < 1e-12));
        assert_eq!((all[1].time, all[1].filtered), (10.0, Some(10.0)));
        thin(&mut all, 100);
        assert_eq!(all.len(), 101);
    }

    /// The document knows a run that broke down by these words.
    #[test]
    fn the_engine_says_that_it_broke_down_as_the_document_reads_it() {
        assert_eq!(Doubt::Ending.to_string(), BROKE_DOWN);
    }
}

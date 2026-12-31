// SPDX-License-Identifier: AGPL-3.0-or-later
//! What two bodies do, told by their triangles (docs/design/clash.md,
//! "When the exact way gives no answer"): for the pairs whose exact distance
//! or intersection does not end in time or is refused. How far the triangles
//! may lie off the faces is known, so the answer comes with its accuracy; near
//! a limit finer triangles are taken.

use super::pair::{penetration, Body, Met};
use super::places::seen;
use super::Options;
use crate::clash_mesh;
use glam::DVec3;
use kangal_kernel::bvh::Bvh;
use kangal_kernel::geom::Tri;
use kangal_kernel::interrupt;
use kangal_kernel::measure::triangle_sags;
use kangal_kernel::tess::tessellate_with;
use kangal_kernel::CIRCLE_SEGMENTS;
use std::borrow::Cow;
use std::sync::OnceLock;
use std::time::Duration;

/// The segments per full turn tried one after the other. Each lies four times
/// nearer to the faces than the one before.
const FINENESS: [usize; 3] = [CIRCLE_SEGMENTS, 2 * CIRCLE_SEGMENTS, 4 * CIRCLE_SEGMENTS];

/// The least time of the first look, without which nothing is known. It takes a
/// second or so; only a very large common volume takes long.
const FIRST: Duration = Duration::from_secs(20);

/// The lengths at which what a pair does changes.
#[derive(Clone, Copy)]
pub(super) struct Limits {
    pub band: f64,
    pub clearance: Option<f64>,
    /// How far a distance is looked for.
    pub reach: f64,
    /// The time of the pair ([`Options::pair_limit`]): closer looks have as long as the
    /// exact way has for one pair among several, and what was found by then stands.
    pub time: Option<Duration>,
}

impl Limits {
    pub fn of(o: &Options) -> Limits {
        Limits {
            band: o.band(),
            clearance: o.clearance,
            reach: o.reach(),
            time: o.pair_limit,
        }
    }
}

/// What the triangles say.
pub(super) struct Judged {
    pub met: Met,
    /// How far off its lengths may be (mm).
    pub off: f64,
    /// Whether nothing better is wanted: the accuracy changes nothing of what
    /// the pair does ([`is_certain`]), and is good enough to be told.
    pub sure: bool,
    /// The triangles it was told by, per full turn; 0: none came to an end.
    segments: usize,
}

impl Judged {
    /// What the pair is told to do: open where the triangles do not know.
    // A contact is told only of parts that the triangles show nearer than the
    // band, by an accuracy finer than the band: two blade rings a millimetre
    // apart were a contact, 0 give or take 2.16. What may be a clash within a
    // fine accuracy is one, as before.
    pub fn told(self, limits: &Limits) -> Met {
        let band = limits.band;
        let near = match &self.met {
            Met::Apart(Some((d, ..))) => *d > band && d - self.off <= band,
            _ => false,
        };
        // Without a band a distance is asked for: any is worth its accuracy.
        let open =
            band > 0.0 && !is_certain(&self.met, self.off, limits) && (near || self.off > band);
        if !open {
            return self.met;
        }
        Met::Open(match self.met {
            Met::Apart(Some((d, ..))) => Some(d + self.off),
            // Their triangles cross.
            Met::Common { .. } => Some(self.off),
            Met::Apart(None) => None,
            Met::Open(within) => within,
        })
    }
}

/// How long the triangles are asked.
#[derive(Clone, Copy, PartialEq, Eq)]
pub(super) enum Ask {
    /// A part of the time of the pair: the exact way goes on after them.
    Soon,
    /// Until something is known: nothing comes after them.
    Long,
}

/// The least time of a quick look ([`Ask::Soon`]).
const SOON: Duration = Duration::from_secs(3);

/// What `a` and `b` do, with finer triangles than those of `known`. `None`
/// only when the operation was stopped.
pub(super) fn judged(
    a: &Body,
    b: &Body,
    limits: &Limits,
    ask: Ask,
    known: Option<Judged>,
) -> Option<Judged> {
    let within = |time: Option<Duration>| match time {
        Some(time) => super::run::within(time),
        None => interrupt::installed(),
    };
    let first = within(limits.time.map(|t| match ask {
        Ask::Soon => (t / 3).max(SOON),
        Ask::Long => t.saturating_mul(2).max(FIRST),
    }));
    // The closer looks begin when the first has ended.
    let mut closer = None;
    let mut last = known;
    let reached = last.as_ref().map_or(0, |j| j.segments);
    for segments in FINENESS.into_iter().filter(|s| *s > reached) {
        let late = match last {
            Some(_) if ask == Ask::Long => {
                closer.get_or_insert_with(|| within(limits.time)).clone()
            }
            _ => first.clone(),
        };
        let found = interrupt::run(late, || {
            let (a, b) = (finer(a, segments), finer(b, segments));
            by_these(&a, &b, segments, limits)
        });
        if interrupt::stopped() {
            return None;
        }
        // What is known by now, if anything is.
        let Ok((met, off)) = found else { break };
        let sure = is_sure(&met, off, limits);
        last = Some(Judged {
            met,
            off,
            sure,
            segments,
        });
        if sure {
            break;
        }
    }
    Some(last.unwrap_or(Judged {
        met: Met::Open(None),
        off: 0.0,
        sure: false,
        segments: 0,
    }))
}

/// `body` with triangles of `segments` per full turn.
fn finer<'a>(body: &'a Body, segments: usize) -> Body<'a> {
    let mesh = if segments == CIRCLE_SEGMENTS || body.triangles_only {
        Cow::Borrowed(body.mesh.as_ref())
    } else {
        Cow::Owned(tessellate_with(&body.solid, segments))
    };
    Body {
        solid: Cow::Borrowed(body.solid.as_ref()),
        mesh,
        triangles_only: body.triangles_only,
        held: body.held.clone(),
        net: OnceLock::new(),
        profile: OnceLock::new(),
    }
}

/// What the triangles of `a` and `b` do, and how far off that may be.
fn by_these(a: &Body, b: &Body, segments: usize, limits: &Limits) -> (Met, f64) {
    let (Some(of_a), Some(of_b)) = (a.extents(), b.extents()) else {
        return (Met::Apart(None), 0.0);
    };
    let sags = [sags(a, segments), sags(b, segments)];
    let near = sag_near(&sags, limits.reach);
    let last = segments >= FINENESS[FINENESS.len() - 1];
    if !last && limits.band > 0.0 && near > limits.band {
        // What they share could not be told from nothing: only whether they
        // are far enough apart, and the finer triangles are asked. Two large
        // rounds that touch cross with their chords all round, and to lay
        // cubes along that took 20 s, for nothing.
        let m = clash_mesh::meet(&a.mesh, &b.mesh, limits.reach + near, true, true);
        let met = match m.crossing {
            true => Met::Open(Some(near)),
            false => Met::Apart(m.nearest),
        };
        return (met, near);
    }
    let seen = seen(a, b, limits.band);
    if let Some(s) = seen.shared {
        // Of a face deep in the other part counts how it is bent as well.
        let reach = DVec3::splat(limits.reach);
        let region = (of_a.0.max(of_b.0) - reach, of_a.1.min(of_b.1) + reach);
        let off = sags.iter().map(|s| largest(s, region)).sum::<f64>() + seen.open;
        let met = Met::Common {
            solid: None,
            volume: s.volume,
            thick: s.thick,
            depth: penetration(a, b),
            points: Some(s.longest),
        };
        return (met, off);
    }
    let off = near + seen.open;
    let m = clash_mesh::meet(&a.mesh, &b.mesh, limits.reach + off, false, false);
    (Met::Apart(m.nearest), off)
}

/// The box of a triangle with what its face may lie off it, and that length.
type Sag = ((DVec3, DVec3), f64);

/// How far `body` may lie off each of its triangles.
fn sags(body: &Body, segments: usize) -> Vec<Sag> {
    let of = match body.triangles_only {
        true => vec![0.0; body.mesh.tris.len()],
        false => triangle_sags(&body.solid, &body.mesh, segments),
    };
    let grown = |(t, s): (&Tri, f64)| {
        let [p, q, r] = t.p;
        let g = DVec3::splat(s);
        ((p.min(q).min(r) - g, p.max(q).max(r) + g), s)
    };
    body.mesh.tris.iter().zip(of).map(grown).collect()
}

/// The largest sag within `region`.
fn largest(sags: &[Sag], region: (DVec3, DVec3)) -> f64 {
    let near = sags
        .iter()
        .filter(|((lo, hi), _)| lo.cmple(region.1).all() && hi.cmpge(region.0).all());
    near.map(|x| x.1).fold(0.0, f64::max)
}

/// How far off the distance of the two may be: the largest sag of each among
/// the triangles that may come within `reach` of the other.
// Not of all in the box both lie in: that of a ring in a casing holds every
// blade, whose long triangles lie farther off than the rounds that meet.
fn sag_near([a, b]: &[Vec<Sag>; 2], reach: f64) -> f64 {
    let boxes: Vec<(DVec3, DVec3)> = b.iter().map(|x| x.0).collect();
    let tree = Bvh::new(&boxes);
    let grow = DVec3::splat(reach);
    let (mut of_a, mut of_b) = (0.0f64, 0.0f64);
    for (i, ((lo, hi), s)) in a.iter().enumerate() {
        if i % 1024 == 0 && interrupt::stopped() {
            break;
        }
        let (lo, hi) = (*lo - grow, *hi + grow);
        let mut met = false;
        for j in tree.overlapping(lo, hi) {
            let (l, h) = boxes[j];
            if l.cmple(hi).all() && h.cmpge(lo).all() {
                met = true;
                of_b = of_b.max(b[j].1);
            }
        }
        if met {
            of_a = of_a.max(*s);
        }
    }
    of_a + of_b
}

/// Whether what the pair does stays the same with every length off by `off`,
/// and that is a fine enough accuracy where one is told.
fn is_sure(met: &Met, off: f64, limits: &Limits) -> bool {
    let free = match met {
        Met::Apart(None) => true,
        Met::Apart(Some((d, ..))) => {
            let beyond = d - off;
            beyond > limits.band && limits.clearance.is_none_or(|c| beyond >= c)
        }
        _ => false,
    };
    // Parts far enough from each other are told no length. Without a band the
    // length is what was asked for: 0.74 give or take 0.68 is no answer while
    // finer triangles can tell it to a few hundredths.
    let untold = limits.band > 0.0 && free;
    is_certain(met, off, limits) && (untold || off <= limits.band)
}

/// Whether what the pair does stays the same with every length off by `off`.
fn is_certain(met: &Met, off: f64, limits: &Limits) -> bool {
    let clear = |length: f64, limit: f64| (length - limit).abs() > off;
    match met {
        Met::Common { thick, depth, .. } => {
            clear(*thick, limits.band) && clear(*depth, limits.band)
        }
        Met::Apart(Some((d, ..))) => {
            clear(*d, limits.band) && limits.clearance.is_none_or(|c| clear(*d, c))
        }
        Met::Apart(None) => true,
        Met::Open(_) => false,
    }
}

#[cfg(test)]
#[path = "by_triangles_tests.rs"]
mod tests;

// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is told of a pair by its triangles, and what is left open.

use super::super::pair::pair;
use super::super::pair::tests::ring_and_disc;
use super::super::{Kind, Options};
use super::*;

const LIMITS: Limits = Limits {
    band: 0.4,
    clearance: None,
    reach: 0.4,
    time: None,
};

fn told(met: Met, off: f64) -> Met {
    let judged = Judged {
        sure: is_sure(&met, off, &LIMITS),
        met,
        off,
        segments: CIRCLE_SEGMENTS,
    };
    judged.told(&LIMITS)
}

fn apart(d: f64) -> Met {
    Met::Apart(Some((d, DVec3::ZERO, DVec3::X * d)))
}

fn common(thick: f64) -> Met {
    Met::Common {
        solid: None,
        volume: 100.0,
        thick,
        depth: thick,
        points: None,
    }
}

#[test]
fn nothing_is_told_by_an_accuracy_coarser_than_the_band() {
    // The gap of two wheels, 1 mm: it may be anything from 0 to 3.
    assert!(matches!(told(apart(1.0), 2.16), Met::Open(_)));
    assert!(matches!(told(apart(0.0), 0.5), Met::Open(_)));
    assert!(matches!(told(common(0.1), 0.5), Met::Open(_)));
    // How near they are is known all the same.
    let near = |met: Met| match met {
        Met::Open(near) => near,
        _ => None,
    };
    assert_eq!(near(told(apart(0.25), 0.5)), Some(0.75));
    assert_eq!(near(told(common(0.1), 0.5)), Some(0.5));
    // Seen beyond the band, and perhaps within: no contact either.
    assert!(matches!(told(apart(0.5), 0.2), Met::Open(_)));
    // What the accuracy cannot change is told, however coarse it is.
    assert!(matches!(told(apart(3.0), 2.16), Met::Apart(Some(_))));
    assert!(matches!(told(common(5.0), 0.5), Met::Common { .. }));
    // A contact seen as one, by a fine accuracy.
    assert!(matches!(told(apart(0.3), 0.05), Met::Apart(Some(_))));
}

/// The ring and the disc touch all round (radius 130, bore 130) or stand 1 mm
/// apart, with no time for the exact way: the first look, 0.6 mm off, is too
/// coarse for either, a finer one tells it.
#[test]
fn round_parts_that_touch_are_told_by_finer_triangles() {
    for (r, kind) in [(130.0, Some(Kind::Contact)), (131.0, None)] {
        let [ring, disc] = ring_and_disc(r);
        let late: interrupt::Check = std::sync::Arc::new(|| true);
        let o = Options {
            pair_limit: None,
            ..Options::default()
        };
        let row = pair(&[ring], &[disc], &o, Some(&late));
        assert_eq!(row.as_ref().map(|c| c.kind), kind, "{r}: {row:?}");
        let off = row.and_then(|c| c.accuracy);
        assert!(off.is_none_or(|o| o < 0.4), "{r}: {off:?}");
    }
}

/// Far from the other part a face may be bent as it likes.
#[test]
fn only_the_triangles_near_the_other_part_count() {
    let at = |x: f64| (DVec3::X * x, DVec3::X * x + DVec3::ONE);
    let a: Vec<Sag> = vec![(at(0.0), 0.01), (at(50.0), 3.0)];
    let b: Vec<Sag> = vec![(at(1.2), 0.02), (at(-40.0), 5.0)];
    let near = sag_near(&[a.clone(), b.clone()], 0.4);
    assert!((near - 0.03).abs() < 1e-12, "{near}");
    assert_eq!(sag_near(&[a, b], 0.1), 0.0);
}

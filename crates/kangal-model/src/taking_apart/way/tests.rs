// SPDX-License-Identifier: AGPL-3.0-or-later
//! A bar in a closed box with one opening: it gets through turned, and not at
//! all where the opening is a little too small.

use super::super::tests::{piece, Bounds};
use super::super::{Explosion, Step};
use super::*;

const PART: ComponentId = 7;
const BOX: ComponentId = 8;
/// 4 x 30 x 10, on the floor of the box, along the wall with the opening.
const BAR: Bounds = [[20.0, 5.0, 2.0], [24.0, 35.0, 12.0]];

/// A box of 40 with walls of 2 and an opening of `y` x `z` in the wall x = 38.
fn case(y: f64, z: f64) -> Vec<Bounds> {
    let (y0, y1) = (20.0 - y / 2.0, 20.0 + y / 2.0);
    let (z0, z1) = (20.0 - z / 2.0, 20.0 + z / 2.0);
    vec![
        [[0.0, 0.0, 0.0], [40.0, 40.0, 2.0]],
        [[0.0, 0.0, 38.0], [40.0, 40.0, 40.0]],
        [[0.0, 0.0, 2.0], [40.0, 2.0, 38.0]],
        [[0.0, 38.0, 2.0], [40.0, 40.0, 38.0]],
        [[0.0, 2.0, 2.0], [2.0, 38.0, 38.0]],
        [[38.0, 2.0, 2.0], [40.0, y0, 38.0]],
        [[38.0, y1, 2.0], [40.0, 38.0, 38.0]],
        [[38.0, y0, 2.0], [40.0, y1, z0]],
        [[38.0, y0, z1], [40.0, y1, 38.0]],
    ]
}

fn ask(rest: &[Bounds], seconds: u64) -> Answer {
    let rest = Still {
        id: BOX,
        tris: piece(rest).tris,
    };
    let asked = Asked {
        contact: None,
        gap: Some(5.0),
        time: Duration::from_secs(seconds),
    };
    way_out(&[PART], &piece(&[BAR]).tris, vec![rest], &asked).unwrap()
}

/// Points all over the skin of the bar, 1 apart.
fn skin() -> Vec<DVec3> {
    let [lo, hi] = BAR.map(DVec3::from_array);
    let size = (hi - lo).as_uvec3();
    let mut out = Vec::new();
    for x in 0..=size.x {
        for y in 0..=size.y {
            for z in 0..=size.z {
                let k = glam::UVec3::new(x, y, z);
                if (k.cmpeq(glam::UVec3::ZERO) | k.cmpeq(size)).any() {
                    out.push(lo + k.as_dvec3());
                }
            }
        }
    }
    out
}

/// Plays the steps in small pieces: no point of the bar is ever in a wall by
/// more than what is let through at contact. It knows nothing of the search.
fn is_played_freely(steps: &[Step], walls: &[Bounds], contact: f64) {
    let e = Explosion {
        steps: steps.to_vec(),
        ..Explosion::default()
    };
    let skin = skin();
    // Moved in from an edge the corner of the bar is a little further in.
    let deep = DVec3::splat(3f64.sqrt() * contact + 1e-6);
    for k in 0..=300 * steps.len() {
        let progress = e.progress(k as f64 / 300.0);
        let at = e.movement(PART, &progress);
        for p in &skin {
            let p = at.point(*p);
            for [lo, hi] in walls {
                let [lo, hi] = [lo, hi].map(|b| DVec3::from_array(*b));
                let inside = p.cmpgt(lo + deep).all() && p.cmplt(hi - deep).all();
                assert!(!inside, "{p} is in a wall at {k}");
            }
        }
    }
}

#[test]
fn a_bar_gets_through_an_opening_it_passes_only_turned() {
    let walls = case(6.0, 12.0);
    let Answer::Way { steps, contact } = ask(&walls, 120) else {
        panic!("no way");
    };
    assert!(steps.iter().any(|s| s.turn.is_some()));
    assert!(contact < 0.11, "{contact}");
    is_played_freely(&steps, &walls, contact);
    // In the end it is clear of the box, by the gap.
    let e = Explosion {
        steps: steps.clone(),
        ..Explosion::default()
    };
    let at = e.movement(PART, &vec![1.0; steps.len()]);
    let ends = skin().into_iter().map(|p| at.point(p));
    let (lo, hi) = ends.fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| {
        (lo.min(p), hi.max(p))
    });
    let clear = (lo - 40.0).max_element().max((-hi).max_element());
    assert!(clear > 4.5, "{clear}");
    // The same again.
    assert_eq!(ask(&walls, 120), Answer::Way { steps, contact });
}

#[test]
fn through_an_opening_a_little_too_small_none_is_found() {
    assert_eq!(ask(&case(6.0, 9.5), 3), Answer::NotFound);
}

/// Without a lid it goes straight, in one step.
#[test]
fn what_is_free_goes_straight() {
    let mut walls = case(6.0, 12.0);
    walls.remove(1);
    let Answer::Way { steps, .. } = ask(&walls, 60) else {
        panic!("no way");
    };
    assert_eq!(steps.len(), 1);
    assert_eq!((steps[0].along, &steps[0].turn), ([0.0, 0.0, 1.0], &None));
}

#[test]
fn a_part_that_is_already_in_another_is_said() {
    let mut walls = case(6.0, 12.0);
    walls.push([[22.0, 10.0, 2.0], [30.0, 20.0, 8.0]]);
    let Answer::Within { held, .. } = ask(&walls, 60) else {
        panic!("it stands in a block");
    };
    assert_eq!(held, [BOX]);
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Plates that pass each other between two pictures, by hand.

use super::*;

/// A plate of 40 x 40, 1 thick, its back at `x`.
fn plate(x: f64) -> (DVec3, DVec3) {
    (DVec3::new(x, 0.0, 0.0), DVec3::new(x + 1.0, 40.0, 40.0))
}

/// Plate A from 0 to 1, plate B with its front at -2, going 10 mm/s. Apart by
/// -2 + 10 t before 0.2 s, and by 10 t - 4 after 0.4 s; the least move that
/// parts them in between is the lesser of the two ways out.
fn seen(band: f64, from: f64, to: f64) -> Seen {
    let front = |p: &Placed| p[1].translation.x - 2.0;
    let look = Look {
        boxes: [plate(0.0), plate(-3.0)],
        band,
        place: &|t| {
            let by = Transform::translation(DVec3::X * 10.0 * t);
            [Transform::identity(), by]
        },
        gap: &|p| (-front(p)).max(front(p) - 2.0).max(0.0),
        depth: &|p| {
            let depth = front(p).min(2.0 - front(p));
            (depth > band).then_some(depth)
        },
    };
    look.between(from, to)
}

/// Pictures every 0.5 s, 5 mm, are both free.
#[test]
fn a_plate_that_passes_another_between_two_pictures_is_found() {
    for band in [0.0, 0.4] {
        let Seen::Clash(t, depth) = seen(band, 0.0, 0.5) else {
            panic!("it passes through");
        };
        assert!(t > 0.2 && t < 0.4 && depth > band, "{t} {depth}");
    }
    // Before they meet and after they parted nothing is said.
    assert_eq!(seen(0.4, 0.0, 0.19), Seen::Clear);
    assert_eq!(seen(0.4, 0.41, 5.0), Seen::Clear);
}

/// Plates that slide on each other all the way: the band ends the looking.
#[test]
fn what_slides_on_the_other_is_no_clash() {
    let look = |by: f64| {
        let look = Look {
            boxes: [plate(0.0), plate(1.0)],
            band: 0.4,
            place: &|v| {
                let along = Transform::translation(DVec3::Y * v);
                [Transform::identity(), along]
            },
            gap: &|_| 0.0,
            depth: &|_| None,
        };
        look.between(0.0, by)
    };
    assert_eq!(look(30.0), Seen::Clear);
    // Too long a way for the places it may look at.
    assert_eq!(look(3000.0), Seen::Open);
}

/// A turn of 90 degrees at a reach of 100: the way of the far corner, 157.08,
/// is covered by its chords.
#[test]
fn an_arc_is_not_longer_than_its_way() {
    let look = Look {
        boxes: [plate(0.0), (DVec3::ZERO, DVec3::X * 100.0)],
        band: 0.0,
        place: &|_| [Transform::identity(); 2],
        gap: &|_| 0.0,
        depth: &|_| None,
    };
    let turned = |a: f64| {
        let turn = Transform::rotation(DVec3::ZERO, DVec3::Z, a).unwrap();
        [Transform::identity(), turn]
    };
    let quarter = std::f64::consts::FRAC_PI_2;
    let mover = |p: &Placed, q: &Placed| {
        p[1].point(DVec3::X * 100.0)
            .distance(q[1].point(DVec3::X * 100.0))
    };
    let (p, q) = (turned(0.0), turned(quarter));
    assert!((mover(&p, &q) - 100.0 * 2.0_f64.sqrt()).abs() < 1e-9);
    assert!(ARC * mover(&p, &q) > 100.0 * quarter);
    assert!(look.way(&p, &q) <= mover(&p, &q) + 1e-9);
}

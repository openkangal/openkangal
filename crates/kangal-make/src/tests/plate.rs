// SPDX-License-Identifier: AGPL-3.0-or-later
//! Parts on the plate of a printer: shadows, tipping, feet, sizes, and how
//! many go on a plate; the numbers are worked out by hand.

use super::{add, block, cut, rod, Made};
use crate::nest::{least, Ask, Turns};
use crate::printing::plate::{
    brim, lay, raft, resized, shadow, stand, stood, Item, Raft, Sizes, Tri3,
};
use glam::{DVec2, DVec3};
use kangal_kernel::brep::Solid;

fn standing(s: Solid) -> Vec<Tri3> {
    let made = Made::new(s);
    let part = made.part();
    let tris: Vec<Tri3> = part.mesh.tris.iter().map(|t| t.p).collect();
    stood(&tris, DVec3::Z)
}

fn volume(tris: &[Tri3]) -> f64 {
    let six = |t: &Tri3| t[0].dot(t[1].cross(t[2]));
    tris.iter().map(six).sum::<f64>() / 6.0
}

fn extent(tris: &[Tri3]) -> DVec3 {
    let all = tris.iter().flatten();
    let (lo, hi) = all.fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), p| {
        (lo.min(*p), hi.max(*p))
    });
    hi - lo
}

fn ask(size: f64) -> Ask {
    Ask {
        sheet: DVec2::splat(size),
        gap: 5.0,
        border: 5.0,
        turns: Turns::Quarter,
        openings: false,
        tries: 0,
    }
}

#[test]
fn a_convex_shadow_is_exact_and_an_angle_keeps_its_notch() {
    let own = shadow(&standing(block([0.0; 3], [50.0, 30.0, 8.0])), 0.0).unwrap();
    assert_eq!((own.outer.len(), own.sag), (4, 0.0));
    assert!((own.area - 1500.0).abs() < 1e-9);
    let angle = add(
        block([0.0; 3], [60.0, 10.0, 5.0]),
        &[block([0.0; 3], [10.0, 40.0, 5.0])],
    );
    let own = shadow(&standing(angle), 0.0).unwrap();
    // 60 x 10 and 10 x 30 more; a step of the grid all round at most.
    let most = 900.0 + 200.0 * 0.16;
    assert!(own.area > 890.0 && own.area < most, "{}", own.area);
    assert!(own.sag > 0.0 && own.sag < 0.3);
}

#[test]
fn a_pin_tips_by_its_foot_and_a_brim_holds_it() {
    let pin = standing(rod([0.0; 3], [0.0, 0.0, 40.0], 2.0));
    let own = stand(&pin, 0.0).unwrap();
    assert!((own.lean.to_degrees() - 5.7106).abs() < 0.02, "{own:?}");
    assert!((own.push - 0.1).abs() < 5e-4);
    assert!((own.height - 40.0).abs() < 1e-9);
    // 20 tan 10° less the radius.
    assert!((own.brim - 1.5265).abs() < 0.01, "{own:?}");
    let held = stand(&pin, 5.0).unwrap();
    assert!((held.lean.to_degrees() - 19.29).abs() < 0.02, "{held:?}");
    // An arm far out on one side: it falls before it is done.
    let crane = add(
        block([0.0; 3], [10.0, 10.0, 30.0]),
        &[block([5.0, 0.0, 28.0], [100.0, 10.0, 40.0])],
    );
    assert!(stand(&standing(crane), 0.0).unwrap().lean < 0.0);
}

#[test]
fn a_brim_goes_round_and_a_raft_goes_under() {
    let plate = standing(block([0.0; 3], [30.0, 20.0, 10.0]));
    let own = brim(&plate, 0.2, 5.0, 0.0).unwrap();
    // Four strips and four quarter circles.
    let area = 2.0 * (30.0 + 20.0) * 5.0 + std::f64::consts::PI * 25.0;
    assert!((volume(&own) - 0.2 * area).abs() < 0.01 * 0.2 * area);
    let e = extent(&own);
    let off = (e - DVec3::new(40.0, 30.0, 0.2)).abs().max_element();
    assert!(off < 0.02, "{e}");
    // Round a hole it goes on both sides.
    let ring = cut(
        block([0.0; 3], [60.0, 60.0, 5.0]),
        &[rod([30.0, 30.0, -1.0], [30.0, 30.0, 6.0], 20.0)],
    );
    let own = brim(&standing(ring), 0.2, 3.0, 0.0).unwrap();
    let inner = std::f64::consts::PI * (400.0 - 289.0);
    let outer = 4.0 * 60.0 * 3.0 + std::f64::consts::PI * 9.0;
    let both = inner + outer;
    assert!((volume(&own) / 0.2 - both).abs() < 0.02 * both);
    let under = Raft {
        out: 5.0,
        layers: 3,
        layer: 0.2,
        gap: 0.2,
    };
    let own = raft(&plate, &under).unwrap();
    let whole = 0.6 * (600.0 + area);
    assert!((volume(&own) - whole).abs() < 0.01 * whole);
    assert!((under.lift() - 0.8).abs() < 1e-12);
}

#[test]
fn a_hole_grows_and_the_shrink_is_made_up_for() {
    let plate = cut(
        block([0.0; 3], [30.0, 30.0, 10.0]),
        &[rod([15.0, 15.0, -1.0], [15.0, 15.0, 11.0], 4.0)],
    );
    let own = standing(plate);
    let narrower = Sizes {
        inwards: 0.1,
        ..Sizes::default()
    };
    let made = resized(&own, &narrower).unwrap();
    let e = extent(&made);
    let off = (e - DVec3::new(29.8, 29.8, 10.0)).abs().max_element();
    assert!(off < 1e-9, "{e}");
    let middle = DVec2::splat(15.0);
    let radius = |t: &[Tri3]| {
        let all = t.iter().flatten().map(|p| p.truncate().distance(middle));
        all.fold(f64::INFINITY, f64::min)
    };
    assert!((radius(&own) - 4.0).abs() < 1e-9);
    assert!((radius(&made) - 4.1).abs() < 1e-3, "8 becomes 8.2");
    let sizes = Sizes {
        shrink: DVec3::splat(0.006),
        inwards: 0.0,
    };
    assert!((sizes.factor().x - 1.006036).abs() < 1e-6);
    let made = resized(&own, &sizes).unwrap();
    assert!((extent(&made).x - 30.0 * 1.006036).abs() < 1e-4);
    let wrong = Sizes {
        shrink: DVec3::splat(1.0),
        inwards: 0.0,
    };
    assert!(resized(&own, &wrong).is_none());
}

#[test]
fn twelve_parts_go_on_one_plate_and_forty_on_two() {
    let part = standing(block([0.0; 3], [50.0, 30.0, 8.0]));
    let item = |count| Item {
        shadow: shadow(&part, 0.0).unwrap(),
        height: 8.0,
        volume: 12000.0,
        count,
    };
    let items = [item(12)];
    let made = lay(&ask(220.0), 250.0, &items);
    assert_eq!((made.plates, made.laid.len()), (1, 12));
    let shapes = [items[0].shadow.clone()];
    let [gap, border] = least(&ask(220.0), &shapes, &made.laid);
    assert!((gap.unwrap() - 5.0).abs() < 1e-6 && border.unwrap() > 5.0 - 1e-6);
    // 144 cm³ at 15 an hour, 8 mm at 40 an hour.
    assert!((made.hours(&items, 15.0, 40.0) - 9.8).abs() < 1e-9);
    assert_eq!(lay(&ask(220.0), 250.0, &[item(18)]).plates, 1);
    // Six rows of three and a column of three turned are 21 on a plate; by
    // area, 215 x 215 over 55 x 35, no more than 24 ever go.
    let made = lay(&ask(220.0), 250.0, &[item(40)]);
    assert_eq!((made.plates, made.laid.len()), (2, 40));
    let [gap, border] = least(&ask(220.0), &shapes, &made.laid);
    assert!(gap.unwrap() > 5.0 - 1e-6 && border.unwrap() > 5.0 - 1e-6);
    assert_eq!(lay(&ask(220.0), 250.0, &[item(49)]).plates, 3);
    let low = lay(&ask(220.0), 7.0, &[item(1)]);
    assert_eq!((low.high, low.plates), (vec![0], 0));
}

/// Two on a plate; by size alone each plate would get a high one.
#[test]
fn like_heights_share_a_plate() {
    let item = |long: f64, height: f64, count| Item {
        shadow: shadow(&standing(block([0.0; 3], [long, 85.0, height])), 0.0).unwrap(),
        height,
        volume: 1.0,
        count,
    };
    let items = [
        item(91.0, 60.0, 1),
        item(90.0, 10.0, 2),
        item(89.0, 60.0, 1),
    ];
    let row = Ask {
        sheet: DVec2::new(200.0, 96.0),
        turns: Turns::None,
        ..ask(0.0)
    };
    let made = lay(&row, 250.0, &items);
    assert_eq!((made.plates, made.laid.len()), (2, 4));
    let mut heights = made.heights(&items);
    heights.sort_by(f64::total_cmp);
    assert_eq!(heights, [10.0, 60.0]);
}

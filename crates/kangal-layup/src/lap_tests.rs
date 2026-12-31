// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::area::Loop;
use crate::divide::straight;
use crate::rosette::Rosette;
use crate::test_skins::{close, plate, skin, v};

fn pattern(rings: &[&[[f64; 2]]]) -> Pattern {
    let ring = |r: &&[[f64; 2]]| {
        let next = r.iter().cycle().skip(1);
        let side = |(a, b): (&[f64; 2], &[f64; 2])| vec![DVec2::from(*a), DVec2::from(*b)];
        r.iter().zip(next).map(side).collect()
    };
    Pattern {
        loops: rings.iter().map(ring).collect(),
    }
}

const PLATE: &[[f64; 2]] = &[[0.0, 0.0], [200.0, 0.0], [200.0, 100.0], [0.0, 100.0]];

fn border(border: f64) -> Allowance {
    Allowance { border, joint: 0.0 }
}

#[test]
fn a_plate_grows_by_the_border_on_every_side() {
    let hole: &[[f64; 2]] = &[[50.0, 40.0], [50.0, 70.0], [90.0, 70.0], [90.0, 40.0]];
    let p = pattern(&[PLATE, hole]);
    let out = p.with(&[], &border(10.0)).unwrap();
    let [low, high] = out.bounds();
    assert!(low.distance(DVec2::splat(-10.0)) < 1e-9);
    assert!(high.distance(DVec2::new(210.0, 110.0)) < 1e-9);
    // The hole of 40 x 30 is 20 x 10 when it is cut.
    close(out.area(), 220.0 * 120.0 - 200.0, 1e-9);
    // A border of 15 leaves nothing of it.
    let out = p.with(&[], &border(15.0)).unwrap();
    assert_eq!(out.loops.len(), 1);
    close(out.area(), 230.0 * 130.0, 1e-9);
    assert_eq!(p.with(&[], &Allowance::default()).unwrap(), p);
}

#[test]
fn a_joint_gets_half_the_overlap_and_a_gap_takes_from_both() {
    let p = pattern(&[PLATE]);
    // The side at x = 200 is the joint.
    let joints = [vec![false, true, false, false]];
    let grown = |joint| {
        let by = Allowance {
            border: 10.0,
            joint,
        };
        p.with(&joints, &by).unwrap().bounds()
    };
    let [low, high] = grown(20.0);
    assert!(low.distance(DVec2::splat(-10.0)) < 1e-9 && (high.x - 210.0).abs() < 1e-9);
    assert!((grown(-2.0)[1].x - 199.0).abs() < 1e-9);
    let gone = Allowance {
        border: 0.0,
        joint: -500.0,
    };
    let all = [vec![true; 4]];
    assert!(p.with(&all, &gone).is_err());
}

#[test]
fn a_border_wider_than_a_round_hollow_does_not_cross_itself() {
    // A half circle of radius 8 is cut out of the upper edge.
    let mut ring = vec![[0.0, 0.0], [100.0, 0.0], [100.0, 50.0]];
    ring.extend((0..=24).map(|k| {
        let a = std::f64::consts::PI * f64::from(k) / 24.0;
        [50.0 + 8.0 * a.cos(), 50.0 - 8.0 * a.sin()]
    }));
    ring.push([0.0, 50.0]);
    let p = pattern(&[&ring]);
    // 3 wide the hollow is one of radius 5; 10 wide it has gone.
    let out = p.with(&[], &border(3.0)).unwrap();
    let lowest = out.loops[0][0].iter();
    let lowest = lowest.filter(|q| (q.x - 50.0).abs() < 1.0).map(|q| q.y);
    let above = lowest.filter(|y| *y > 10.0).fold(f64::INFINITY, f64::min);
    assert!((above - 45.0).abs() < 0.05, "{above}");
    let out = p.with(&[], &border(10.0)).unwrap();
    close(out.area(), 120.0 * 70.0, 1e-3);
}

#[test]
fn crossing_joints_pile_up_their_overlaps() {
    let s = skin(&plate(200.0, 100.0));
    let corners = [[0.0, 0.0], [200.0, 0.0], [200.0, 100.0], [0.0, 100.0]];
    let corners: Vec<DVec3> = corners.iter().map(|[x, y]| v(*x, *y, 0.0)).collect();
    let around = Loop::through(&s, &corners, 5.0).unwrap();
    let whole = Area::new(&s, vec![around]).unwrap();
    let rosette = Rosette::Direction(DVec3::X);
    let cut = |pieces: &[Area], x: f64, y: f64, angle: f64| -> Vec<Area> {
        let along = straight(&s, &whole, &rosette, v(x, y, 0.0), angle, 0.01).unwrap();
        let each = pieces.iter().map(|p| p.divided(&s, &along, 0.01).unwrap());
        each.collect::<Vec<_>>().concat()
    };
    let one = cut(std::slice::from_ref(&whole), 100.0, 50.0, 90.0);
    assert_eq!(one.len(), 2);
    let flags = joints(&s, &whole, &one[0], 0.01);
    assert_eq!(flags[0].iter().filter(|j| **j).count(), 1);
    let at = |x: f64, y: f64| s.at(v(x, y, 0.0), None);
    assert_eq!(doubled(&one, &at(104.0, 20.0), 10.0), 1);
    assert_eq!(doubled(&one, &at(106.0, 20.0), 10.0), 0);
    let along = cut(std::slice::from_ref(&whole), 100.0, 50.0, 0.0);
    let two = [(&whole, &one[..]), (&whole, &along[..])];
    // Two that cross are two; a third one through the same place is a heap.
    assert!(heaps(&s, &two, 10.0, 3, 0.01).is_empty());
    let near = cut(std::slice::from_ref(&whole), 104.0, 50.0, 90.0);
    let three = [two[0], two[1], (&whole, &near[..])];
    let found = heaps(&s, &three, 10.0, 3, 0.01);
    assert_eq!(found.len(), 1, "{found:?}");
    assert!(found[0].distance(v(102.0, 50.0, 0.0)) < 10.0);
    // Moved apart by more than the overlap they are none.
    let apart = cut(std::slice::from_ref(&whole), 115.0, 50.0, 90.0);
    let three = [two[0], two[1], (&whole, &apart[..])];
    assert!(heaps(&s, &three, 10.0, 3, 0.01).is_empty());
}

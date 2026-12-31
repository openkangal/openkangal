// SPDX-License-Identifier: AGPL-3.0-or-later

use super::{add, block, cut, of, rod, Made};
use crate::cost;
use crate::finding::{Change, Rule};
use crate::moulding::{best, check, Half};
use crate::shop::{Moulding, Shop};
use glam::DVec3;
use kangal_kernel::brep::Solid;

/// A box open upwards with walls and floor of 2.
fn housing() -> Solid {
    let inside = block([2.0, 2.0, 2.0], [58.0, 38.0, 40.0]);
    cut(block([0.0; 3], [60.0, 40.0, 25.0]), &[inside])
}

#[test]
fn a_housing_opens_upwards_and_wants_draft() {
    let made = Made::new(housing());
    let part = made.part();
    assert!(best(&part).z.abs() > 0.999);
    let m = check(&part, &Shop::default(), Moulding::Plastic, DVec3::Z);
    assert_eq!(m.release.undercut, 0.0);
    assert!((m.wall.unwrap() - 2.0).abs() < 1e-3);
    let steep = of(&m.findings, Rule::NoDraft);
    let faces: usize = steep.iter().map(|f| f.place.faces.len()).sum();
    assert_eq!(faces, 8, "four walls, each with two sides: {steep:?}");
    for f in &steep {
        let Some(Change::Draft { angle, neutral, .. }) = &f.change else {
            panic!("draft is offered");
        };
        assert!((angle - 1f64.to_radians()).abs() < 1e-12);
        let n = part.normal(*neutral, part.middle(*neutral));
        assert!(n.z.abs() > 0.999);
    }
    assert!(!m.parting.is_empty());
    // 60 x 40 seen from above.
    assert!((m.release.projected - 2400.0).abs() < 1.0);
}

#[test]
fn a_hole_in_the_side_of_a_housing_is_an_undercut() {
    let hole = rod([-5.0, 20.0, 14.0], [10.0, 20.0, 14.0], 4.0);
    let made = Made::new(cut(housing(), &[hole]));
    let part = made.part();
    let shop = Shop::default();
    let m = check(&part, &shop, Moulding::Plastic, DVec3::Z);
    let under = of(&m.findings, Rule::Undercut);
    assert!(!under.is_empty());
    for f in &under {
        assert_eq!(m.release.halves[f.place.faces[0]], Half::None);
        assert!((f.place.at.z - 14.0).abs() < 4.1);
    }
    assert_eq!(m.slides(&part), 1);
    let plain = Made::new(housing());
    let without = check(&plain.part(), &shop, Moulding::Plastic, DVec3::Z);
    let price = |p, m| {
        let e = cost::moulding(p, &shop, Moulding::Plastic, 1050.0, m);
        e.priced(&super::cost::asked()).total().whole().unwrap()
    };
    assert!(price(&part, &m) > price(&plain.part(), &without) + 200.0);
}

#[test]
fn a_thick_rib_and_the_heap_under_a_boss_are_found() {
    let rib = block([30.0, 1.0, 1.0], [31.8, 39.0, 7.0]);
    let boss = rod([15.0, 20.0, 1.0], [15.0, 20.0, 12.0], 5.0);
    let made = Made::new(add(housing(), &[rib, boss]));
    let m = check(&made.part(), &Shop::default(), Moulding::Plastic, DVec3::Z);
    let thick = of(&m.findings, Rule::ThickRib);
    assert_eq!(thick.len(), 1, "{:?}", m.ribs);
    assert!((thick[0].value - 0.9).abs() < 0.01);
    let Some(Change::Thicken { by, .. }) = &thick[0].change else {
        panic!("a thinner rib is offered");
    };
    assert!((by + 0.6).abs() < 0.01, "1.8 to 1.2: {by}");
    let spots = of(&m.findings, Rule::ThickSpot);
    let at_boss = |f: &&&crate::Finding| {
        DVec3::new(f.place.at.x, f.place.at.y, 0.0).distance(DVec3::new(15.0, 20.0, 0.0)) < 3.0
    };
    let heap = spots.iter().find(at_boss).expect("the boss is a heap");
    assert!(heap.value > 8.0 && heap.value < 11.0, "{}", heap.value);
}

// SPDX-License-Identifier: AGPL-3.0-or-later

use crate::area::Area;
use crate::border::borders;
use crate::error::LayupError;
use crate::skin::Skin;
use crate::strip::{Part, Strip};
use crate::test_skins::{area, carbon, close, plate, rectangle, skin, v};
use crate::zones::{Ends, LaidPly, Over, RunOut};
use glam::DVec3;
use kangal_composite::zones::plies_from_zones;
use kangal_composite::Stack;

fn size(a: &Area) -> f64 {
    let own = |l: &crate::Loop| {
        let p: Vec<DVec3> = l.points().collect();
        let around = p.iter().zip(p.iter().cycle().skip(1));
        0.5 * around.map(|(a, b)| a.cross(*b).z).sum::<f64>()
    };
    a.loops.iter().map(own).sum()
}

fn lay(s: &Skin, areas: [&Area; 3], margin: f64) -> Result<(Vec<LaidPly>, Vec<Ends>), LayupError> {
    let stacks = ["[45/-45/0/90]s", "[45/-45]s"].map(|t| Stack::read(t, 0).unwrap());
    let [thick, thin] = stacks;
    let plies = plies_from_zones(&[thick, Stack::default(), thin]);
    let rule = |_, _| RunOut {
        paired: false,
        ..RunOut::default()
    };
    let over = Over {
        areas: &areas,
        plies: &plies,
        materials: &[carbon()],
        rule: &rule,
        strips: &[(1, margin)],
    };
    over.lay(s)
}

#[test]
fn four_ends_are_spread_evenly_over_a_strip() {
    let s = skin(&plate(300.0, 100.0));
    let part = |from: f64, to: f64| rectangle(&s, [from, to], [0.0, 100.0]);
    let areas = [part(0.0, 100.0), part(100.0, 140.0), part(140.0, 300.0)];
    let [a, b, c] = &areas;
    let ends = |margin: f64| -> Vec<f64> {
        let (plies, told) = lay(&s, [a, b, c], margin).unwrap();
        assert_eq!(told.len(), 1);
        assert_eq!((told[0].thick, told[0].thin), (0, 2));
        close(size(&plies[0].area), 30_000.0, 1e-6);
        let mut own: Vec<f64> = plies[2..6].iter().map(|p| size(&p.area) / 100.0).collect();
        own.sort_by(f64::total_cmp);
        let at: Vec<f64> = told[0].ends.iter().map(|e| 100.0 + e.at).collect();
        own.iter().zip(at).for_each(|(a, b)| close(*a, b, 1e-6));
        own
    };
    let third = 40.0 / 3.0;
    let wanted = [100.0, 100.0 + third, 100.0 + 2.0 * third, 140.0];
    (ends(0.0).iter().zip(wanted)).for_each(|(a, b)| close(*a, b, 1e-6));
    let wanted = [104.0, 104.0 + 32.0 / 3.0, 104.0 + 64.0 / 3.0, 136.0];
    (ends(0.1).iter().zip(wanted)).for_each(|(a, b)| close(*a, b, 1e-6));
}

/// From 20 wide to 40: at the middle a third of the way is 9.870 of the first
/// zone, since `a / (a + b) = 1/3` with `b = 0.980581 (30 - a)`.
#[test]
fn ends_fan_out_where_the_strip_gets_wider() {
    let s = skin(&plate(300.0, 100.0));
    let four = |c: [[f64; 2]; 4]| area(&s, &c.map(|p| v(p[0], p[1], 0.0)));
    let a = four([[0.0, 0.0], [100.0, 0.0], [100.0, 100.0], [0.0, 100.0]]);
    let b = four([[100.0, 0.0], [120.0, 0.0], [140.0, 100.0], [100.0, 100.0]]);
    let c = four([[120.0, 0.0], [300.0, 0.0], [300.0, 100.0], [140.0, 100.0]]);
    let areas = [&a, &b, &c];
    let strip = Strip::new(1, &areas, &borders(&areas, 0.05)).unwrap();
    close(strip.width(), 20.0, 1e-6);
    let Part::Some(part) = strip.part(&s, 0, 1.0 / 3.0, 0.01).unwrap() else {
        panic!("a part of it");
    };
    let there = |x: f64| part.contains(v(x, 50.0, 0.0), DVec3::Z);
    assert!(there(109.84) && !there(109.90));
    // Both sides together are the strip.
    let Part::Some(rest) = strip.part(&s, 2, 2.0 / 3.0, 0.01).unwrap() else {
        panic!("a part of it");
    };
    close(size(&part) + size(&rest), 3000.0, 2.0);
    let whole = strip.part(&s, 0, 1.0, 0.01).unwrap();
    assert_eq!(
        (whole, strip.part(&s, 0, 0.0, 0.01).unwrap()),
        (Part::Whole, Part::Nothing)
    );
}

/// A pad with a strip all round. From a straight side the line of the middle is
/// half the way; at a corner it bends outwards round it.
#[test]
fn a_strip_goes_round_a_pad() {
    let s = skin(&plate(200.0, 200.0));
    let field = |a: f64, b: f64| rectangle(&s, [a, b], [a, b]);
    let ring = |outer: &Area, inner: &Area| {
        Area::new(&s, vec![outer.loops[0].clone(), inner.loops[0].clone()]).unwrap()
    };
    let (pad, middle, whole) = (field(80.0, 120.0), field(60.0, 140.0), field(0.0, 200.0));
    let areas = [pad.clone(), ring(&middle, &pad), ring(&whole, &middle)];
    let areas = [&areas[0], &areas[1], &areas[2]];
    let strip = Strip::new(1, &areas, &borders(&areas, 0.05)).unwrap();
    let Part::Some(part) = strip.part(&s, 0, 0.5, 0.01).unwrap() else {
        panic!("a part of it");
    };
    let there = |x: f64, y: f64| part.contains(v(x, y, 0.0), DVec3::Z);
    assert!(there(129.9, 100.0) && !there(130.1, 100.0) && !there(100.0, 100.0));
    // From a corner at (d, d) the pad is d sqrt 2 away, the outside 20 - d.
    let d = 20.0 / (1.0 + 2f64.sqrt());
    assert!(there(119.9 + d, 119.9 + d) && !there(120.1 + d, 120.1 + d));
}

#[test]
fn a_strip_that_touches_a_third_zone_is_refused() {
    let s = skin(&plate(300.0, 100.0));
    let a = rectangle(&s, [0.0, 100.0], [0.0, 100.0]);
    let b = rectangle(&s, [100.0, 140.0], [0.0, 100.0]);
    let c = rectangle(&s, [140.0, 300.0], [0.0, 50.0]);
    let d = rectangle(&s, [140.0, 300.0], [50.0, 100.0]);
    let areas = [&a, &b, &c, &d];
    assert!(Strip::new(1, &areas, &borders(&areas, 0.05)).is_err());
}

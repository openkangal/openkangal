// SPDX-License-Identifier: AGPL-3.0-or-later

use super::{add, block, cut, of, rod, Made};
use crate::cost;
use crate::finding::{Change, Rule};
use crate::printing::{check, ways};
use crate::shop::{PrintLimits, Printing, Shop};
use glam::DVec3;
use kangal_kernel::brep::Solid;

/// A table: a plate on two legs 30 apart.
fn table() -> Solid {
    add(
        block([0.0, 0.0, 20.0], [50.0, 20.0, 25.0]),
        &[
            block([0.0, 0.0, 0.0], [10.0, 20.0, 22.0]),
            block([40.0, 0.0, 0.0], [50.0, 20.0, 22.0]),
        ],
    )
}

#[test]
fn a_wide_bridge_is_found_and_turning_the_part_settles_it() {
    let made = Made::new(table());
    let (part, shop) = (made.part(), Shop::default());
    let limits = PrintLimits::of(&shop, Printing::Filament);
    let all = ways(&part, &limits);
    let best = all[0].up;
    assert!(best.dot(DVec3::Z) < 0.9, "upside down or on its side");
    let p = check(&part, &shop, Printing::Filament, DVec3::Z, Some(best));
    let bridges = of(&p.findings, Rule::Bridge);
    assert_eq!(bridges.len(), 1, "{:?}", p.findings);
    assert!((bridges[0].value - 30.0).abs() < 1e-3);
    assert!(matches!(bridges[0].change, Some(Change::Turn { up }) if up == best));
    // 30 x 20 of ceiling, 20 above the bed.
    assert!((p.way.hanging.below - 12000.0).abs() < 1.0);
    let turned = check(&part, &shop, Printing::Filament, best, Some(best));
    assert!(of(&turned.findings, Rule::Bridge).is_empty());
}

#[test]
fn a_leaning_wall_is_judged_by_its_angle() {
    // An arm 20 out of a column hangs on one side.
    let column = block([0.0, 0.0, 0.0], [10.0, 20.0, 60.0]);
    let arm = block([5.0, 0.0, 40.0], [30.0, 20.0, 50.0]);
    let made = Made::new(add(column, &[arm]));
    let p = check(
        &made.part(),
        &Shop::default(),
        Printing::Filament,
        DVec3::Z,
        None,
    );
    let hanging = of(&p.findings, Rule::Overhang);
    assert_eq!(hanging.len(), 1, "{:?}", p.findings);
    assert!(hanging[0].value.abs() < 1e-6, "flat");
    assert!((hanging[0].limit - 45f64.to_radians()).abs() < 1e-12);
}

#[test]
fn powder_stays_in_a_void_and_behind_a_narrow_hole() {
    let shop = Shop::default();
    let body = || block([0.0, 0.0, 0.0], [40.0, 40.0, 40.0]);
    let room = || block([8.0, 8.0, 8.0], [32.0, 32.0, 32.0]);
    let judge = |s: Solid| {
        let made = Made::new(s);
        let p = check(&made.part(), &shop, Printing::Powder, DVec3::Z, None);
        let volume = |r| of(&p.findings, r).iter().map(|f| f.value).sum::<f64>();
        (volume(Rule::ClosedVoid), volume(Rule::Trapped))
    };
    let (closed, trapped) = judge(cut(body(), &[room()]));
    assert!((closed - 13824.0).abs() < 1.0 && trapped == 0.0);
    // A 2 mm hole: open, but no way out.
    let narrow = rod([20.0, 20.0, 20.0], [20.0, 20.0, 45.0], 1.0);
    let (closed, trapped) = judge(cut(body(), &[room(), narrow]));
    assert!(closed == 0.0);
    assert!((trapped - 13824.0).abs() < 0.15 * 13824.0, "{trapped}");
    // 8 mm let it out.
    let wide = rod([20.0, 20.0, 20.0], [20.0, 20.0, 45.0], 4.0);
    assert_eq!(judge(cut(body(), &[room(), wide])), (0.0, 0.0));
}

#[test]
fn resin_stands_in_a_cup_unless_it_is_drained() {
    let cup = |drained: bool| {
        let mut tools = vec![block([3.0, 3.0, 3.0], [37.0, 37.0, 50.0])];
        if drained {
            tools.push(rod([20.0, 20.0, -5.0], [20.0, 20.0, 10.0], 4.0));
        }
        Made::new(cut(block([0.0; 3], [40.0; 3]), &tools))
    };
    let shop = Shop::default();
    let count = |m: Made| {
        let p = check(&m.part(), &shop, Printing::Resin, DVec3::Z, None);
        of(&p.findings, Rule::Cup).len()
    };
    assert_eq!(count(cup(false)), 1);
    assert_eq!(count(cup(true)), 0);
}

#[test]
fn a_part_longer_than_the_machine_and_a_thin_wall_are_refused() {
    let plate = block([0.0; 3], [400.0, 30.0, 0.5]);
    let made = Made::new(plate);
    let shop = Shop::default();
    let p = check(&made.part(), &shop, Printing::Filament, DVec3::Z, None);
    let large = of(&p.findings, Rule::TooLarge);
    assert_eq!(large.len(), 1);
    assert_eq!((large[0].value.round(), large[0].limit), (400.0, 220.0));
    assert!((of(&p.findings, Rule::ThinWall)[0].value - 0.5).abs() < 1e-3);
    let e = cost::printing(&made.part(), &shop, Printing::Filament, &p);
    // 6 cm³ at 15 an hour, and 0.5 mm at 40 an hour.
    let hours = 6.0 / 15.0 + 0.5 / 40.0;
    assert!((e.lines[1].minutes - 60.0 * hours).abs() < 0.01);
}

/// Lying on its side the table hangs nowhere; a sloping way leaves steps.
#[test]
fn the_search_weighs_what_it_is_told_to() {
    use crate::printing::search::{search, steps, Weights};
    let made = Made::new(table());
    let part = made.part();
    let limits = PrintLimits::of(&Shop::default(), Printing::Filament);
    let only = |support: f64, height: f64, steps: f64| Weights {
        support,
        height,
        steps,
        hanging: 0.0,
    };
    let best = |w: Weights| {
        let all = search(&part, &limits, 0.2, w, 40, &|| false);
        assert!(all.len() > 46, "{} ways", all.len());
        assert!(all
            .windows(2)
            .all(|p| !p[1].way.fits || p[0].score <= p[1].score));
        all[0].clone()
    };
    assert!(best(only(1.0, 0.0, 0.0)).way.hanging.below < 1.0);
    // 50 x 20 x 25: lowest on its long side.
    assert!((best(only(0.0, 1.0, 0.0)).way.size[2] - 20.0).abs() < 1.0);
    let flat = best(only(0.0, 0.0, 1.0));
    assert!(flat.steps < 1e-9, "{:?}", flat.way.up);
    // Standing on an edge at 45° every face but the two ends has steps.
    let up = DVec3::new(0.0, 1.0, 1.0).normalize();
    let ends = 2.0 * (50.0 * 5.0 + 0.0) / part.mesh.area();
    let mean = steps(&part, up, 0.2);
    assert!(
        mean > 0.2 * 0.7 * (0.7 - ends) && mean < 0.2 * 0.7072,
        "{mean}"
    );
}

/// The areas and rooms worked out by hand in docs/design/additive.md, "Wishes
/// about faces".
#[test]
fn what_hangs_has_the_area_and_the_room_below_it() {
    use crate::printing::overhang::overhangs;
    let limits = PrintLimits {
        overhang: 45f64.to_radians(),
        bridge: 5.0,
        ..PrintLimits::of(&Shop::default(), Printing::Filament)
    };
    let hangs = |s: Solid, up: DVec3| {
        let made = Made::new(s);
        let found = overhangs(&made.part(), &limits, up);
        let area: f64 = found.hanging.iter().map(|h| h.area).sum();
        (area, found.below)
    };
    let near = |(a, v): (f64, f64), (a1, v1): (f64, f64)| {
        assert!((a - a1).abs() <= 0.01 * a1, "{a} mm² for {a1}");
        assert!((v - v1).abs() <= 0.01 * v1, "{v} mm³ for {v1}");
    };
    // A bridge, 40 by 10 at 20.
    let bridge = add(
        block([-10.0, 0.0, 20.0], [50.0, 10.0, 25.0]),
        &[
            block([-10.0, 0.0, 0.0], [0.0, 10.0, 21.0]),
            block([40.0, 0.0, 0.0], [50.0, 10.0, 21.0]),
        ],
    );
    near(hangs(bridge, DVec3::Z), (400.0, 8000.0));
    // A cube on a face, an edge and a corner: at the limit is not beyond it.
    for up in [
        DVec3::Z,
        DVec3::new(1.0, 0.0, 1.0),
        DVec3::new(1.0, 1.0, 1.0),
    ] {
        let cube = block([0.0; 3], [10.0; 3]);
        assert_eq!(hangs(cube, up.normalize()).0, 0.0, "{up}");
    }
}

/// A top 40 x 40 x 5 on a stem 10 x 10 x 20.
fn mushroom() -> Solid {
    add(
        block([0.0, 0.0, 20.0], [40.0, 40.0, 25.0]),
        &[block([15.0, 15.0, 0.0], [25.0, 25.0, 21.0])],
    )
}

/// The flat face that looks along `n`, the largest of them.
fn looks(part: &crate::Part, n: DVec3) -> usize {
    let all = (0..part.solid.faces.len()).filter(|f| part.on(*f)[0].n.dot(n) > 0.999);
    all.max_by(|a, b| part.area(*a).total_cmp(&part.area(*b)))
        .expect("a face that way")
}

#[test]
fn a_face_kept_clean_changes_the_way_up() {
    use crate::printing::search::{search_with, Weights};
    use crate::printing::{Against, Wishes};
    let made = Made::new(mushroom());
    let part = made.part();
    let limits = PrintLimits {
        overhang: 45f64.to_radians(),
        bridge: 5.0,
        ..PrintLimits::of(&Shop::default(), Printing::Filament)
    };
    let weights = Weights {
        support: 1.0,
        height: 0.1,
        steps: 0.0,
        hanging: 0.0,
    };
    let best = |wishes: &Wishes| {
        let all = search_with(&part, &limits, 0.2, (weights, wishes), 0, &|| false);
        all.expect("nothing has to lie down")
    };
    let free = best(&Wishes::default());
    assert!(free[0].way.up.dot(DVec3::Z) < -0.999, "top down");
    assert_eq!(free[0].way.hanging.below, 0.0);
    let stem_down = free.iter().find(|r| r.way.up.dot(DVec3::Z) > 0.999);
    let stem_down = &stem_down.expect("an axis").way.hanging;
    assert!((stem_down.below - 30000.0).abs() < 300.0);
    let top = looks(&part, DVec3::Z);
    let clean = best(&Wishes {
        clean: vec![top],
        ..Wishes::default()
    });
    // On its side only the stem hangs: 200 mm² at 15.
    let side = &clean[0];
    assert!(side.way.up.z.abs() < 1e-3 && side.touched() == 0.0);
    assert!((side.way.hanging.below - 3000.0).abs() < 60.0);
    assert!((side.way.size[2] - 40.0).abs() < 1e-6);
    let down = clean.iter().find(|r| r.way.up.dot(DVec3::Z) < -0.999);
    let said = &down.expect("still listed").against;
    assert!(matches!(said[..], [Against::OnPlate(f, a)] if f == top && (a - 1600.0).abs() < 1.0));
}

#[test]
fn a_face_that_must_lie_down_leaves_one_way_or_none() {
    use crate::printing::{NotDown, Wishes};
    let made = Made::new(mushroom());
    let part = made.part();
    let down = |down: Vec<usize>| {
        let wishes = Wishes {
            down,
            ..Wishes::default()
        };
        wishes.forced(&part)
    };
    let (top, side) = (looks(&part, DVec3::Z), looks(&part, DVec3::X));
    let up = down(vec![top]).expect("it is flat").expect("one way");
    assert!((up + DVec3::Z).length() < 1e-9);
    assert_eq!(down(vec![top, side]), Err(NotDown::Apart(top, side)));
    // The underside of the top: the stem stands out below it.
    let under = looks(&part, -DVec3::Z);
    assert_eq!(down(vec![under]), Err(NotDown::NotLowest(under)));
    assert_eq!(down(Vec::new()), Ok(None));
}

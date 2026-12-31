// SPDX-License-Identifier: AGPL-3.0-or-later

use super::{add, block, cut, of, rod, Made};
use crate::cost;
use crate::finding::{Change, Rule, Weight};
use crate::machining::{check, check_as, Asked, Hold, Kind, Machine, Machined};
use crate::shop::{Cutter, Limit, Shop, Stuff};
use glam::DVec3;
use kangal_kernel::brep::Solid;

fn milled(made: &Made, machine: Machine) -> Machined {
    check(&made.part(), &Shop::default(), machine, Stuff::LightMetal)
}

/// An angle bracket with four 9 mm holes in its foot and two in its back.
fn bracket() -> Solid {
    let body = add(
        block([0.0, 0.0, 0.0], [80.0, 60.0, 10.0]),
        &[block([0.0, 0.0, 0.0], [80.0, 10.0, 50.0])],
    );
    let foot = [(12.0, 25.0), (68.0, 25.0), (12.0, 48.0), (68.0, 48.0)];
    let mut tools: Vec<Solid> = foot
        .iter()
        .map(|(x, y)| rod([*x, *y, -5.0], [*x, *y, 15.0], 4.5))
        .collect();
    for x in [20.0, 60.0] {
        tools.push(rod([x, -5.0, 35.0], [x, 15.0, 35.0], 4.5));
    }
    cut(body, &tools)
}

#[test]
fn a_plain_bracket_is_made_in_two_or_three_clampings() {
    let made = Made::new(bracket());
    let m = milled(&made, Machine::ThreeAxes);
    assert_eq!(m.holes.len(), 6);
    assert!(m.holes.iter().all(|h| h.open == [true; 2]));
    assert!(
        of(&m.findings, Rule::Unreached).is_empty(),
        "{:?}",
        m.findings
    );
    // The inner corner runs along x: a flat tool from above leaves it sharp.
    assert!(of(&m.findings, Rule::SharpCorner).is_empty());
    assert!(of(&m.findings, Rule::OddHole).is_empty(), "9 mm is M8's");
    assert!((2..=3).contains(&m.setups()), "{}", m.setups());
}

#[test]
fn a_pocket_behind_a_wall_is_reached_by_no_tool() {
    // A room inside the foot whose only way out is a 12 mm window: what lies
    // beside the window has material on both sides.
    let body = block([0.0, 0.0, 0.0], [80.0, 60.0, 40.0]);
    let room = block([20.0, 15.0, 10.0], [60.0, 45.0, 30.0]);
    let window = block([34.0, 24.0, 25.0], [46.0, 36.0, 45.0]);
    let made = Made::new(cut(body, &[room, window]));
    let m = milled(&made, Machine::ThreeAxes);
    let unreached = of(&m.findings, Rule::Unreached);
    assert!(!unreached.is_empty());
    let part = made.part();
    // The ceiling of the room at z = 30 is among them, the floor is not
    // reached wholly.
    let ceiling = unreached.iter().any(|f| {
        let face = f.place.faces[0];
        let s = part.on(face)[0];
        (s.p.z - 30.0).abs() < 1e-6 && s.n.z < -0.9
    });
    assert!(ceiling, "{unreached:?}");
    assert!(unreached.iter().all(|f| f.weight == Weight::Cannot));
}

#[test]
fn a_square_pocket_gets_rounds_the_tool_can_make() {
    let body = block([0.0, 0.0, 0.0], [80.0, 60.0, 30.0]);
    let pocket = block([20.0, 15.0, 10.0], [60.0, 45.0, 40.0]);
    let made = Made::new(cut(body, &[pocket]));
    let m = milled(&made, Machine::ThreeAxes);
    let sharp = of(&m.findings, Rule::SharpCorner);
    assert_eq!(sharp.len(), 1, "one finding with four places: {sharp:?}");
    assert_eq!(sharp[0].place.edges.len(), 4);
    let Some(Change::Fillet { edges, radius }) = &sharp[0].change else {
        panic!("a fillet is offered");
    };
    assert_eq!(edges.len(), 4);
    // 20 deep over 4 diameters: a 5 mm tool, 2.5 and room to roll.
    assert!((*radius - 2.7).abs() < 1e-9, "{radius}");
}

#[test]
fn a_deep_slot_and_a_thin_wall_are_measured() {
    // Two slots 3 wide and 24 deep leave a wall of 0.6 between them.
    let body = block([0.0, 0.0, 0.0], [60.0, 40.0, 30.0]);
    let slots = [
        block([20.0, -5.0, 6.0], [23.0, 45.0, 35.0]),
        block([23.6, -5.0, 6.0], [26.6, 45.0, 35.0]),
    ];
    let made = Made::new(cut(body, &slots));
    let m = milled(&made, Machine::ThreeAxes);
    let gaps = of(&m.findings, Rule::NarrowGap);
    assert_eq!(gaps.len(), 2, "{gaps:?}");
    assert!((gaps[0].value - 8.0).abs() < 1e-3);
    let walls = of(&m.findings, Rule::ThinWall);
    assert_eq!(walls.len(), 1, "{walls:?}");
    assert!((walls[0].value - 0.6).abs() < 1e-3);
    let Some(Change::Thicken { by, .. }) = &walls[0].change else {
        panic!("a thicker wall is offered");
    };
    assert!((by - 0.2).abs() < 1e-3);
}

#[test]
fn a_hole_is_judged_by_depth_and_size() {
    let body = block([0.0, 0.0, 0.0], [40.0, 40.0, 70.0]);
    let tools = [
        rod([10.0, 10.0, -5.0], [10.0, 10.0, 75.0], 2.5),
        rod([30.0, 30.0, -5.0], [30.0, 30.0, 75.0], 5.03),
    ];
    let made = Made::new(cut(body, &tools));
    let m = milled(&made, Machine::ThreeAxes);
    let deep = of(&m.findings, Rule::DeepHole);
    assert_eq!(deep.len(), 1);
    assert!((deep[0].value - 14.0).abs() < 1e-6);
    let odd = of(&m.findings, Rule::OddHole);
    assert_eq!(odd.len(), 1);
    assert!((odd[0].value - 10.06).abs() < 1e-9 && (odd[0].limit - 10.1).abs() < 1e-9);
}

/// A lying bar of 40, and one with a pin beside its middle: blanks and machines are held against its size, not that of its triangles.
#[test]
fn the_box_and_the_round_of_a_part_are_those_of_its_faces() {
    let bar = Made::new(rod([0.0; 3], [100.0, 0.0, 0.0], 20.0));
    let part = bar.part();
    let size = part.hi - part.lo;
    assert!(
        size.distance(DVec3::new(100.0, 40.0, 40.0)) < 1e-8,
        "{size}"
    );
    // A crank: its pin of 8 about a line 15 off reaches 23 from the axis.
    let pin = rod([100.0, 9.0, 12.0], [130.0, 9.0, 12.0], 8.0);
    let crank = Made::new(add(rod([0.0; 3], [100.0, 0.0, 0.0], 20.0), &[pin]));
    let m = milled(&crank, Machine::Lathe);
    let t = m.turned.as_ref().expect("a round part");
    assert!((t.diameter - 46.0).abs() < 1e-5, "{}", t.diameter);
    assert!((t.length - 130.0).abs() < 1e-8, "{}", t.length);
}

#[test]
fn a_stepped_shaft_is_turned_and_its_flat_is_milled() {
    let shaft = add(
        rod([0.0, 0.0, 0.0], [0.0, 0.0, 60.0], 20.0),
        &[rod([0.0, 0.0, 50.0], [0.0, 0.0, 110.0], 12.0)],
    );
    let flat = block([9.0, -20.0, 80.0], [30.0, 20.0, 120.0]);
    let made = Made::new(cut(shaft, &[flat]));
    let m = milled(&made, Machine::Lathe);
    let t = m.turned.as_ref().expect("a round part");
    assert!((t.diameter - 40.0).abs() < 1e-6 && (t.length - 110.0).abs() < 1e-6);
    assert!(
        of(&m.findings, Rule::Unreached).is_empty(),
        "{:?}",
        m.findings
    );
    assert_eq!(m.plan.setups.len(), 1, "one more for the flat");
    // Beside it a mill alone needs more.
    assert!(milled(&made, Machine::ThreeAxes).setups() >= 2);
}

#[test]
fn a_tilting_table_saves_clampings_and_the_estimate_names_its_values() {
    let made = Made::new(bracket());
    let (three, tilting) = (Machine::ThreeAxes, Machine::Tilting);
    let (a, b) = (milled(&made, three), milled(&made, tilting));
    assert!(b.setups() <= a.setups());
    let shop = Shop::default();
    let e = cost::machining(&made.part(), &shop, three, Stuff::LightMetal, 2700.0, &a);
    assert!(e.minutes() > 0.0);
    assert!(e.lines.iter().all(|l| !l.from.is_empty()));
    // More pieces share the setting up.
    let priced = super::cost::asked();
    let money = |e: &cost::Estimate| e.priced(&priced).total().whole().unwrap();
    assert!(money(&e.of_pieces(1000.0)) < money(&e));
}

fn held(made: &Made, machine: Machine, hold: Hold) -> Machined {
    let asked = Asked {
        machine,
        hold,
        ..Asked::default()
    };
    check_as(&made.part(), &Shop::default(), &asked)
}

/// Its sides are reached in two clampings however it is held, but the vice
/// takes hold of another pair of them the second time.
#[test]
fn a_block_is_held_by_the_blank_and_then_by_two_finished_sides() {
    let made = Made::new(block([0.0, 0.0, 0.0], [100.0, 60.0, 40.0]));
    let vice = Hold {
        kinds: vec![Kind::Vice],
        ..Hold::default()
    };
    let m = held(&made, Machine::ThreeAxes, vice.clone());
    assert_eq!((m.setups(), m.plan.least), (2, Some(2)));
    let how: Vec<_> = m
        .plan
        .setups
        .iter()
        .map(|s| s.held.clone().unwrap())
        .collect();
    assert!(how[0].blank && how[0].faces.is_empty());
    assert!(!how[1].blank && how[1].faces.len() == 2);
    assert!(
        of(&m.findings, Rule::NotHeld).is_empty(),
        "{:?}",
        m.findings
    );
    // Nothing may touch it: the side it stands on is left, whatever is longer.
    let free = Hold {
        free: (0..6).collect(),
        longer: true,
        ..vice
    };
    let m = held(&made, Machine::ThreeAxes, free);
    assert_eq!(m.setups(), 1);
    let left = of(&m.findings, Rule::NotHeld);
    assert_eq!(left.len(), 1, "{:?}", m.findings);
    assert_eq!(left[0].weight, Weight::Cannot);
    // Without a look at what holds it nothing of this is said.
    let m = milled(&made, Machine::ThreeAxes);
    assert_eq!(m.plan.least, None);
    assert!(m.plan.setups.iter().all(|s| s.held.is_none()));
}

/// A wall 60 high beside a floor: a tool that stands 40 out of a holder 40
/// across does not get to the floor beside the wall.
#[test]
fn a_holder_that_meets_a_wall_says_how_long_the_tool_must_be() {
    let body = add(
        block([0.0, 0.0, 0.0], [200.0, 200.0, 10.0]),
        &[block([80.0, 0.0, 0.0], [120.0, 200.0, 70.0])],
    );
    let made = Made::new(body);
    let look = |out: f64| {
        let mut shop = Shop::default();
        shop.tables.cutters.push(Cutter {
            id: "10 mm".into(),
            steps: vec![[out, 10.0], [50.0, 40.0]],
        });
        check(&made.part(), &shop, Machine::ThreeAxes, Stuff::LightMetal)
    };
    let short = look(40.0);
    let meets = of(&short.findings, Rule::HolderMeets);
    assert!(!meets.is_empty(), "{:?}", short.findings);
    for f in meets {
        assert_eq!(f.value, 40.0);
        assert!(f.limit > 40.0 && f.limit < 63.0, "{}", f.limit);
    }
    let long = look(70.0);
    assert!(of(&long.findings, Rule::HolderMeets).is_empty());
    assert!(of(&long.findings, Rule::Unreached).is_empty());
}

/// Two slots leave a wall 24 high between them.
#[test]
fn a_thin_wall_gives_way_under_the_cut_and_a_thick_one_does_not() {
    let wall = |thick: f64| {
        let body = block([0.0, 0.0, 0.0], [100.0, 160.0, 30.0]);
        let slots = [
            block([20.0, -5.0, 6.0], [40.0, 165.0, 35.0]),
            block([40.0 + thick, -5.0, 6.0], [60.0 + thick, 165.0, 35.0]),
        ];
        Made::new(cut(body, &slots))
    };
    let shop = Shop::default();
    let look = |made: &Made| check(&made.part(), &shop, Machine::ThreeAxes, Stuff::LightMetal);
    let thin = look(&wall(1.0));
    let found = of(&thin.findings, Rule::PushedWall);
    assert_eq!(found.len(), 1, "{:?}", thin.findings);
    // By hand: 350 x 0.05^0.75 x 1.3 / 2 = 24.05 N at the end of the wall, a
    // strip as wide as it is high.
    let plate = 70_000.0 / (12.0 * (1.0 - 0.33 * 0.33));
    let bends = 24.05 * 24.0_f64.powi(2) / (3.0 * plate);
    assert!(found[0].value > bends && found[0].value < 1.05 * bends);
    assert!(of(&look(&wall(3.0)).findings, Rule::PushedWall).is_empty());
    assert_eq!(shop.get(Limit::CutGives), 0.05);
}

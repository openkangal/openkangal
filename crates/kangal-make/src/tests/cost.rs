// SPDX-License-Identifier: AGPL-3.0-or-later
//! Costs held against sums done by hand (docs/design/cost.md, "Checks").

use super::*;
use crate::cost::over::{cheapest, crossing, places, Along, Choice};
use crate::cost::{self, Blank, Estimate, Item, Share};
use crate::machining::{self, Machine};
use crate::shop::{Limit, Shop, Stuff};
use kangal_base::price::{Per, Price, Unknown};

/// A shop whose prices are all known: hours at 60, material at 4 a
/// kilogram, moulds at 8000 and 2000.
pub fn asked() -> Shop {
    let mut shop = Shop::default();
    for l in Limit::ALL {
        let amount = match l.usual_per() {
            Some(Per::Hour) => 60.0,
            Some(Per::Kilogram) => 4.0,
            Some(Per::SquareMetre) => 30.0,
            Some(_) if *l == Limit::MouldingTool => 8000.0,
            Some(_) => 2000.0,
            None => continue,
        };
        shop.set(*l, amount).unwrap();
    }
    shop
}

/// A plate of 96 x 46 x 6 without holes: with 2 mm to take off all round its
/// block is 100 x 50 x 10.
fn plate(shop: &Shop) -> Estimate {
    let made = Made::new(block([0.0; 3], [96.0, 46.0, 6.0]));
    let part = made.part();
    let stuff = Stuff::LightMetal;
    let m = machining::check(&part, shop, Machine::ThreeAxes, stuff);
    cost::machining(&part, shop, Machine::ThreeAxes, stuff, 2700.0, &m)
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6 * b.abs().max(1.0), "{a} for {b}");
}

#[test]
fn a_milled_plate_costs_what_the_sum_by_hand_says() {
    let shop = asked();
    let e = plate(&shop);
    let p = e.priced(&shop);
    // 50 cm³ of 2.7 g/cm³ at 4 a kilogram.
    close(p.share(Share::Material).whole().unwrap(), 0.135 * 4.0);
    // Off the block: 50 - 26.496 cm³ at 60 cm³ a minute, and an hour is 60.
    close(p.sum(|i| i == Item::Roughing).known, 23.504 / 60.0);
    // Its skin of 105.36 cm² at 20 cm² a minute.
    let skin = 2.0 * (96.0 * 46.0 + 96.0 * 6.0 + 46.0 * 6.0) / 100.0;
    close(p.sum(|i| i == Item::Finishing).known, skin / 20.0);
    // 20 minutes for each clamping, shared by ten pieces.
    let clampings = p.sum(|i| i == Item::Loading).known / 3.0;
    close(p.share(Share::Setup).known, clampings * 20.0 / 10.0);
    let shares = Share::ALL.iter().map(|s| p.share(*s).known).sum::<f64>();
    close(p.total().whole().unwrap(), shares);
    // By 200 pieces only the setting up gets less.
    let many = e.of_pieces(200.0).priced(&shop);
    close(many.share(Share::Setup).known, clampings * 0.1);
    close(many.share(Share::Work).known, p.share(Share::Work).known);
}

#[test]
fn a_price_that_is_missing_is_named_and_makes_the_cost_at_least() {
    let mut shop = asked();
    shop.forget(Limit::PriceLight);
    let e = plate(&shop);
    let p = e.priced(&shop);
    assert_eq!(p.missing, [(Limit::PriceLight, Unknown::NotGiven)]);
    assert_eq!(p.total().whole(), None);
    assert!(p.total().known > 0.0);
    // The work alone is known.
    assert!(p.share(Share::Work).whole().is_some());
}

#[test]
fn material_is_priced_by_weight_length_area_or_piece_of_stock() {
    let blank = Blank {
        size: [100.0, 50.0, 10.0],
        ..Blank::loose(0.135)
    };
    let takes = |per| blank.takes(per).unwrap();
    close(takes(Per::Metre), 0.1);
    close(takes(Per::SquareMetre), 0.005);
    close(takes(Per::Piece), 1.0);
    // A bar of 3 m gives 30; a plate of 1000 x 500 x 10 gives 100.
    close(takes(Per::Stock([3000.0, 50.0, 10.0])), 1.0 / 30.0);
    close(takes(Per::Stock([1000.0, 500.0, 10.0])), 0.01);
    // Sides that are open are no longer than one blank needs: still 30, and
    // 200 of the plate; a bar of 40 has them on edge, four across.
    close(takes(Per::Stock([3000.0, 0.0, 0.0])), 1.0 / 30.0);
    close(takes(Per::Stock([3000.0, 50.0, 0.0])), 1.0 / 30.0);
    close(takes(Per::Stock([2000.0, 500.0, 0.0])), 1.0 / 200.0);
    close(takes(Per::Stock([3000.0, 40.0, 0.0])), 1.0 / 120.0);
    assert_eq!(
        blank.takes(Per::Stock([3000.0, 40.0, 10.0])),
        Err(Unknown::Fit)
    );
    let sheet = Blank {
        size: [300.0, 200.0, 2.0],
        sheet: true,
        nest: 0.5,
        weight: 1.0,
    };
    close(sheet.takes(Per::SquareMetre).unwrap(), 0.12);
    // 2000 x 1000: 6 by 5, or 10 by 3.
    let stock = Per::Stock([2000.0, 1000.0, 2.0]);
    close(sheet.takes(stock).unwrap(), 1.0 / 30.0);
    // A strip told by its length: 6, one after the other.
    let strip = Per::Stock([2000.0, 0.0, 2.0]);
    close(sheet.takes(strip).unwrap(), 1.0 / 6.0);
    let thicker = Per::Stock([2000.0, 1000.0, 4.0]);
    assert_eq!(sheet.takes(thicker), Err(Unknown::Fit));
    assert_eq!(Blank::loose(1.0).takes(Per::Metre), Err(Unknown::Per));
}

#[test]
fn another_way_gets_cheaper_at_the_price_and_the_count_worked_out() {
    let shop = asked();
    let milled = plate(&shop);
    let mut buying = shop.clone();
    let bought = Estimate::bought(&shop);
    let own = Choice {
        estimate: &milled,
        shop: &shop,
    };
    let along = Along::Price(Limit::PriceLight);
    // Bought for what it costs with aluminium at 3.
    let at_three = own.at(along, 3.0).unwrap();
    buying.set(Limit::PartPrice, at_three).unwrap();
    let other = Choice {
        estimate: &bought,
        shop: &buying,
    };
    let c = crossing(own, other, along, [2.0, 5.0]).unwrap();
    close(c.at, 3.0);
    assert!(c.then_second && own.follows(along) && !other.follows(along));
    assert!(crossing(own, other, along, [3.5, 5.0]).is_none());
    // Bought for what 40 pieces cost each: from 41 on it is made here.
    let at_forty = own.at(Along::Pieces, 40.0).unwrap();
    buying.set(Limit::PartPrice, at_forty).unwrap();
    let other = Choice {
        estimate: &bought,
        shop: &buying,
    };
    let c = crossing(own, other, Along::Pieces, [1.0, 1000.0]).unwrap();
    assert_eq!((c.at, c.then_second), (41.0, false));
    let all = cheapest(&[own, other], Along::Pieces, [1.0, 1000.0]);
    assert_eq!(all, [(1.0, 1), (41.0, 0)]);
    let counts = places(Along::Pieces, [1.0, 1000.0], 7);
    assert_eq!(counts, [1.0, 3.0, 10.0, 32.0, 100.0, 316.0, 1000.0]);
}

#[test]
fn a_coat_and_work_by_hand_are_counted_when_there_are_any() {
    let made = Made::new(block([0.0; 3], [100.0, 100.0, 100.0]));
    let mut shop = asked();
    let mut e = Estimate::bought(&shop);
    e.finish(&made.part(), &shop, false);
    assert_eq!(e.lines.len(), 1);
    shop.set(Limit::HandTime, 5.0).unwrap();
    e.finish(&made.part(), &shop, true);
    // Five minutes at 60 an hour, and 0.06 m² at 30.
    close(e.priced(&shop).share(Share::Finishing).known, 5.0 + 1.8);
}

#[test]
fn a_price_for_an_hour_buys_no_material() {
    let mut shop = asked();
    assert!(!shop.set_price(Limit::PriceLight, Price::new(3.0, Per::Hour)));
}

/// What a part costs, sawn from a bar when it is one.
fn sawn(solid: kangal_kernel::brep::Solid, shop: &Shop) -> Option<(cost::Bar, Estimate)> {
    let made = Made::new(solid);
    let part = made.part();
    let m = machining::check(&part, shop, Machine::ThreeAxes, Stuff::Steel);
    let bar = cost::bar(&part, shop, &m)?;
    let e = bar.estimate(shop, Stuff::Steel, 7850.0, &m, Limit::MillRate);
    Some((bar, e))
}

#[test]
fn a_tube_of_a_metre_is_sawn_and_drilled_not_milled() {
    let shop = asked();
    let outer = block([0.0; 3], [1000.0, 40.0, 40.0]);
    let inner = block([-1.0, 3.0, 3.0], [1001.0, 37.0, 37.0]);
    let tube = cut(outer, &[inner]);
    let (bar, e) = sawn(tube.clone(), &shop).expect("a tube");
    let section = 40.0 * 40.0 - 34.0 * 34.0;
    close(bar.length, 1000.0);
    close(bar.section, section);
    let p = e.priced(&shop);
    // A metre and a saw cut of 3 mm, at 4 a kilogram.
    let mass = section * 1003.0 * 7850.0 * 1e-9;
    close(p.share(Share::Material).whole().unwrap(), 4.0 * mass);
    close(p.sum(|i| i == Item::Sawing).known, section / 100.0 / 40.0);
    for item in [Item::Roughing, Item::Finishing, Item::Drilling] {
        assert!(e.lines.iter().all(|l| l.item != item), "{item:?}");
    }
    // Two holes across go through both walls: four of 3 mm.
    let hole = |x: f64| rod([x, 20.0, -5.0], [x, 20.0, 45.0], 5.0);
    let (bar, e) = sawn(cut(tube, &[hole(100.0), hole(900.0)]), &shop).expect("a tube");
    assert_eq!(bar.holes.len(), 4);
    let minutes = e.lines.iter().find(|l| l.item == Item::Drilling).unwrap();
    close(minutes.minutes, 12.0 / 150.0);
}

#[test]
fn a_mitre_is_a_saw_cut_and_a_pocket_or_a_short_block_is_not() {
    let shop = asked();
    let beam = || block([0.0; 3], [500.0, 40.0, 20.0]);
    // Off along x + y = 490.
    let frame = kangal_kernel::geom::Frame::new(
        glam::DVec3::new(510.0, -20.0, -10.0),
        glam::DVec3::Z,
        glam::DVec3::new(1.0, 1.0, 0.0).normalize(),
    )
    .unwrap();
    let off = kangal_kernel::primitive::make_box(&frame, 90.0, 90.0, 40.0).unwrap();
    let mitred = cut(beam(), &[off]);
    let (bar, _) = sawn(mitred, &shop).expect("a bar with a mitre");
    close(bar.length, 490.0);
    close(bar.section, 800.0);
    let pocket = block([200.0, 10.0, 10.0], [260.0, 30.0, 30.0]);
    assert!(sawn(cut(beam(), &[pocket]), &shop).is_none());
    assert!(sawn(block([0.0; 3], [96.0, 46.0, 6.0]), &shop).is_none());
}

#[test]
fn ten_threads_cost_ten_tappings() {
    let shop = asked();
    let of = |threads, fits| {
        let mut e = Estimate::default();
        e.fine(cost::Fine { threads, fits }, &shop, Limit::MillRate);
        e.minutes()
    };
    close(of(1, 0), 20.0 / 60.0);
    close(of(10, 0), 10.0 * of(1, 0));
    close(of(0, 3), 2.0);
    assert_eq!(of(0, 0), 0.0);
}

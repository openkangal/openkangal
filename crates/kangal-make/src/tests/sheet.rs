// SPDX-License-Identifier: AGPL-3.0-or-later

use super::of;
use crate::cost;
use crate::finding::{Change, Rule};
use crate::sheet::bend_rows::Strokes;
use crate::sheet::{air_force, check, check_with, ratio_of_strain, Basis, Metal};
use crate::shop::{Limit, Punch, Shop};
use glam::DVec2;
use kangal_kernel::geom::Plane;
use kangal_kernel::profile::Curve2;
use kangal_kernel::sheet::{
    plate_from_curves, wall_on_edge, BendSide, EdgeRef, MaterialSide, SheetParams, SheetPart,
    WallOnEdgeSpec,
};

fn rectangle(w: f64, h: f64) -> Vec<Curve2> {
    let p = [(0.0, 0.0), (w, 0.0), (w, h), (0.0, h)].map(DVec2::from);
    (0..4)
        .map(|i| Curve2::Line {
            a: p[i],
            b: p[(i + 1) % 4],
        })
        .collect()
}

/// A 60 x 40 plate of 2 with holes, a wall bent up at its edge x = 60.
fn angle(radius: f64, height: f64, holes: &[(f64, f64, f64)]) -> SheetPart {
    let mut curves = rectangle(60.0, 40.0);
    curves.extend(holes.iter().map(|(x, y, r)| Curve2::Circle {
        center: DVec2::new(*x, *y),
        radius: *r,
    }));
    let params = SheetParams::new(2.0, radius);
    let plate =
        plate_from_curves(&Plane::XY, &curves, 1e-6, &params, MaterialSide::Positive).unwrap();
    let outer = &plate.part.walls[0].region.outer.points;
    let at = |i: usize| outer[i % outer.len()];
    let edge = (0..4)
        .find(|i| at(*i).x > 59.0 && at(*i + 1).x > 59.0)
        .expect("the edge at x = 60");
    let right = std::f64::consts::FRAC_PI_2;
    let spec = WallOnEdgeSpec::new(EdgeRef { wall: 0, edge }, height, right, BendSide::Positive);
    wall_on_edge(&plate.part, &spec).unwrap().part
}

#[test]
fn a_well_made_angle_has_no_findings() {
    let sheet = angle(2.0, 30.0, &[(30.0, 20.0, 4.0)]);
    let solid = sheet.solid().unwrap();
    let s = check(&sheet, &solid, &Shop::default(), &Metal::default());
    assert!(s.findings.is_empty(), "{:?}", s.findings);
    assert_eq!((s.work.bends, s.work.outlines), (1, 2));
    let e = cost::sheet(&Shop::default(), &sheet, &s.work, 7850.0);
    assert!(e.minutes() > 0.0);
}

#[test]
fn a_tight_bend_a_hole_beside_it_and_a_short_flange_are_found() {
    let sheet = angle(1.0, 6.0, &[(54.0, 20.0, 2.0), (3.0, 20.0, 0.8)]);
    let solid = sheet.solid().unwrap();
    let s = check(&sheet, &solid, &Shop::default(), &Metal::default());
    let bend = of(&s.findings, Rule::BendRadius);
    assert_eq!(bend.len(), 1);
    assert_eq!(bend[0].change, Some(Change::Bend { radius: 2.0 }));
    assert_eq!(bend[0].place.faces.len(), 2, "inside and outside");
    // The plate ends at 60 - 3; the hole at 56; the radius is 1.
    let near = of(&s.findings, Rule::HoleAtBend);
    assert_eq!(near.len(), 1);
    assert!((near[0].value - 2.0).abs() < 0.02 && (near[0].limit - 6.0).abs() < 1e-9);
    assert!(!near[0].place.faces.is_empty());
    assert_eq!(of(&s.findings, Rule::SmallHole).len(), 1);
    assert_eq!(of(&s.findings, Rule::HoleAtEdge).len(), 1);
    let short = of(&s.findings, Rule::ShortFlange);
    assert_eq!(short.len(), 1);
    assert!((short[0].value - 6.0).abs() < 1e-6 && short[0].limit == 8.0);
}

#[test]
fn the_least_radius_follows_the_metal_and_says_what_it_rests_on() {
    let sheet = angle(2.0, 30.0, &[]);
    let solid = sheet.solid().unwrap();
    let mut shop = Shop::default();
    let look = |shop: &Shop, metal: Metal| {
        let s = check(&sheet, &solid, shop, &metal);
        let tight = of(&s.findings, Rule::BendRadius).first().map(|f| f.limit);
        (tight, s.basis)
    };
    // Radius 2 in 2 mm: enough for a soft sheet, not for a hard one.
    let own = |least_bend| Metal {
        least_bend: Some(least_bend),
        ..Metal::default()
    };
    assert_eq!(look(&shop, Metal::default()), (None, Basis::Shop));
    assert_eq!(look(&shop, own(1.0)), (None, Basis::Metal));
    assert_eq!(look(&shop, own(4.0)), (Some(8.0), Basis::Metal));
    let brittle = Metal {
        breaking_strain: Some(0.1),
        ..Metal::default()
    };
    let (limit, basis) = look(&shop, brittle);
    assert_eq!(basis, Basis::Strain);
    assert!((limit.unwrap() - 2.0 * ratio_of_strain(0.1)).abs() < 1e-9);
    // A shop that wants more than the metal keeps to it.
    shop.set(Limit::SheetRadius, 1.5).unwrap();
    assert_eq!(look(&shop, own(1.0)), (Some(3.0), Basis::Shop));
    assert_eq!(look(&shop, own(4.0)), (Some(8.0), Basis::Metal));
}

#[test]
fn a_breaking_strain_gives_the_rule_of_the_reduction_of_area() {
    // Reductions of area of 10, 20, 25 and 50 percent: 50 / r - 1.
    for (r, ratio) in [(10.0, 4.0), (20.0, 1.5), (25.0, 1.0), (50.0, 0.0)] {
        let strain = (100.0_f64 / (100.0 - r)).ln();
        assert!((ratio_of_strain(strain) - ratio).abs() < 1e-9, "{r}");
    }
    assert_eq!(ratio_of_strain(2.0), 0.0);
}

#[test]
fn every_bend_has_its_die_and_its_force() {
    let sheet = angle(2.0, 30.0, &[]);
    let solid = sheet.solid().unwrap();
    let steel = Metal {
        tensile: Some(400.0),
        ..Metal::default()
    };
    let s = check(&sheet, &solid, &Shop::default(), &steel);
    assert_eq!(s.bends.len(), 1);
    let b = s.bends[0];
    assert!((b.length - 40.0).abs() < 1e-9 && b.die == 16.0);
    // By hand: 1.5 x 400 x 4 x 40 / 16 = 6000 N.
    assert!((b.force.unwrap() - 6000.0).abs() < 1e-6);
    assert!((air_force(400.0, 2.0, 1000.0, 16.0) - 150_000.0).abs() < 1e-6);
    let unknown = check(&sheet, &solid, &Shop::default(), &Metal::default());
    assert_eq!(unknown.bends[0].force, None);
}

/// A channel: a web and two legs bent up at its long edges.
fn channel(web: f64, leg: f64) -> SheetPart {
    let params = SheetParams::new(1.0, 1.0);
    let plate = plate_from_curves(
        &Plane::XY,
        &rectangle(web, 40.0),
        1e-6,
        &params,
        MaterialSide::Positive,
    )
    .unwrap();
    let mut part = plate.part;
    for x in [web, 0.0] {
        let points = &part.walls[0].region.outer.points;
        let count = points.len();
        let there = |i: usize| (points[i % count].x - x).abs() < 3.0;
        let edge = (0..count).find(|i| there(*i) && there(*i + 1));
        let edge = EdgeRef {
            wall: 0,
            edge: edge.expect("an edge of the web"),
        };
        let right = std::f64::consts::FRAC_PI_2;
        let spec = WallOnEdgeSpec::new(edge, leg, right, BendSide::Positive);
        part = wall_on_edge(&part, &spec).unwrap().part;
    }
    part
}

#[test]
fn the_second_leg_of_a_narrow_channel_meets_the_punch() {
    let look = |web: f64, leg: f64, shop: &Shop| {
        let sheet = channel(web, leg);
        let solid = sheet.solid().unwrap();
        check(&sheet, &solid, shop, &Metal::default())
    };
    let shop = Shop::default();
    // With lines the leg may be 40 - 10 sqrt(2); the sheet takes a little.
    let low = look(40.0, 20.0, &shop);
    assert_eq!(low.course.order.len(), 2, "{:?}", low.course);
    let steps: Vec<_> = low.bends.iter().map(|b| b.step).collect();
    assert!(steps.contains(&Some(1)) && steps.contains(&Some(2)));
    let high = look(40.0, 34.0, &shop);
    assert!(high.course.order.is_empty() && high.course.looked);
    assert_eq!(high.course.made, 1, "the first leg goes");
    let meets = of(&high.findings, Rule::MeetsPunch);
    assert!(!meets.is_empty(), "{:?}", high.findings);
    assert!(meets.iter().all(|f| f.value > 1.2 && f.value < f.limit));
    // A wide web, or a punch that leans back.
    assert_eq!(look(120.0, 34.0, &shop).course.order.len(), 2);
    let mut neck = shop.clone();
    neck.tables.press_punches.push(Punch {
        id: "swan-neck".into(),
        front: vec![
            [0.0, 0.0],
            [10.0, 4.0],
            [20.0, -8.0],
            [60.0, -8.0],
            [100.0, 10.0],
        ],
        back: vec![[0.0, 0.0], [20.0, 11.0], [60.0, 28.0], [100.0, 28.0]],
        piece: 20.0,
    });
    assert!(neck.tables.is_sound());
    let bent = look(40.0, 34.0, &neck);
    assert_eq!(bent.course.order.len(), 2, "{:?}", bent.course);
    assert!(bent.bends.iter().all(|b| b.punch == Some(0)));
}

/// A strip 40 wide of straight pieces with a bend of 90 degrees between two of
/// them, up or down.
/// `base`: which piece lies flat.
fn strip(pieces: &[f64], ups: &[bool], base: usize) -> SheetPart {
    let params = SheetParams::new(1.0, 1.0);
    let plane = Plane::XY;
    let plate = rectangle(pieces[base], 40.0);
    let made = plate_from_curves(&plane, &plate, 1e-6, &params, MaterialSide::Positive);
    let mut part = made.unwrap().part;
    let right = std::f64::consts::FRAC_PI_2;
    let add = |part: &SheetPart, wall: usize, edge: usize, bend: usize, long: f64| {
        let side = match ups[bend] {
            true => BendSide::Positive,
            false => BendSide::Negative,
        };
        let spec = WallOnEdgeSpec::new(EdgeRef { wall, edge }, long, right, side);
        wall_on_edge(part, &spec).unwrap().part
    };
    // The edge of a wall across the strip that no bend is at.
    let end = |part: &SheetPart, wall: usize| {
        let points = &part.walls[wall].region.outer.points;
        let taken = |e: usize| {
            let at = |w: usize, k: usize| w == wall && k == e;
            part.bends
                .iter()
                .any(|b| at(b.parent, b.edge) || at(b.child, b.child_edge))
        };
        let across = |e: &usize| {
            let d = points[(e + 1) % points.len()] - points[*e];
            d.y.abs() > 39.0 && d.x.abs() < 1e-6 || d.x.abs() > 39.0 && d.y.abs() < 1e-6
        };
        (0..points.len())
            .filter(across)
            .find(|e| !taken(*e))
            .expect("a free end")
    };
    for x in [pieces[base], 0.0] {
        let onward: Vec<usize> = match x > 0.0 {
            true => (base..ups.len()).collect(),
            false => (0..base).rev().collect(),
        };
        let mut wall = 0;
        for bend in onward {
            let points = &part.walls[0].region.outer.points;
            let there = |i: usize| (points[i % points.len()].x - x).abs() < 3.0;
            let edge = match wall {
                0 => (0..points.len())
                    .find(|i| there(*i) && there(*i + 1))
                    .expect("an edge"),
                wall => end(&part, wall),
            };
            let long = if x > 0.0 {
                pieces[bend + 1]
            } else {
                pieces[bend]
            };
            part = add(&part, wall, edge, bend, long);
            wall = part.walls.len() - 1;
        }
    }
    part
}

/// The bends at the free ends of a strip, each with the one before it.
fn lips(sheet: &SheetPart) -> Vec<[usize; 2]> {
    let is_end = |w: usize| w != 0 && sheet.bends.iter().all(|b| b.parent != w);
    let lip = sheet
        .bends
        .iter()
        .enumerate()
        .filter(|(_, b)| is_end(b.child));
    let wall = |parent: usize| sheet.bends.iter().position(|b| b.child == parent);
    lip.map(|(i, b)| [i, wall(b.parent).expect("a wall")])
        .collect()
}

/// A press whose beam is out of the way, with a straight punch 10 wide.
fn slim() -> Shop {
    let mut shop = Shop::default();
    shop.set(Limit::PressBeam, 10.0).unwrap();
    shop.set(Limit::PunchThick, 10.0).unwrap();
    shop
}

#[test]
fn the_lips_of_a_channel_come_before_its_walls() {
    let sheet = strip(&[10.0, 30.0, 100.0, 30.0, 10.0], &[true; 4], 2);
    let strokes = Strokes::of(&sheet.flat_pattern().unwrap());
    let (shop, metal) = (slim(), Metal::default());
    let lips = lips(&sheet);
    assert_eq!((strokes.all.len(), lips.len()), (4, 2));
    let good = |order: &[usize]| {
        let at = |bend: usize| {
            let stroke = strokes.stroke_of(bend);
            order.iter().position(|o| Some(*o) == stroke).unwrap()
        };
        lips.iter().all(|[lip, wall]| at(*lip) < at(*wall))
    };
    // All 24, one by one: 6 can be made.
    let mut can = 0;
    for n in 0..256usize {
        let order = [n & 3, n >> 2 & 3, n >> 4 & 3, n >> 6 & 3];
        if (0..4).any(|i| !order.contains(&i)) {
            continue;
        }
        let made = strokes.course(&shop, &metal, Some(&order));
        assert_eq!(!made.order.is_empty(), good(&order), "{order:?}: {made:?}");
        can += usize::from(good(&order));
    }
    assert_eq!(can, 6);
    let found = strokes.course(&shop, &metal, None);
    let order: Vec<usize> = found.order.iter().map(|o| o.0).collect();
    assert!(
        found.is_least && order.len() == 4 && good(&order),
        "{found:?}"
    );
    // The check tells the same, and one that was chosen when it goes.
    let solid = sheet.solid().unwrap();
    let steps = |chosen: Option<&[usize]>| {
        let made = check_with(&sheet, &solid, &shop, &metal, chosen);
        made.course.order.iter().map(|o| o.0).collect::<Vec<_>>()
    };
    assert_eq!(steps(None), order);
    let other: Vec<usize> = [1, 0, 3, 2].iter().map(|k| order[*k]).collect();
    if good(&other) {
        assert_eq!(steps(Some(&other)), other);
    }
    let wrong: Vec<usize> = order.iter().rev().copied().collect();
    assert_eq!(steps(Some(&wrong)), order);
}

#[test]
fn a_narrow_channel_with_lips_cannot_be_made_with_a_plain_punch() {
    let sheet = strip(&[10.0, 30.0, 40.0, 30.0, 10.0], &[true; 4], 2);
    let strokes = Strokes::of(&sheet.flat_pattern().unwrap());
    let none = strokes.course(&slim(), &Metal::default(), None);
    assert!(none.order.is_empty() && none.looked, "{none:?}");
    assert!(!none.hits.is_empty());
}

#[test]
fn a_hat_is_turned_over_once() {
    let ups = [true, false, false, true];
    let sheet = strip(&[20.0, 30.0, 60.0, 30.0, 20.0], &ups, 2);
    let strokes = Strokes::of(&sheet.flat_pattern().unwrap());
    let found = strokes.course(&slim(), &Metal::default(), None);
    assert_eq!(found.order.len(), 4, "{found:?}");
    let up = |o: &(usize, usize)| strokes.all[o.0].stroke.up;
    let over = found.order.windows(2).filter(|p| up(&p[0]) != up(&p[1]));
    assert_eq!(over.count(), 1, "{found:?}");
}

#[test]
fn the_press_turns_a_sheet_that_springs_back_further() {
    let sheet = angle(2.0, 30.0, &[]);
    let solid = sheet.solid().unwrap();
    let steel = Metal {
        yields: Some([250.0, 210_000.0]),
        ..Metal::default()
    };
    let s = check(&sheet, &solid, &Shop::default(), &steel);
    let to = s.bends[0].press.unwrap().to_degrees();
    assert!(to > 90.0 && to < 91.0, "{to}");
    assert_eq!(s.bends[0].step, Some(1));
}

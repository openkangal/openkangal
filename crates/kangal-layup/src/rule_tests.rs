// SPDX-License-Identifier: AGPL-3.0-or-later
//! Regions by rule against areas by hand, and the directions round an axis,
//! away from it and by a table.

use crate::area::Area;
use crate::rosette::{Rosette, Turns};
use crate::rule::Rule;
use crate::solid::sheet;
use crate::test_blade::{nosed, side_of};
use crate::test_skins::{close, cone, cylinder, plate, skin, v};
use glam::DVec3;
use kangal_kernel::measure::sheet_properties;

fn covered(rule: &str) -> f64 {
    let s = skin(&plate(200.0, 100.0));
    let area = Area::by_rule(&s, &Rule::read(rule).unwrap(), 0.01).unwrap();
    let own = sheet(&s, &area).unwrap();
    sheet_properties(&own).unwrap().area
}

const TUBE: &str = "tube(100,50,0; 0,0,2; 30)";

#[test]
fn a_tube_and_a_slab_cut_a_plate() {
    let round = std::f64::consts::PI * 900.0;
    close(covered(TUBE), round, 1e-3 * round);
    // What of the circle lies within 10 of its middle line.
    let both = 2.0 * (10.0 * 800f64.sqrt() + 900.0 * (1.0f64 / 3.0).asin());
    let rule = format!("{TUBE} and slab(100,0,0; 1,0,0; 20)");
    close(covered(&rule), both, 1e-3 * both);
    let rest = format!("not {TUBE}");
    close(covered(&rest), 20_000.0 - round, 1e-3 * round);
}

#[test]
fn a_band_runs_along_the_edges_of_the_surface() {
    close(covered("slab(50,0,0; 1,0,0; 40)"), 4000.0, 1e-2);
    // Two bands, each with two sides on the edge.
    let two = "slab(50,0,0; 1,0,0; 40) or slab(150,0,0; 1,0,0; 20)";
    close(covered(two), 6000.0, 1e-2);
    // A corner of the plate.
    let quarter = 0.25 * std::f64::consts::PI * 400.0;
    close(covered("ball(0,0,0; 20)"), quarter, 2e-3 * quarter);
    // All of it, and nothing.
    let s = skin(&plate(200.0, 100.0));
    let all = Rule::read("ball(0,0,0; 1000)").unwrap();
    assert!(Area::by_rule(&s, &all, 0.01).unwrap().is_whole());
    let none = Rule::read("ball(0,0,900; 10)").unwrap();
    assert!(Area::by_rule(&s, &none, 0.01).is_err());
}

/// A long loft round a tight nose is meshed in slivers from end to end: a band
/// across it, one along it and a round spot on it, on both sides.
#[test]
fn a_rule_on_a_loft_with_a_nose() {
    let own = nosed();
    for upper in [true, false] {
        let s = side_of(&own, upper);
        let by = |rule: &str| {
            let area = Area::by_rule(&s, &Rule::read(rule).unwrap(), 0.01).unwrap();
            let own = sheet(&s, &area).unwrap();
            (area, sheet_properties(&own).unwrap().area)
        };
        let whole = sheet_properties(s.sheet()).unwrap().area;
        let (across, size) = by("slab(0,60,0; 0,1,0; 30)");
        assert_eq!(across.loops.len(), 1);
        // The section gets smaller evenly: the middle quarter is a quarter.
        close(size, 0.25 * whole, 2e-3 * whole);
        let (along, inner) = by("slab(50,0,0; 1,0,0; 20)");
        assert_eq!(along.loops.len(), 1);
        let (_, outer) = by("not slab(50,0,0; 1,0,0; 20)");
        close(inner + outer, whole, 1e-3 * whole);
        let (spot, size) = by("tube(45,60,0; 0,0,1; 12)");
        assert_eq!(spot.loops.len(), 1);
        let round = std::f64::consts::PI * 144.0;
        close(size, 1.01 * round, 0.02 * round);
    }
}

#[test]
fn rules_say_where_they_cannot_be_read() {
    let at = |text: &str| Rule::read(text).unwrap_err().at;
    assert_eq!(at("cube(0,0,0; 1)"), 0);
    assert_eq!(at("ball(0,0; 1)"), 8);
    assert_eq!(at("ball(0,0,0; -1)"), 11);
    assert_eq!(at("ball(0,0,0; 1) ball(0,0,0; 1)"), 15);
    assert!(Rule::read("tube(0,0,0; 0,0,0; 1)").is_err());
}

fn angle(a: DVec3, b: DVec3) -> f64 {
    a.angle_between(b).to_degrees()
}

#[test]
fn directions_round_an_axis_and_away_from_it() {
    let tube = skin(&cylinder(50.0, 2.0, 100.0));
    let at = v(50.0 * 0.6f64.cos(), 50.0 * 0.6f64.sin(), 40.0);
    let spot = tube.at(at, None);
    let round = Rosette::Round {
        through: DVec3::ZERO,
        axis: DVec3::Z,
    };
    close(angle(round.zero(&spot).unwrap(), DVec3::Z), 90.0, 1e-6);
    let radial = Rosette::Radial {
        from: DVec3::ZERO,
        axis: Some(DVec3::Z),
    };
    // Square to the wall everywhere.
    assert!(radial.zero(&spot).is_err());
    // On a cone it runs up the wall, which leans by its half angle.
    let spot = skin(&cone()).at(v(80.0, 10.0, 47.0), None);
    let lean = angle(radial.zero(&spot).unwrap(), DVec3::Z).to_radians();
    close(lean.min(std::f64::consts::PI - lean), 0.4, 1e-6);
    // On the axis there is none.
    let on = skin(&plate(200.0, 100.0)).on(DVec3::ZERO).unwrap();
    assert!(round.zero(&on).is_err());
}

#[test]
fn a_table_turns_the_directions() {
    let flat = skin(&plate(200.0, 100.0));
    let table = Turns(vec![
        (v(0.0, 50.0, 0.0), 80.0),
        (v(200.0, 50.0, 0.0), -80.0),
    ]);
    let turned = Rosette::Turned {
        base: Box::new(Rosette::Direction(DVec3::X)),
        table,
    };
    let at = |x: f64| {
        let spot = flat.on(v(x, 50.0, 0.0)).unwrap();
        turned.zero(&spot).unwrap()
    };
    close(angle(at(0.0), DVec3::X), 80.0, 1e-6);
    // Half way from 80 to -80 the short way: 90, and not 0.
    close(angle(at(100.0), DVec3::X), 90.0, 1e-6);
}

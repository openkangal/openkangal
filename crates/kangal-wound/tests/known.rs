// SPDX-License-Identifier: AGPL-3.0-or-later
//! Against numbers worked out apart (docs/design/winding-and-curing.md, "Known
//! answers").

use kangal_wound::*;
use std::f64::consts::PI;

fn near(got: f64, want: f64, off: f64) {
    assert!((got - want).abs() <= off, "{got} for {want}");
}

const BAND: Band = Band {
    cylinder: 100.0,
    opening: 20.0,
    width: 10.0,
};

#[test]
fn a_layer_gets_thicker_toward_the_opening() {
    BAND.check().unwrap();
    for (r, want) in [
        (60.0, 1.778_317),
        (40.0, 3.139_925),
        (30.5, 6.525_562),
        (30.0, 8.139_264),
        (28.0, 7.501_770),
        (25.0, 6.227_346),
        (22.0, 4.158_328),
        (20.5, 2.141_724),
    ] {
        near(BAND.thicker(r), want, 1e-6);
    }
    assert_eq!(BAND.thicker(20.0), 0.0);
    near(BAND.thickest().1, 8.139_264, 1e-6);
    // Far out all fibres run as the middle one, at the edge they turn.
    near(BAND.mean_angle(100.0).unwrap(), BAND.angle(), 3e-3);
    assert!(BAND.mean_angle(20.001).unwrap() > 1.5);
    assert!(BAND.mean_angle(19.0).is_none());
}

/// The fibre laid is all there: the layer keeps the volume of the strip.
#[test]
fn the_layer_has_the_volume_of_its_band() {
    let rings = 200_000;
    let step = 80.0 / rings as f64;
    let at = |k: usize| 20.0 + (k as f64 + 0.5) * step;
    let volume: f64 = (0..rings)
        .map(|k| BAND.thicker(at(k)) * 2.0 * PI * at(k) * step)
        .sum();
    // On a flat end a fibre at c is 2 sqrt(R² - c²) long; one circle is crossed by
    // 2 S(R) / width of it for each unit of the strip.
    let strip = |c: f64| {
        let a = (1.0 - (c / 100.0_f64).powi(2)).sqrt();
        5_000.0 * (c / 100.0 * a + (c / 100.0_f64).asin())
    };
    let crosses = (0.3_f64).asin() - (0.2_f64).asin();
    near(
        volume * crosses / (2.0 * PI * (strip(30.0) - strip(20.0))),
        1.0,
        1e-4,
    );
}

#[test]
fn a_free_fibre_turns_as_on_a_flat_sheet_and_a_ball() {
    let c: f64 = 34.202_014_33;
    // A half ball: a great circle, half a turn.
    near(End::Dome(100.0).turn(100.0, c).unwrap(), PI, 1e-7);
    // Hardly any dome is a flat end: a straight line.
    let flat = End::Flat.turn(100.0, c).unwrap();
    near(flat, PI - 2.0 * (c / 100.0).asin(), 1e-12);
    near(End::Dome(1e-3).turn(100.0, c).unwrap(), flat, 1e-4);
    let between = End::Dome(60.0).turn(100.0, c).unwrap();
    assert!(between > flat && between < PI);
    near(
        on_cylinder(100.0, 500.0, 0.2_f64.asin()),
        5.0 * 0.204_124_145,
        1e-8,
    );
    assert!(End::Flat.turn(100.0, 100.0).is_err());
}

#[test]
fn unlike_openings_need_friction() {
    let angles = [30.0_f64, 90.0].map(f64::to_radians);
    near(grip(100.0, 2000.0 / 3.0, angles), 0.15, 1e-12);
    near(grip(100.0, 500.0, [0.3, 0.3]), 0.0, 1e-12);
}

#[test]
fn a_pattern_fills_every_place_once() {
    let angle = 0.2_f64.asin();
    let needed = bands_needed(100.0, 10.0, angle);
    near(needed, 61.5624, 1e-4);
    let all = patterns(needed, 8.324_427, 4);
    let best = all[0];
    assert_eq!((best.bands, best.beside_after, best.steps), (64, 3, 21));
    near(best.more.to_degrees(), 1.170_48, 1e-4);
    near(best.overlap, 0.0396, 1e-4);
    let mut places: Vec<u32> = (0..64).map(|i| i * best.steps % 64).collect();
    places.sort_unstable();
    places.dedup();
    assert_eq!(places.len(), 64);
}

#[test]
fn fibres_alone_carry_a_vessel() {
    let n = Netting::of(70.0, 100.0, 2000.0, 15_f64.to_radians()).unwrap();
    near(n.helical, 1.875_644, 1e-6);
    near(n.hoop, 3.374_356, 1e-6);
    let one = Netting::of(70.0, 100.0, 2000.0, 54.735_61_f64.to_radians()).unwrap();
    near(one.hoop, 0.0, 1e-6);
    assert!(Netting::of(70.0, 100.0, 2000.0, 1.0).is_err());
}

#[test]
fn an_epoxy_cures_by_its_law() {
    let law = Rate::Epoxy3501;
    for (q, kelvin, want) in [
        (0.0, 400.0, 4.760_509_37e-4),
        (0.2, 400.0, 1.184_608_51e-4),
        (0.0, 450.0, 7.057_034_3e-3),
        (0.2, 450.0, 1.893_409_47e-3),
        (0.6, 450.0, 3.515_366_27e-4),
    ] {
        near(law.at(q, kelvin) / want, 1.0, 1e-7);
    }
    for (minutes, want) in [(10.0, 0.530_62), (30.0, 0.836_50), (60.0, 0.966_39)] {
        near(law.after(0.0, 450.0, 60.0 * minutes), want, 5e-4);
    }
    // n = m = 1 has a closed form.
    let own = Rate::General {
        a: [1e-3, 5e-3],
        e: [0.0, 0.0],
        m: 1.0,
        n: 1.0,
    };
    near(own.after(0.0, 400.0, 600.0), 0.855_763_11, 1e-4);
}

fn plate(thickness: f64) -> Plate {
    Plate {
        thickness,
        density: 1580.0,
        capacity: 900.0,
        conducts: 0.5,
        fibres: 0.6,
        resin_density: 1260.0,
        heat: 474e3,
        rate: Rate::Epoxy3501,
        glass: Glass {
            raw: 263.0,
            cured: 463.0,
            bend: 0.4,
        },
    }
}

/// 2 K a minute from 300 to 450 K, 3 h in all.
#[test]
fn a_thick_plate_gets_hotter_than_the_oven() {
    let oven = Oven(vec![[0.0, 300.0], [4500.0, 450.0], [10_800.0, 450.0]]);
    for (thickness, want) in [(5.0, 0.587), (20.0, 9.263), (40.0, 39.111)] {
        let r = cured(&plate(thickness), &oven).unwrap();
        near(r.above.0 / want, 1.0, 0.015);
        assert!(r.balance.abs() < 1e-9, "{}", r.balance);
    }
    let r = cured(&plate(20.0), &oven).unwrap();
    near(r.above.1, 4725.0, 60.0);
}

#[test]
fn it_sets_when_it_falls_below_its_glass_point() {
    let glass = plate(1.0).glass;
    near(glass.at(0.5), 320.1429, 1e-4);
    near(glass.at(0.8), 386.0769, 1e-4);
    near(glass.at(0.95), 439.7442, 1e-4);
    let mut course = vec![[0.0, 300.0], [4500.0, 450.0], [10_800.0, 450.0]];
    let still = cured(&plate(5.0), &Oven(course.clone())).unwrap();
    course.push([15_300.0, 300.0]);
    let cold = cured(&plate(5.0), &Oven(course)).unwrap();
    let set = cold.set.unwrap();
    assert!(set.temperature > 380.0 && set.temperature <= 451.0);
    if let Some(s) = still.set {
        assert_eq!(s, set);
    }
}

#[test]
fn a_corner_closes_as_it_cools_and_shrinks() {
    let corner = |turn, warmer, shrinks| Corner {
        turn,
        expands: [0.0, 35e-6],
        warmer,
        shrinks: [0.0, shrinks],
    };
    let closes = |c: Corner| c.closes().unwrap();
    near(closes(corner(90.0, -160.0, 0.0)), 0.506_838, 1e-6);
    near(closes(corner(90.0, 0.0, -0.005)), 0.452_261, 1e-6);
    near(closes(corner(90.0, -160.0, -0.005)), 0.961_647, 1e-6);
    // By what the wall turns: 60 degrees where it is drawn with 120 inside.
    near(closes(corner(60.0, -160.0, -0.005)), 0.641_098, 1e-6);
    near(closes(corner(120.0, -160.0, -0.005)), 1.282_195, 1e-6);
    // The tool put right gives the drawn part.
    let drawn = corner(90.0, -160.0, -0.005);
    let tool = Corner {
        turn: drawn.tool().unwrap(),
        ..drawn
    };
    near(tool.turn + closes(tool), 90.0, 1e-10);
    let [along, across] = ply_shrinks(0.02, [230_000.0, 3000.0], 0.6).unwrap();
    near(along, -5.786e-5, 1e-8);
    near(across, -0.004_008, 1e-6);
}

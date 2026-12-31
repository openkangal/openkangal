// SPDX-License-Identifier: AGPL-3.0-or-later
//! Piles against closed forms, and against a rule that is exact for any curve in
//! even soil: with `W` the work of the curve to the way at the head, the force at a
//! head that is free to turn times its slope is `W`.

use super::super::stretch::{Run, Stretch};
use super::*;
use kangal_shell::{Bar, Beam, Ply, Profile, Section, Warp};

const YOUNG: f64 = 210_000.0;
/// No draw of the shear, which the closed forms do not have.
const STIFF: f64 = 1e6;

#[track_caller]
fn near(got: f64, want: f64, off: f64) {
    assert!((got / want - 1.0).abs() <= off, "{got} for {want}");
}

fn section() -> Section {
    let tube = Profile::Tube {
        diameter: 600.0,
        wall: 12.0,
    };
    let mut out = tube.section().unwrap();
    out.shear_area = out.shear_area.map(|a| a * STIFF);
    // That of the outline is a little off the circle.
    out.second = [2.01267e14 / YOUNG; 2];
    out
}

/// A pile down from the surface in `pieces`, with its soil.
fn pile(length: f64, pieces: u32, soil: Soil) -> (Model, Vec<InGround>) {
    let step = length / pieces as f64;
    let mut model = Model {
        bars: vec![Bar::new(section(), &Ply::even(YOUNG, 0.3, 0.0))],
        points: (0..=pieces)
            .map(|k| DVec3::Z * (-step * k as f64))
            .collect(),
        ..Model::default()
    };
    model.beams.extend((0..pieces).map(|k| Beam {
        ends: [k, k + 1],
        bar: 0,
        up: DVec3::Y,
        offset: [0.0; 2],
        warp: [Warp::Free; 2],
    }));
    model.hold(pieces, &[kangal_shell::Z, kangal_shell::TURN_Z]);
    let mut out = Vec::new();
    for k in 0..=pieces {
        let half = k == 0 || k == pieces;
        let own = InGround {
            bar: 0,
            point: k,
            along: -DVec3::Z,
            length: if half { 0.5 * step } else { step },
            curve: Curve::at(&soil, step * k as f64, 600.0),
        };
        out.push(own);
    }
    (model, out)
}

fn head(length: f64, pieces: u32, soil: Soil, force: f64, kept: bool) -> Result<[f64; 2], String> {
    let (mut model, ground) = pile(length, pieces, soil);
    if kept {
        model.hold(0, &[kangal_shell::TURN_Y]);
    }
    let loads = [Own::Force {
        place: Place::Point(0),
        force: DVec3::X * force,
        moment: DVec3::ZERO,
    }];
    let bedded = Bedded {
        model: &model,
        loads: &loads,
        ground: &ground,
        stopped: &|| false,
    };
    let found = bedded.rest().map_err(|e| e.to_string())?;
    let [moved, turned] = found.rest.at(Place::Point(0)).unwrap();
    Ok([moved.x, turned.y.abs()])
}

#[test]
fn a_pile_in_an_even_bed() {
    let bed = Soil::Even(10.0);
    let [way, _] = head(5_000.0, 80, bed, 1e5, false).unwrap();
    near(way, 8.561929, 3e-3);
    // Beams on single springs, worked out apart; many go to 6.6769 mm and 2.229017e-3.
    for (pieces, way, turn) in [
        (40, 6.6155, 2.198326e-3),
        (80, 6.6614, 2.221282e-3),
        (160, 6.6730, 2.227083e-3),
    ] {
        let [own, slope] = head(20_000.0, pieces, bed, 1e5, false).unwrap();
        near(own, way, 2e-4);
        near(slope, turn, 2e-4);
    }
}

const CLAY: Soil = Soil::Clay {
    soft: true,
    strength: 0.05,
    growth: 0.0,
    strain: Some(0.01),
    weight: 0.0,
    firm: 0.0,
};

/// Clay as strong at the top as far below.
fn deep(pieces: u32) -> Vec<InGround> {
    let (_, mut ground) = pile(40_000.0, pieces, CLAY);
    for own in &mut ground {
        own.curve = Curve::Clay {
            most: 270.0,
            half: 15.0,
            power: 1.0 / 3.0,
            full: 8.0,
        };
    }
    ground
}

/// `∫ p dy`.
fn work(curve: &Curve, to: f64) -> f64 {
    let n = 20_000;
    let step = to / n as f64;
    let own = (0..n).map(|k| curve.force((k as f64 + 0.5) * step)[0]);
    own.sum::<f64>() * step
}

#[test]
fn the_head_of_a_pile_in_even_clay_does_the_work_of_the_curve() {
    for (force, way) in [(1e5, 2.1067), (3e5, 18.6467), (6e5, 74.5518)] {
        let (model, _) = pile(40_000.0, 320, CLAY);
        let ground = deep(320);
        let loads = [Own::Force {
            place: Place::Point(0),
            force: DVec3::X * force,
            moment: DVec3::ZERO,
        }];
        let bedded = Bedded {
            model: &model,
            loads: &loads,
            ground: &ground,
            stopped: &|| false,
        };
        let found = bedded.rest().unwrap();
        let [moved, turned] = found.rest.at(Place::Point(0)).unwrap();
        near(moved.x, way, 1e-3);
        near(
            force * turned.y.abs(),
            work(&ground[0].curve, moved.x),
            2e-3,
        );
        // What stood for the curves is the soil's own answer.
        let answer = found.rest.support + found.extra;
        near(-answer.x, force, 1e-5);
        let result = bedded.results(&found).unwrap()[0];
        near(result.way, way, 1e-3);
        assert!(result.used.is_some_and(|u| u > 0.0 && u <= 1.0));
    }
}

#[test]
fn clay_grows_stronger_with_depth() {
    let soil = Soil::Clay {
        soft: true,
        strength: 0.05,
        growth: 0.0,
        strain: Some(0.01),
        weight: 8e-6,
        firm: 0.5,
    };
    let most = |depth: f64| Curve::at(&soil, depth, 600.0).most().unwrap();
    near(most(0.0), 3.0 * 0.05 * 600.0, 1e-12);
    near(most(6_040.5), 9.0 * 0.05 * 600.0, 1e-3);
    near(most(20_000.0), 9.0 * 0.05 * 600.0, 1e-12);
    let [way, slope] = head(40_000.0, 320, soil, 3e5, false).unwrap();
    near(way, 51.084, 2e-3);
    near(slope, 0.0138355, 2e-3);
    let [kept, _] = head(40_000.0, 320, soil, 3e5, true).unwrap();
    assert!(kept < 0.6 * way);
}

#[test]
fn the_curve_is_straight_at_first_and_flat_at_last() {
    let curve = Curve::Clay {
        most: 270.0,
        half: 15.0,
        power: 1.0 / 3.0,
        full: 8.0,
    };
    near(curve.force(15.0)[0], 135.0, 1e-12);
    near(curve.force(119.99)[0], 270.0, 1e-3);
    assert_eq!(curve.force(500.0), [270.0, 0.0]);
    near(curve.force(0.15)[0], curve.force(0.150001)[0], 1e-5);
    assert_eq!(curve.force(0.0)[0], 0.0);
    assert_eq!(usual_strain(0.03), 0.02);
    near(usual_strain(0.075), 0.0085, 1e-9);
    assert_eq!(usual_strain(0.3), 0.004);
}

/// Soil a short stiff pile pushes away at `(√2 - 1) p L`.
#[test]
fn ground_that_gives_way_says_what_it_held() {
    let soft = |force: f64| {
        let (mut model, mut ground) = pile(3_000.0, 60, CLAY);
        // Bends by less than 1e-3 mm. Stiffer, and with a shear stiffer still, the
        // soil would be lost in the rounding of the bar.
        model.bars[0].young = 1e10;
        let shear = &mut model.bars[0].section.shear_area;
        *shear = shear.map(|a| a / STIFF);
        // Straight to all of it at 1 mm.
        for own in &mut ground {
            own.curve = Curve::Clay {
                most: 270.0,
                half: 0.5,
                power: 1.0,
                full: 2.0,
            };
        }
        let loads = [Own::Force {
            place: Place::Point(0),
            force: DVec3::X * force,
            moment: DVec3::ZERO,
        }];
        let bedded = Bedded {
            model: &model,
            loads: &loads,
            ground: &ground,
            stopped: &|| false,
        };
        let found = bedded.rest()?;
        let [moved, _] = found.rest.at(Place::Point(0)).unwrap();
        Ok::<f64, AnalysisError>(moved.x)
    };
    let limit = (2f64.sqrt() - 1.0) * 270.0 * 3_000.0;
    near(soft(0.5 * limit).unwrap(), 0.828427, 5e-3);
    near(soft(0.9 * limit).unwrap(), 2.33272, 2e-2);
    let why = soft(1.3 * limit).unwrap_err().to_string();
    assert!(why.contains("gives way"), "{why}");
}

#[test]
fn beams_in_the_ground_are_short_enough() {
    let run = Run(vec![Stretch::straight(DVec3::ZERO, DVec3::Z * -20_000.0)]);
    let shape = BarShape {
        ends: [DVec3::ZERO, DVec3::Z * -20_000.0],
        end_faces: [Vec::new(), Vec::new()],
        up: DVec3::Y,
        section: section(),
        offset: [0.0; 2],
        notes: Vec::new(),
        way: run.way(&section()),
        tube: None,
        run: Some(run),
        skin: kangal_geom::geom::Mesh::default(),
    };
    let ground = |soil| Ground {
        bar: 0,
        up: DVec3::Z,
        level: 0.0,
        soil,
        grip: 0.0,
    };
    // 1/beta is 2996 mm.
    near(
        finest(&shape, YOUNG, &ground(Soil::Even(10.0))),
        299.6,
        1e-3,
    );
    assert!(finest(&shape, YOUNG, &ground(CLAY)) < 299.6);
}

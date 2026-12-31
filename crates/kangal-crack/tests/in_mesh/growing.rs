// SPDX-License-Identifier: AGPL-3.0-or-later
//! Growth of a front whose K is known without solving anything: a round
//! crack in an endless body, `K = 2 σ √(a / π)`.

use glam::{DVec2, DVec3};
use kangal_crack::front::FrontPoint;
use kangal_crack::growth::{follow, End, Growing, GrownHistory, Law, Rate, Steps, Threshold};
use kangal_crack::{Contour, CrackError};
use std::f64::consts::{PI, TAU};

const FACTOR: f64 = 1e-12;

fn k(radius: f64) -> f64 {
    2.0 * 100.0 * (radius / PI).sqrt()
}

/// Sixteen places of a round front, which the outline tells the radius of.
fn front(contour: &Contour) -> Vec<FrontPoint> {
    let at = |angle: f64| {
        let out = DVec3::new(angle.cos(), angle.sin(), 0.0);
        // From far outside the way back to the outline is its radius.
        let radius = 100.0 - contour.near(100.0 * out).beyond;
        FrontPoint {
            place: radius * out,
            out,
            along: contour.near(radius * out).along,
            way: radius * angle,
            k: [k(radius), 0.0, 0.0],
            j: 0.0,
            spread: 0.0,
        }
    };
    (0..16).map(|i| at(TAU * i as f64 / 16.0)).collect()
}

fn grown(threshold: f64, toughness: f64, steps: usize) -> GrownHistory {
    let law = Law {
        rate: Rate::Paris {
            factor: FACTOR,
            exponent: 3.0,
            ratio_weight: None,
        },
        threshold: Threshold {
            at_zero: threshold,
            least: threshold,
        },
        counts_closing: false,
    };
    let round = Contour::ellipse(DVec3::ZERO, DVec3::X, DVec3::Y, DVec2::ONE).unwrap();
    let steps = Steps {
        most: steps,
        far: 0.1,
        turns: false,
    };
    follow::<CrackError>(
        round,
        &Growing::steady(law, 0.0),
        steps,
        0.3,
        &|k| k < toughness,
        &mut |c: &Contour| Ok(front(c)),
    )
    .unwrap()
}

/// From 1 mm to 2 mm against the law integrated by hand.
#[test]
fn a_round_front_grows_as_the_law_integrated_says() {
    let h = grown(0.0, 1e6, 11);
    assert_eq!((h.end, h.steps.len()), (End::TooLong, 11));
    let last = &h.steps[10];
    assert!((last.moved - 1.0).abs() < 1e-9);
    assert!(
        (last.largest / k(2.0) - 1.0).abs() < 0.003,
        "{}",
        last.largest
    );
    let each = FACTOR * (200.0 / PI.sqrt()).powi(3);
    let by_hand = 2.0 * (1.0 - 1.0 / 2f64.sqrt()) / each;
    assert!(
        (last.repeats / by_hand - 1.0).abs() < 0.005,
        "{}",
        last.repeats
    );
}

#[test]
fn it_ends_where_the_part_breaks_and_rests_below_the_threshold() {
    // The toughness is met at a radius of 1.5 mm.
    let h = grown(0.0, k(1.45), 11);
    assert_eq!(h.end, End::Breaks);
    assert!((h.steps.last().unwrap().moved - 0.5).abs() < 1e-9);
    assert_eq!(h.life(), Some(h.steps[5].repeats));
    let h = grown(k(1.0) * 1.01, 1e6, 11);
    assert_eq!((h.end, h.steps.len()), (End::Rests, 1));
}

/// K of a straight crack of the half length `a` whose way leans by `angle`
/// to the line square to a pull of 100 MPa.
fn leaning(a: f64, angle: f64) -> [f64; 3] {
    let k = 100.0 * (PI * a).sqrt();
    [k * angle.cos().powi(2), k * angle.sin() * angle.cos(), 0.0]
}

/// A straight front in a plane that leans by 30 degrees is told, where it goes
/// on out of its plane, that it slides as well: it turns towards the line
/// square to the pull, and one that must stay in its plane is not followed.
#[test]
fn a_front_that_slides_leaves_its_plane_only_when_it_may() {
    let angle = PI / 6.0;
    let steps = |turns: bool| Steps {
        most: 4,
        far: 0.5,
        turns,
    };
    let law = Law {
        rate: Rate::Paris {
            factor: FACTOR,
            exponent: 3.0,
            ratio_weight: None,
        },
        threshold: Threshold {
            at_zero: 0.0,
            least: 0.0,
        },
        counts_closing: false,
    };
    let run = |turns: bool| {
        let side = [DVec2::new(-40.0, -40.0), DVec2::new(0.0, 40.0)];
        let x = DVec3::new(angle.cos(), 0.0, angle.sin());
        let start = Contour::rectangle(DVec3::ZERO, x, DVec3::Y, side).unwrap();
        follow::<CrackError>(
            start,
            &Growing::steady(law, 0.0),
            steps(turns),
            0.3,
            &|_| true,
            &mut |c: &Contour| {
                let at = |i: i32| {
                    let far = 100.0 * DVec3::new(1.0, 0.0, 0.0);
                    let y = DVec3::new(0.0, f64::from(i), 0.0);
                    let along = c.near(far + y).along;
                    FrontPoint {
                        place: y,
                        out: DVec3::X,
                        along,
                        way: f64::from(i),
                        // After the first step it lies square to the pull.
                        k: leaning(10.0, if c.is_folded() { 0.0 } else { angle }),
                        j: 0.0,
                        spread: 0.0,
                    }
                };
                Ok((0..5).map(at).collect())
            },
        )
        .unwrap()
    };
    let flat = run(false);
    assert_eq!((flat.end, flat.steps.len()), (End::Turns, 1));
    let turned = run(true);
    assert_eq!((turned.end, turned.steps.len()), (End::TooLong, 4));
    assert!(turned.steps.iter().skip(1).all(|s| s.contour.is_folded()));
    // Three steps of 0.5 mm, the first one down by the angle of its K.
    let k = leaning(10.0, angle);
    let point = FrontPoint {
        k,
        ..turned.steps[0].points[0]
    };
    let down = angle + point.turns();
    let last = 1.5 * DVec3::new(down.cos(), 0.0, down.sin());
    let near = turned.steps[3].contour.near(last + 2.0 * DVec3::Y);
    assert!(near.beyond.abs() < 1e-6, "{}", near.beyond);
}

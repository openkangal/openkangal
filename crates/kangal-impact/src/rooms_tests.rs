// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rooms in motion against closed forms: a thin ball that breathes on what is
//! in it, and one that empties through a hole.

use super::*;
use crate::{run, Body, Ending, Hold, Outcome, Settings, Watch};
use kangal_fe::nonlinear::Law;
use kangal_field::generate::thin_ball;
use std::f64::consts::PI;

const RADIUS: f64 = 100.0;
const YOUNG: f64 = 2100.0;
const DENSITY: f64 = 1e-9;

fn ball(cells: usize, time: f64) -> Study {
    let mesh = thin_ball(RADIUS, 1.0, cells);
    let law = Law::Elastic {
        young: YOUNG,
        poisson: 0.3,
    };
    let mut study = Study::new(
        vec![Body::new("ball", mesh, law, DENSITY)],
        Settings::until(time),
    );
    study.settings.samples = 1000;
    study.rooms.push(Room {
        name: "Room".into(),
        sides: vec![(0, study.bodies[0].mesh.side_sets["in"].clone())],
        filling: Filling::Gas { ratio: 1.4 },
        over: 0.0,
        outside: 0.1,
        curve: None,
        hole: None,
        cut: true,
    });
    study
}

fn followed(study: &Study) -> Outcome {
    let mut watch = Watch {
        progress: &mut |_| true,
        stopped: &|| false,
    };
    run(study, &mut watch).expect("a sound study")
}

/// Let go under a little too much pressure it swings about its rest with
/// `w² = (2 E t / (R² (1 - nu)) + 3 g / R) / (rho t)`, `g` being 1.4 times the
/// pressure, or the bulk modulus.
#[test]
fn a_ball_breathes_on_what_is_in_it() {
    let shell = 2.0 * YOUNG / (RADIUS * RADIUS * 0.7);
    let cases = [
        (Filling::Gas { ratio: 1.4 }, 1.4 * 10.0),
        (Filling::Liquid { bulk: 220.0 }, 220.0),
    ];
    for (filling, modulus) in cases {
        let turns = ((shell + 3.0 * modulus / RADIUS) / DENSITY).sqrt();
        let mut study = ball(4, 1.2 * PI / turns);
        for (n, p) in study.bodies[0].mesh.nodes.iter().enumerate() {
            for k in (0..3).filter(|k| p[*k].abs() < 1e-6) {
                let mut direction = [0.0; 3];
                direction[k] = 1.0;
                study.holds.push(Hold {
                    body: 0,
                    node: n as u32,
                    direction,
                    speed: None,
                });
            }
        }
        let own = &mut study.rooms[0];
        (own.filling, own.outside, own.over) = (filling, 10.0, 1e-3);
        let out = followed(&study);
        assert_eq!(out.ending, Ending::Complete);
        let widest = (out.history.iter())
            .max_by(|a, b| a.rooms[0].volume.total_cmp(&b.rooms[0].volume))
            .unwrap();
        let half = PI / turns;
        println!(
            "widest after {:.3e} s, half a swing {half:.3e}",
            widest.time
        );
        assert!((widest.time / half - 1.0).abs() < 0.03);
        assert!(out.balance().share() < 0.02, "{}", out.balance());
        assert_eq!(out.rooms[0].torn, None);
    }
}

/// A rigid ball from 0.6 to 0.1 MPa: after half of `V / (Cd A psi sqrt(R T))`
/// 0.51315812 of the pressure is left, as `(1 + 0.2 t / tau)^-7` says.
#[test]
fn a_rigid_ball_empties_through_a_hole() {
    const PSI: f64 = 0.684731;
    let hole = Hole {
        area: 100.0,
        share: 0.6,
        warmth: 293.15,
        gas: 287.05,
    };
    let mut study = ball(2, 1.0);
    let volume = study.bodies.iter().map(|b| &b.mesh).collect::<Vec<_>>();
    let volume = Origin::of(&volume, &study.rooms[0].sides, true)
        .unwrap()
        .volume;
    // The facets run over the middles of the edges, the corners alone lie a
    // little deeper: so the volume of the engine is asked for afterwards.
    let tau = |volume: f64| volume / (0.6 * 100.0 * PSI * (287.05e6f64 * 293.15).sqrt());
    study.settings.end = crate::End::Time(0.5 * tau(volume));
    study.rigid = vec![0];
    for node in 0..study.bodies[0].mesh.nodes.len() as u32 {
        for k in 0..3 {
            let mut direction = [0.0; 3];
            direction[k] = 1.0;
            study.holds.push(Hold {
                body: 0,
                node,
                direction,
                speed: None,
            });
        }
    }
    (study.rooms[0].over, study.rooms[0].hole) = (0.5, Some(hole));
    let out = followed(&study);
    let last = out.history.last().unwrap();
    let state = last.rooms[0];
    let want = 0.6 * (1.0 + 0.2 * last.time / tau(state.volume)).powi(-7);
    assert!((state.pressure / want - 1.0).abs() < 1e-3, "{state:?}");
    assert!(out.rooms[0].lost > 0.3);
}

#[test]
fn what_cannot_be_followed_is_refused() {
    let why = |change: &dyn Fn(&mut Room)| {
        let mut study = ball(1, 1e-6);
        change(&mut study.rooms[0]);
        let mut watch = Watch {
            progress: &mut |_| true,
            stopped: &|| false,
        };
        match run(&study, &mut watch) {
            Ok(_) => String::new(),
            Err(e) => e.to_string(),
        }
    };
    assert!(why(&|r| r.cut = false).contains("open edge"));
    let hole = Hole {
        area: 1.0,
        share: 0.6,
        warmth: 293.15,
        gas: 287.05,
    };
    let liquid = |r: &mut Room| {
        r.filling = Filling::Liquid { bulk: 2200.0 };
        r.hole = Some(hole);
    };
    assert!(why(&liquid).contains("not a liquid"));
}

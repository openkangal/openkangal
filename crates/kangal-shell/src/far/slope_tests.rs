// SPDX-License-Identifier: AGPL-3.0-or-later
//! The stiffness of every part of a bent model against differences of its forces
//! (docs/design/shells-and-beams.md, "Bent far").

use super::made::{Made, State};
use super::turn::turn;
use super::*;
use crate::system::Unknowns;
use crate::*;
use glam::{DMat3, DVec3};
use kangal_fe::nonlinear::point::{BuiltIn, OwnLaw};
use kangal_fe::nonlinear::{Hardening, Law};

const YOUNG: f64 = 210_000.0;

/// Two triangles and a quadrilateral, not flat and not even.
fn sheet() -> Model {
    let points = [
        [0.0, 0.0, 0.0],
        [10.0, 1.0, 0.1],
        [11.0, 9.0, 0.0],
        [-1.0, 10.0, 0.15],
        [20.0, 0.0, 0.0],
        [21.0, 11.0, 1.0],
    ];
    let shell = |corners: &[u32]| Shell::new(corners, 0, DVec3::X).unwrap();
    Model {
        points: points.map(DVec3::from).to_vec(),
        shells: vec![shell(&[0, 1, 2, 3]), shell(&[1, 4, 5]), shell(&[1, 5, 2])],
        layers: vec![Layers::even(0.8, Ply::even(YOUNG, 0.3, 0.0))],
        ..Model::default()
    }
}

/// Turned far as a whole, and `besides` as strain and as turn at each point.
fn moved(made: &Made, besides: f64) -> State {
    let mut out = made.start();
    let whole = turn(DVec3::new(0.7, -0.5, 1.2));
    for (n, (x, t)) in out.x.iter_mut().zip(&mut out.turns).enumerate() {
        let off = |k: f64| {
            let n = n as f64;
            DVec3::new(
                (2.1 * n + k).sin(),
                (1.3 * n - k).cos(),
                (n + 2.0 * k).sin(),
            ) * besides
        };
        *x = whole * (*x + off(0.4) * 10.0) + DVec3::new(5.0, -3.0, 2.0);
        *t = turn(off(1.1)) * whole;
    }
    out.part = 0.7;
    out
}

/// What is left of the loads: the slope of it over all unknowns against the
/// matrices, both made symmetric, and over the part of the loads against the lead.
fn compare(model: &Model, loads: &[Load], far: &Far, besides: f64, off: f64, leads: bool) {
    let made = Made::new(model, loads, far).unwrap();
    let unknowns = Unknowns::new(model).unwrap();
    let s = moved(&made, besides);
    let kept = vec![0.0; made.numbers()];
    let look = |s: &State| match made.look(&unknowns, s, &kept) {
        Ok(look) => look,
        Err(fault) => panic!("{fault:?}"),
    };
    let left = |s: &State| -> Vec<f64> {
        let look = look(s);
        (look.inner.iter().zip(&look.outer))
            .map(|(i, o)| i - o)
            .collect()
    };
    let here = look(&s);
    let n = unknowns.count();
    let mut k = vec![0.0; n * n];
    for (places, matrix) in &here.matrices {
        for (r, row) in places.iter().zip(matrix.chunks_exact(places.len())) {
            for (c, v) in places.iter().zip(row) {
                k[r * n + c] += v;
            }
        }
    }
    let step = 1e-6;
    let slope = |at: &dyn Fn(f64) -> State| -> Vec<f64> {
        let (more, less) = (left(&at(step)), left(&at(-step)));
        let both = more.iter().zip(&less);
        both.map(|(a, b)| (a - b) / (2.0 * step)).collect()
    };
    let points = model.points.len();
    let mut slopes = vec![0.0; n * n];
    for c in 0..6 * points {
        let own = slope(&|by| {
            let mut s = s.clone();
            let way = DVec3::AXES[c % 3] * by;
            match c % 6 < 3 {
                true => s.x[c / 6] += way,
                false => s.turns[c / 6] = turn(way) * s.turns[c / 6],
            }
            s
        });
        for (r, v) in own.into_iter().enumerate() {
            slopes[r * n + c] = v;
        }
    }
    // Places and turns do not have the same unit.
    let kind = |r: usize| usize::from(r % 6 >= 3);
    let mut size = [[0.0f64; 2]; 2];
    for r in 0..6 * points {
        for c in 0..6 * points {
            let own = &mut size[kind(r)][kind(c)];
            *own = own.max(slopes[r * n + c].abs());
        }
    }
    for r in 0..6 * points {
        for c in 0..6 * points {
            let mean = |m: &[f64]| 0.5 * (m[r * n + c] + m[c * n + r]);
            let (got, want) = (mean(&k), mean(&slopes));
            let size = size[kind(r)][kind(c)];
            assert!((got - want).abs() <= off * size, "{r} {c}: {got} {want}");
        }
    }
    if leads {
        let own = slope(&|by| State {
            part: s.part + by,
            ..s.clone()
        });
        let size = own.iter().fold(0.0f64, |m, v| m.max(v.abs()));
        for (got, want) in here.lead.iter().zip(own) {
            assert!((got + want).abs() <= off * size, "{got} {}", -want);
        }
    }
}

#[test]
fn of_walls_under_a_pressure_and_heat() {
    let mut m = sheet();
    m.layers[0].layers[0].free = [1e-5, 2e-5, 0.0];
    let mut loads: Vec<Load> = (0..3)
        .map(|shell| Load::Pressure {
            shell,
            pressure: 50.0,
        })
        .collect();
    loads.push(Load::Free(40.0));
    compare(&m, &loads, &Far::default(), 0.02, 1e-5, true);
}

/// Yielding on both sides, elastic in the middle.
#[test]
fn of_walls_that_yield_through_their_thickness() {
    let law = BuiltIn::new(Law::Plastic {
        young: YOUNG,
        poisson: 0.3,
        hardening: Hardening::bilinear(200.0, 5000.0, YOUNG),
    });
    let far = Far {
        walls: vec![Walls::Yielding {
            law: OwnLaw::new(law.unwrap()),
            points: 5,
        }],
        ..Far::default()
    };
    // Twenty times the strain at which it yields.
    compare(&sheet(), &[], &far, 0.02, 1e-3, false);
}

#[test]
fn of_a_cloth_that_folds() {
    let far = Far {
        walls: vec![Walls::Cloth],
        ..Far::default()
    };
    compare(&sheet(), &[], &far, 0.02, 1e-4, false);
}

/// A spring on an arm that turned with two points.
#[test]
fn of_a_spring_on_an_arm() {
    let m = Model {
        points: vec![DVec3::ZERO, DVec3::new(10.0, 2.0, 0.0)],
        springs: vec![Spring {
            of: vec![(0, 0.4), (1, 0.6)],
            arm: DVec3::new(1.0, 3.0, -2.0),
            stiffness: DMat3::from_diagonal(DVec3::new(100.0, 40.0, 70.0)),
        }],
        ..Model::default()
    };
    compare(&m, &[], &Far::default(), 0.05, 1e-6, false);
}

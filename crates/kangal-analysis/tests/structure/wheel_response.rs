// SPDX-License-Identifier: AGPL-3.0-or-later
//! A square plate with a square hole, computed on a quarter, turning past
//! loads that stand around it (docs/design/wheel-response.md).

use crate::common::subtract;
use crate::parts::*;
use glam::DVec3;
use kangal_analysis::structure::wheel_response::*;
use kangal_analysis::structure::*;
use kangal_analysis::{Hold, Meshed};
use kangal_geom::brep::Solid;
use std::f64::consts::TAU;

const HOLE: f64 = 10.0;
const PLATE: f64 = 40.0;
const THICK: f64 = 4.0;
/// A plate pushed along its axis by three pads.
const PADS: usize = 3;

fn quarter() -> Solid {
    subtract(
        &cuboid([0.0; 3], [PLATE, PLATE, THICK]),
        &cuboid([-5.0, -5.0, -5.0], [HOLE, HOLE, THICK + 5.0]),
    )
}

struct Case<'a> {
    structure: Structure<'a>,
    meshed: Meshed,
}

impl<'a> Case<'a> {
    fn new(solid: &'a Solid) -> Case<'a> {
        let mut structure = Structure {
            bodies: vec![body("Quarter", solid, STEEL, 6.0)],
            ..Structure::default()
        };
        let middle = 0.5 * HOLE;
        let bore = [
            flat(&structure, 0, [HOLE, middle, 2.0], [-1.0, 0.0, 0.0]),
            flat(&structure, 0, [middle, HOLE, 2.0], [0.0, -1.0, 0.0]),
        ];
        structure.restraints = vec![hold(Hold::Clamp, bore.to_vec())];
        let meshed = watched(|w| mesh_structure(&structure, w)).unwrap();
        let meshed = meshed.into_iter().next().unwrap();
        Case { structure, meshed }
    }

    /// Between half and one and a half times the speed at which the pads meet
    /// `frequency`, Hz.
    fn plan(&self, frequency: f64, damping: f64) -> ResponsePlan {
        let s = &self.structure;
        let speed = TAU * frequency / PADS as f64;
        ResponsePlan {
            wheel: WheelPlan {
                point: DVec3::ZERO,
                direction: DVec3::Z,
                sectors: 4,
                low: vec![flat(s, 0, [25.0, 0.0, 2.0], [0.0, -1.0, 0.0])],
                high: vec![flat(s, 0, [0.0, 25.0, 2.0], [-1.0, 0.0, 0.0])],
                speed: 0.0,
                loads: Vec::new(),
            },
            speeds: vec![0.5 * speed, speed, 1.5 * speed],
            modes: 3,
            around: vec![RoundLoad {
                faces: vec![flat(s, 0, [25.0, 25.0, THICK], [0.0, 0.0, 1.0])],
                acts: Acts::Along,
                count: PADS,
                amplitudes: vec![0.01],
            }],
            damping,
            by_wave: Vec::new(),
            stream: None,
            deviations: Deviations::default(),
            at_most: 5,
        }
    }

    fn run(&self, plan: &ResponsePlan) -> WheelAnswer {
        watched(|w| compute_wheel_response_on(&self.structure, &self.meshed, plan, w)).unwrap()
    }

    /// The first motion of one wave at rest, Hz.
    fn first(&self) -> f64 {
        let plan = self.plan(1000.0, 0.01).wheel;
        let found = watched(|w| {
            compute_wheel_modes_on(&self.structure, &self.meshed, &plan, None, &[1], 1, w)
        });
        found.unwrap()[0].frequency
    }
}

#[test]
fn a_plate_that_turns_past_pads_swings_at_its_frequency() {
    let solid = quarter();
    let case = Case::new(&solid);
    let first = case.first();
    let plan = case.plan(first, 0.002);
    let found = case.run(&plan);
    // Three pads before four sectors: one wave, with the turning.
    let c = (found.crossings.iter().find(|c| c.number == 1)).expect("the first motion is met");
    assert_eq!((c.order, c.diameters, c.runs), (PADS, 1, 1));
    near("it is met near", c.frequency, first, 0.1);
    near(
        "the pads pass as often",
        PADS as f64 * c.speed / TAU,
        c.frequency,
        1e-9,
    );
    // The same motion with the other engine, at that speed.
    let at = WheelPlan {
        speed: c.speed,
        ..plan.wheel.clone()
    };
    let modes = watched(|w| {
        let state = compute_wheel_on(&case.structure, &case.meshed, &at, w)?;
        compute_wheel_modes_on(&case.structure, &case.meshed, &at, Some(&state), &[1], 1, w)
    })
    .unwrap();
    let own = modes.iter().find(|m| m.runs == 1).unwrap();
    near("as the modes have it", own.frequency, c.frequency, 5e-3);
    assert!(c.swing > 0.0 && amplitudes(&c.stress).iter().any(|s| *s > 0.0));

    // Twice the damping, half the swing.
    let calm = case.run(&case.plan(first, 0.004));
    let calm = calm.crossings.iter().find(|c| c.number == 1).unwrap();
    near("twice the damping", calm.swing, 0.5 * c.swing, 0.02);
}

/// A damping typed for one wave counts for it alone, and a wave that something
/// feeds has no peak.
#[test]
fn a_wave_can_have_a_damping_of_its_own() {
    let solid = quarter();
    let case = Case::new(&solid);
    let first = case.first();
    let mut plan = case.plan(first, 0.002);
    let even = case.run(&plan);
    assert!(even.own.is_empty() && even.stream.is_none());
    let of = |a: &WheelAnswer| a.crossings.iter().find(|c| c.number == 1).unwrap().swing;
    let typed = |runs: i8, damping: f64| {
        vec![WaveDamping {
            diameters: 1,
            runs,
            damping,
        }]
    };
    // The pads drive the wave with the turning.
    plan.by_wave = typed(1, 0.004);
    let calm = case.run(&plan);
    near("twice the damping", of(&calm), 0.5 * of(&even), 0.02);
    let own = |runs: i8| {
        let mut all = calm.own[1].iter();
        let found = all.find(|w| (w.diameters, w.runs, w.number) == (1, runs, 1));
        found.unwrap().damping
    };
    near("with the turning", own(1), 0.004, 0.01);
    near("against it", own(-1), 0.002, 0.01);
    plan.by_wave = typed(-1, 0.004);
    near("the other way", of(&case.run(&plan)), of(&even), 1e-3);
    plan.by_wave = typed(0, -0.001);
    let fed = case.run(&plan);
    assert!(fed.fed > 0 && fed.crossings.is_empty());
}

/// All sectors stiffer alike make an equal wheel again, faster and stiffer;
/// different ones make one sector swing more.
#[test]
fn sectors_that_deviate_alike_stay_equal() {
    let solid = quarter();
    let case = Case::new(&solid);
    let first = case.first();
    let mut plan = case.plan(first, 0.002);
    plan.at_most = 1;
    let e = 0.01;
    plan.deviations.given = vec![e; 4];
    let found = case.run(&plan);
    let c = &found.crossings[0];
    let u = c.unequal.as_ref().unwrap();
    // The pull of the turning does not grow with the stiffness, so the rise
    // is a little smaller than at rest.
    near("the swing", u.factors[0], (1.0f64 + e).powi(-2), 0.01);
    assert_eq!(u.factors.len(), 1);

    plan.deviations = Deviations {
        given: Vec::new(),
        spread: 0.01,
        wheels: 6,
    };
    let found = case.run(&plan);
    let u = found.crossings[0].unequal.as_ref().unwrap();
    assert_eq!((u.factors.len(), u.deviations.len()), (6, 4));
    assert!(u.factors.windows(2).all(|w| w[0] <= w[1]));
    let most = u.factors[5];
    assert!(most > 1.0 && most < 2.0, "error: {most}");
}

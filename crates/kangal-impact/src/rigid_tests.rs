// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rigid bodies against closed answers and against a march in fine steps.

use super::*;
use crate::{Body, Hold, Settings, Spin};
use kangal_fe::nonlinear::Law;
use kangal_field::generate::{box_tet4, linspace};

const DENSITY: f64 = 7.85e-9;

/// The masses of the nodes of a mesh are not spread as those of the full block;
/// this fine it is within two parts in a hundred.
fn block(spin: V3) -> (Study, Bodies, State) {
    let mesh = box_tet4(
        &linspace(-5.0, 5.0, 8),
        &linspace(-15.0, 15.0, 16),
        &linspace(-30.0, 30.0, 24),
    );
    let law = Law::Elastic {
        young: 210_000.0,
        poisson: 0.3,
    };
    let mut body = Body::new("block", mesh, law, DENSITY);
    body.spin = Some(Spin {
        point: [0.0; 3],
        speed: spin,
    });
    let study = Study::new(vec![body], Settings::until(1.0));
    let (bodies, state) = Bodies::new(&study).unwrap();
    (study, bodies, state)
}

/// A body with the numbers given, to follow only its turning.
fn top(inertia: V3, spin: V3) -> Rigid {
    Rigid {
        first: 0,
        arms: Vec::new(),
        mass: 1.0,
        inertia,
        axes: UNIT,
        centre: [0.0; 3],
        turn: UNIT,
        momentum: [0.0; 3],
        spin,
        held: Vec::new(),
    }
}

fn nothing() -> State {
    State {
        u: Vec::new(),
        v: Vec::new(),
        cells: Vec::new(),
        kept: Vec::new(),
        turning: Vec::new(),
        turned: Vec::new(),
    }
}

#[test]
fn mass_and_inertia_come_from_the_nodes() {
    let (study, mut bodies, state) = block([0.0; 3]);
    let own = Rigid::new(&study, &mut bodies, &state, 0).unwrap();
    let (mass, mut inertia) = (own.mass, own.inertia);
    assert!((mass / 1.413e-4 - 1.0).abs() < 1e-9, "{mass}");
    inertia.sort_by(f64::total_cmp);
    for (got, want) in inertia.iter().zip([0.011775, 0.0435675, 0.0529875]) {
        assert!((got / want - 1.0).abs() < 0.03, "{got} is not {want}");
    }
    assert!(bodies.inertia.iter().all(|m| *m == 0.0));
    assert!((bodies.led.iter().sum::<f64>() - mass).abs() < 1e-12 * mass);
    // A push at a corner meets far less than the whole of it.
    let corner = [5.0, 15.0, 30.0];
    let at = own.arms.iter().position(|r| {
        let off = sub(*r, corner);
        dot(off, off) < 1e-9
    });
    let met = own.met(at.unwrap(), [1.0, 0.0, 0.0]);
    assert!((met / 2.134790e-5 - 1.0).abs() < 0.03, "{met}");
}

/// About its middle axis it turns over again and again; the times are those of
/// a march with steps of 2e-5 s.
#[test]
fn a_thrown_block_turns_over_and_keeps_its_spin() {
    let inertia = [0.0529875, 0.0435675, 0.011775];
    let start = [0.1, 100.0, 0.1];
    let spin = [0, 1, 2].map(|k| inertia[k] * start[k]);
    let energy = |own: &Rigid| {
        let (h, w) = own.spinning();
        let along = own.seen(h);
        0.5 * dot(along, w)
    };
    let mut off = Vec::new();
    for step in [5e-4, 2.5e-4] {
        let mut own = top(inertia, spin);
        let (mut turned, mut last, mut state) = (Vec::new(), 1.0, nothing());
        let whole = energy(&own);
        let mut most = 0.0f64;
        for i in 1..=(0.7 / step) as usize {
            own.drift(step, &[], &mut state);
            let (h, w) = own.spinning();
            assert_eq!(h, spin, "nothing pushes");
            if w[1] * last < 0.0 {
                turned.push(step * i as f64);
            }
            last = w[1];
            most = most.max((energy(&own) / whole - 1.0).abs());
        }
        for (got, want) in turned.iter().zip([0.107425, 0.360292, 0.613158]) {
            assert!((got - want).abs() < 1e-3, "{turned:?}");
        }
        assert_eq!(turned.len(), 3);
        off.push(most);
    }
    // Half the step, a quarter of the error.
    let ratio = off[0] / off[1];
    assert!((3.0..5.0).contains(&ratio), "{off:?}");
}

/// An even top: its axis goes round the moment of momentum with |H| / I.
#[test]
fn an_even_top_goes_round() {
    let mut own = top([2.0, 2.0, 1.0], [3.0, 0.0, 4.0]);
    let mut state = nothing();
    for _ in 0..1000 {
        own.drift(0.01, &[], &mut state);
    }
    let axis = own.back(UNIT[2]);
    for (got, want) in axis.iter().zip([0.0042227, 0.0794111, 0.9968330]) {
        assert!((got - want).abs() < 5e-4, "{axis:?}");
    }
}

/// Three nodes held at rest hold the whole; one direction held leaves the rest.
#[test]
fn supports_hold_what_they_ask_for() {
    let hold = |node, direction| Hold {
        body: 0,
        node,
        direction,
        speed: None,
    };
    let (mut study, mut bodies, mut state) = block([10.0, 20.0, 30.0]);
    study.holds = (0..3)
        .flat_map(|k| [0, 5, 60].map(|n| hold(n, UNIT[k])))
        .collect();
    let mut own = Rigid::new(&study, &mut bodies, &state, 0).unwrap();
    own.hold(&[], (0.0, [0.0, 1.0]));
    own.tell(&mut state.v);
    let most = state.v.iter().map(|v| dot(*v, *v)).fold(0.0, f64::max);
    assert!(most.sqrt() < 1e-9, "{most}");

    let (mut study, mut bodies, mut state) = block([10.0, 20.0, 30.0]);
    study.holds = vec![hold(0, UNIT[2])];
    let mut own = Rigid::new(&study, &mut bodies, &state, 0).unwrap();
    own.hold(&[], (0.0, [0.0, 1.0]));
    own.tell(&mut state.v);
    assert!(state.v[0][2].abs() < 1e-9);
    assert!(own.spinning().1.iter().any(|w| w.abs() > 1.0));
}

#[test]
fn a_run_without_waves_has_steps_enough() {
    assert_eq!(step_of_rigid(1.0, 1.0, 0.0, 0), 5e-4);
    assert_eq!(step_of_rigid(1.0, 1.0, 1000.0, 0), 2e-5);
    assert!(step_of_rigid(1.0, 1.0, 0.0, 100) == 1.0 / 4000.0);
}

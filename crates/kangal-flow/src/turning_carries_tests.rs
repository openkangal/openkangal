// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fluid that turns as a whole with its zone keeps its heat and its turbulence where they are:
//! number for number what the same fluid at rest does.

use super::Passing;
use crate::scheme::Cells;
use crate::solve::{Edges, Medium, Slopes, State, ZoneShares};
use crate::turbulence::{Around, Begin, Model};
use crate::{
    blocks, solve, Axis, ByPlace, Case, Condition, Corrections, Flow, Fluid, Heat, Mesh, Motion,
    Options, Place, Rule, Shape, Turbulence, Wall, WallHeat, Watch, Zone,
};
use glam::DVec3;
use std::sync::Arc;

const FLUID: Fluid = Fluid {
    density: 2.0,
    viscosity: 0.02,
    conductivity: 0.05,
    heat_capacity: 3.0,
    expansion: 0.0,
};
/// So thick, and leading heat so well, that a small error of its velocity counts for nothing.
const THICK: Fluid = Fluid {
    viscosity: 2.0,
    conductivity: 5.0,
    ..FLUID
};
/// Of the walls, m/s.
const SPEED: f64 = 3.0;
const AXIS: Axis = Axis {
    through: DVec3::new(0.2, -0.1, 0.0),
    rate: DVec3::new(0.0, 0.0, 5.0),
};

/// A box about an axis that does not go through its middle: its walls push the fluid along.
fn room() -> Mesh {
    blocks([8, 9, 3], [false; 3], |p| {
        DVec3::new(p.x - 0.5, 1.2 * p.y - 0.6, 0.3 * p.z)
    })
}

fn case(turns: bool) -> Case {
    let warm = |p: DVec3| 20.0 + 30.0 * p.x - 10.0 * p.y * p.x;
    let wall = Wall {
        motion: if turns {
            Motion::Turning(AXIS)
        } else {
            Motion::Still
        },
        heat: WallHeat::TemperatureBy(ByPlace(Arc::new(warm))),
        ..Wall::default()
    };
    let mut out = (0..6).fold(Case::new(FLUID), |c, s| {
        c.with(Place::Side(s), Condition::Wall(wall.clone()))
    });
    if turns {
        out.zones = vec![Zone {
            shape: Shape::Everywhere,
            rule: Rule::Turning(AXIS),
        }];
    }
    out
}

#[test]
fn heat_stays_where_it_is_in_what_turns_as_a_whole() {
    let mesh = room();
    let run = |turns: bool| -> Flow {
        let case = Case {
            heat: Heat::Carried,
            fluid: THICK,
            ..case(turns)
        };
        let options = Options {
            tolerance: 1e-8,
            rounds: 1500,
            ..Options::default()
        };
        let mut watch = Watch {
            stopped: &|| false,
            round: &mut |_| {},
        };
        solve(&mesh, &case, &options, &mut watch).unwrap()
    };
    let (rests, turns) = (run(false), run(true));
    let spread = |f: &Flow| {
        let (low, high) =
            (f.temperature.iter()).fold((f64::MAX, f64::MIN), |(l, h), t| (l.min(*t), h.max(*t)));
        high - low
    };
    assert!(spread(&rests) > 15.0);
    for (i, (a, b)) in rests.temperature.iter().zip(&turns.temperature).enumerate() {
        let c = mesh.centre[i];
        let whole = (turns.velocity[i] - AXIS.velocity(c)).length();
        assert!(whole < 0.02, "{c}: {whole}");
        assert!((a - b).abs() < 0.1, "{c}: {a} {b}");
    }
}

/// Fluctuations that differ from place to place die away in both alike.
#[test]
fn turbulence_stays_where_it_is_in_what_turns_as_a_whole() {
    let mesh = room();
    let cells = Cells::fluid(&mesh);
    let two = [
        cells.centre.iter().map(|c| 0.05 + 0.08 * c.x).collect(),
        cells.centre.iter().map(|c| 6.0 + 5.0 * c.y).collect(),
    ];
    let run = |turns: bool, kind: Turbulence| {
        let case = case(turns);
        let edges = Edges::new(&mesh, &cells, &case).unwrap();
        let medium = Medium::even(&cells, &FLUID);
        let zones = ZoneShares::new(&cells, &case.zones);
        let mut s = State::at_rest(&cells, &edges, &medium);
        if turns {
            for (u, c) in s.u.iter_mut().zip(cells.centre) {
                *u = AXIS.velocity(*c);
            }
            for (i, a, _, _) in cells.inner() {
                let f = &cells.faces[i];
                let at = cells.centre[a] + f.start;
                s.flux[i] = FLUID.density * AXIS.velocity(at).dot(f.area);
            }
        }
        let passing = Passing::new(&s, &edges, &medium, &zones);
        assert!(passing.seen.iter().flatten().all(|v| v.abs() < 1e-12));
        assert!(passing.out.iter().all(|v| *v == 0.0));
        let walls: Vec<Option<DVec3>> = s.u_at.iter().map(|v| Some(*v)).collect();
        let nu = vec![FLUID.viscosity / FLUID.density; cells.count()];
        let mut model = Model::new(
            &cells,
            (kind, Corrections::default()),
            &vec![Some(0.0); walls.len()],
            (&medium.density, &nu),
            Begin::Known(two.clone()),
        );
        let turn = Slopes::new(&cells, &edges).velocity(&cells, &s);
        let nothing = [vec![1.0; walls.len()], vec![1.0; walls.len()]];
        // Single stresses turn along, held back the more for it: they come to the same in the end.
        let rounds = match kind {
            Turbulence::Stresses => 400,
            _ => 4,
        };
        for _ in 0..rounds {
            let around = Around {
                cells: &cells,
                turn: &turn,
                u: &s.u,
                density: &medium.density,
                viscosity: &medium.viscosity,
                flux: &s.flux,
                flux_out: &passing.out,
                walls: &walls,
                brings: &nothing,
                relax: 0.7,
                time: None,
                frames: zones.frames(),
                seen: &passing.seen,
                lifts: &[],
            };
            model.at_walls(&around, &mut vec![0.0; walls.len()]);
            model.round(&around);
        }
        model.fields()
    };
    for kind in [Turbulence::Sst, Turbulence::Quick, Turbulence::Stresses] {
        let (rests, turns) = (run(false, kind), run(true, kind));
        for i in 0..cells.count() {
            let (a, b) = (rests.k[i], turns.k[i]);
            assert!(
                // To rounding, beside the square of the speed of the walls.
                (a - b).abs() < 1e-9 * a.abs().max(SPEED * SPEED),
                "{kind:?} {i}: {a} {b}"
            );
            let (a, b) = (rests.omega[i], turns.omega[i]);
            // And beside the rate it all turns with: the quick equation tells one from the shear.
            assert!(
                (a - b).abs() < 1e-8 * a.max(AXIS.rate.z),
                "{kind:?} {i}: {a} {b}"
            );
        }
    }
}

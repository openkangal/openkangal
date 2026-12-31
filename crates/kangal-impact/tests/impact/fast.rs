// SPDX-License-Identifier: AGPL-3.0-or-later
//! Metal that carries more the faster it is strained.

use crate::parts::{balanced, bar, follow, near, node, DENSITY, YOUNG};
use kangal_fe::nonlinear::{Beyond, Faster, Hardening, Law};
use kangal_impact::{Body, Ending, Floor, Hold, Settings, Study};
use kangal_response::{Curve, Interpolation};

/// Never carries more than 300 MPa when it flows slowly.
fn fast(law: Faster) -> Law {
    let curve = Hardening::table(vec![[0.0, 300.0], [1.0, 300.0]], Beyond::Hold);
    Law::Plastic {
        young: YOUNG,
        poisson: 0.3,
        hardening: curve.with_speed(Some(law)),
    }
}

const LAWS: [Faster; 2] = [
    Faster::Power {
        reference: 40.4,
        exponent: 5.0,
    },
    Faster::Log {
        factor: 0.05,
        reference: 1.0,
    },
];

/// A cube of 1 mm is pulled at a given speed, its sides free: the true stress
/// along it is the 300 MPa of the curve times the law at `v / l`, the speed of
/// its true strain.
#[test]
fn a_cube_pulled_at_a_given_speed_carries_what_the_law_says() {
    for law in LAWS {
        for speed in [500.0, 5000.0] {
            let mesh = bar(0.0, 1.0, 1.0, 2, 2);
            let ends = ["x0", "x1"].map(|s| mesh.node_sets[s].clone());
            let end = 0.08 / speed;
            let mut study = Study::new(
                vec![Body::new("cube", mesh, fast(law), DENSITY)],
                Settings::until(end),
            );
            // Slowly in, so that no wave rings in the cube.
            let ramp = vec![[0.0, 0.0], [0.1 * end, speed], [end, speed]];
            study
                .curves
                .push(Curve::new(ramp, Interpolation::Linear).expect("rising"));
            for (nodes, speed) in ends.into_iter().zip([None, Some(0)]) {
                study.holds.extend(nodes.into_iter().map(|node| Hold {
                    body: 0,
                    node,
                    direction: [1.0, 0.0, 0.0],
                    speed,
                }));
            }
            for (set, axis) in [("y0", [false, true, false]), ("z0", [false, false, true])] {
                assert!(study.hold_set(0, set, axis));
            }
            let out = follow(&study);
            assert_eq!(out.ending, Ending::Complete);
            let last = &out.frames[out.frames.len() - 1].bodies[0];
            let far = node(&study.bodies[0].mesh, [1.0, 1.0, 1.0]) as usize;
            let length = 1.0 + last.displacement[3 * far];
            let want = 300.0 * law.times(speed / length);
            near(last.stress[far][0], want, 0.02);
            balanced(&out, 0.03);
        }
    }
}

/// A bar against a wall. By Taylor's formula the logarithm of what is left of
/// its length goes with one over the yield stress, so two bars tell how much
/// more stress one had. Its strain grows at `v / 2 L` in the mean: it is
/// shortened by `e L` while its free end slows from `v` to rest.
#[test]
fn a_fast_bar_keeps_more_of_its_length_at_the_wall() {
    let shortened = |law: Law| {
        let body = Body::new("bar", bar(0.0, 30.0, 6.0, 20, 4), law, DENSITY);
        let mut study = Study::new(
            vec![body.moving([-150_000.0, 0.0, 0.0])],
            Settings::until(9e-5),
        );
        study.floors.push(Floor {
            point: [0.0; 3],
            normal: [1.0, 0.0, 0.0],
            friction: 0.0,
        });
        let out = follow(&study);
        assert_eq!(out.ending, Ending::Complete);
        balanced(&out, 0.03);
        let mesh = &study.bodies[0].mesh;
        let last = &out.frames[out.frames.len() - 1].bodies[0];
        let ends = [[30.0, 3.0, 3.0], [0.0, 6.0, 3.0]].map(|p| 3 * node(mesh, p) as usize);
        1.0 + (last.displacement[ends[0]] - last.displacement[ends[1]]) / 30.0
    };
    let slow = shortened(Law::Plastic {
        young: YOUNG,
        poisson: 0.3,
        hardening: Hardening::table(vec![[0.0, 300.0], [1.0, 300.0]], Beyond::Hold),
    });
    let quick = shortened(fast(LAWS[1]));
    println!("{slow} < {quick}");
    let raised = slow.ln() / quick.ln();
    near(raised, LAWS[1].times(150_000.0 / 60.0), 0.05);
}

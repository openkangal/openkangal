// SPDX-License-Identifier: AGPL-3.0-or-later
//! Loads that differ from sector to sector, on a square plate with a square
//! hole computed on a quarter (docs/design/wheel-strength.md).

use crate::common::subtract;
use crate::parts::*;
use glam::DVec3;
use kangal_analysis::structure::*;
use kangal_analysis::{Action, Hold};

/// Shares of a load that come together on every sector give what the load does
/// when it stands on all, beside the turning and the warmth.
#[test]
fn shares_of_a_load_add_up_to_the_whole() {
    let part = subtract(
        &cuboid([0.0; 3], [40.0, 40.0, 4.0]),
        &cuboid([-5.0, -5.0, -5.0], [10.0, 10.0, 9.0]),
    );
    let mut quarter = Structure {
        bodies: vec![body("Quarter", &part, STEEL, 6.0)],
        ..Structure::default()
    };
    let bore = [
        flat(&quarter, 0, [10.0, 5.0, 2.0], [-1.0, 0.0, 0.0]),
        flat(&quarter, 0, [5.0, 10.0, 2.0], [0.0, -1.0, 0.0]),
    ];
    quarter.restraints = vec![hold(Hold::Clamp, bore.to_vec())];
    let warm = Load::Heat {
        rise: 50.0,
        bodies: Vec::new(),
    };
    let push = Load::Faces {
        action: Action::Force(DVec3::new(-900.0, 200.0, 100.0)),
        faces: vec![flat(&quarter, 0, [40.0, 20.0, 2.0], [1.0, 0.0, 0.0])],
    };
    let mut plan = WheelPlan {
        point: DVec3::ZERO,
        direction: DVec3::Z,
        sectors: 4,
        low: vec![flat(&quarter, 0, [25.0, 0.0, 2.0], [0.0, -1.0, 0.0])],
        high: vec![flat(&quarter, 0, [0.0, 25.0, 2.0], [-1.0, 0.0, 0.0])],
        speed: 1500.0,
        loads: vec![warm.clone()],
    };
    let meshed = watched(|w| mesh_structure(&quarter, w)).unwrap();
    let shares = [[1.0, 0.0, 0.25, 0.5], [0.0, 1.0, 0.75, 0.5]];
    let unlike = shares.map(|parts| UnlikeLoads {
        loads: vec![push.clone()],
        parts: parts.to_vec(),
    });
    let loaded =
        watched(|w| compute_wheel_loads_on(&quarter, &meshed[0], &plan, &unlike, 9, w)).unwrap();
    assert_eq!((loaded.shown.len(), loaded.largest.len()), (4, 4));
    plan.loads.push(push);
    let alike = watched(|w| compute_wheel_on(&quarter, &meshed[0], &plan, w)).unwrap();
    let most = |v: &[f64]| v.iter().copied().fold(0.0, f64::max);
    let highest = most(&alike.von_mises);
    let longest = alike.displacement.iter().map(|d| d.length());
    let longest = longest.fold(0.0, f64::max);
    for (j, own) in loaded.shown.iter().enumerate() {
        assert_eq!(own.sector, j);
        for (a, b) in own.displacement.iter().zip(&alike.displacement) {
            assert!(a.distance(*b) < 1e-7 * longest, "sector {j}: {a} not {b}");
        }
        for (a, b) in own.von_mises.iter().zip(&alike.von_mises) {
            assert!((a - b).abs() < 1e-6 * highest, "sector {j}: {a} not {b}");
        }
    }
    // One that is kept is the one with the highest stress.
    let one = [UnlikeLoads {
        parts: vec![0.0, 0.0, 1.0, 0.0],
        ..unlike[0].clone()
    }];
    plan.loads.clear();
    plan.speed = 0.0;
    let found = watched(|w| compute_wheel_loads_on(&quarter, &meshed[0], &plan, &one, 1, w));
    let found = found.unwrap();
    assert_eq!(found.shown.len(), 1);
    assert_eq!(found.shown[0].sector, 2);
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Volumes worked out by hand (docs/design/mould-halves.md, "Known answers").

use super::{halves, Halves, MouldHalves, Walls};
use crate::body::{Body, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId};
use crate::naming::{FaceName, Role};
use crate::sketch::ElementId;
use glam::DVec3;
use kangal_kernel::boolean::{subtract, unite, BooleanResult};
use kangal_kernel::brep::Solid;
use kangal_kernel::check::check_solid;
use kangal_kernel::geom::Frame;
use kangal_kernel::primitive::{make_box, make_cylinder, make_sphere};
use std::f64::consts::PI;
use std::sync::Arc;

const PART: FeatureId = FeatureId(90);

fn frame(origin: DVec3, z: DVec3) -> Frame {
    let x = if z.x.abs() > 0.5 { DVec3::Y } else { DVec3::X };
    Frame {
        origin,
        x,
        y: z.cross(x),
        z,
    }
}

fn cuboid(lo: [f64; 3], size: [f64; 3]) -> Solid {
    let at = frame(DVec3::from_array(lo), DVec3::Z);
    make_box(&at, size[0], size[1], size[2]).unwrap()
}

fn solid(made: BooleanResult) -> Solid {
    match made {
        BooleanResult::Solid { solid, .. } => solid,
        BooleanResult::Empty => panic!("nothing left"),
    }
}

fn mould(part: Solid, x: MouldHalves) -> Result<Halves, Failure> {
    let name = |i| FaceName::new(PART, Role::Side, ElementId(i as u32), 0);
    let names = (0..part.faces.len()).map(name).collect();
    let body = Arc::new(Body::new(part, names));
    let of = |id: FeatureId| (id == PART).then(|| body.clone());
    let x = MouldHalves {
        body: Some(PART),
        ..x
    };
    let made = halves(&Document::new(), &Build::default(), &x, None, &of)?;
    assert!(check_solid(&made.cavity.solid).is_ok());
    assert!(check_solid(&made.core.solid).is_ok());
    Ok(made)
}

fn exact() -> MouldHalves {
    MouldHalves {
        shrinkage: [0.0; 3],
        ..MouldHalves::default()
    }
}

fn near(got: f64, want: f64) {
    assert!((got - want).abs() <= 1e-6 * want, "{got} vs {want}");
}

#[test]
fn the_walls_of_a_box_go_where_they_are_asked() {
    let part = || cuboid([0.0; 3], [100.0, 50.0, 20.0]);
    let of = |walls, height| {
        let x = MouldHalves {
            walls,
            height,
            ..exact()
        };
        let v = mould(part(), x).unwrap().volumes;
        near(v.part, 100_000.0);
        [v.cavity, v.core]
    };
    let both = |got: [f64; 2], want: [f64; 2]| {
        near(got[0], want[0]);
        near(got[1], want[1]);
    };
    both(of(Walls::Core, 0.0), [704_000.0, 956_000.0]);
    both(of(Walls::Cavity, 0.0), [956_000.0, 704_000.0]);
    both(of(Walls::Height, 5.0), [893_000.0, 767_000.0]);
}

#[test]
fn a_ball_is_parted_at_its_middle() {
    let ball = make_sphere(&frame(DVec3::new(3.0, 4.0, 5.0), DVec3::Z), 10.0).unwrap();
    let x = MouldHalves {
        side: 10.0,
        above: 10.0,
        below: 10.0,
        ..exact()
    };
    let made = mould(ball, x).unwrap();
    assert!((made.height.unwrap() - 5.0).abs() < 1e-6);
    near(made.volumes.cavity, 29905.6049);
    near(made.volumes.core, 29905.6049);
}

/// 0 to 30 filled from 0 to 10, 30 to 60 from 5 to 25; 10 deep.
#[test]
fn a_step_is_parted_between_its_heights() {
    let low = cuboid([0.0; 3], [30.0, 10.0, 10.0]);
    let high = cuboid([30.0, 0.0, 5.0], [30.0, 10.0, 20.0]);
    let x = MouldHalves {
        walls: Walls::Cavity,
        side: 20.0,
        above: 20.0,
        below: 15.0,
        ..exact()
    };
    let made = mould(solid(unite(&low, &high).unwrap()), x).unwrap();
    near(made.height.unwrap(), 5.0);
    near(made.volumes.part, 9_000.0);
    near(made.volumes.cavity, 192_500.0);
    near(made.volumes.core, 98_500.0);
}

#[test]
fn a_mould_is_larger_than_its_part() {
    let x = MouldHalves {
        shrinkage: [2.0, 1.0, 2.0],
        ..MouldHalves::default()
    };
    let [a, b, _] = x.factors().unwrap();
    near(100.0 * a, 102.040816);
    near(50.0 * b, 50.505051);
    let times = MouldHalves {
        times: true,
        ..x.clone()
    };
    near(100.0 * times.factors().unwrap()[0], 102.0);
    let made = mould(cuboid([0.0; 3], [100.0, 50.0, 20.0]), x).unwrap();
    near(made.volumes.part, 105_175.0);
    let no = MouldHalves {
        shrinkage: [-1.0, 0.0, 0.0],
        ..exact()
    };
    assert_eq!(no.factors(), None);
}

/// A hole along the pull is shut by the flat face; one through the side is an
/// undercut.
#[test]
fn a_hole_across_the_pull_is_refused() {
    let block = || cuboid([0.0; 3], [60.0, 40.0, 30.0]);
    let bored = |at: DVec3, along: DVec3| {
        let hole = make_cylinder(&frame(at - along * 100.0, along), 5.0, 200.0).unwrap();
        solid(subtract(&block(), &hole).unwrap())
    };
    let upright = bored(DVec3::new(30.0, 20.0, 0.0), DVec3::Z);
    let made = mould(upright, exact()).unwrap();
    near(made.volumes.part, 72_000.0 - PI * 25.0 * 30.0);
    near(made.volumes.cavity, 120.0 * 100.0 * 40.0);
    let across = bored(DVec3::new(30.0, 0.0, 15.0), DVec3::Y);
    assert_eq!(
        mould(across, exact()).unwrap_err().key,
        "err_mould_undercut"
    );
}

/// A cylinder lying has straight lines at the height of its axis; scaled
/// unevenly across it, it would be none.
#[test]
fn a_lying_cylinder_is_parted_along_its_axis() {
    let lying = || make_cylinder(&frame(DVec3::new(0.0, 0.0, 7.0), DVec3::X), 10.0, 50.0).unwrap();
    let made = mould(lying(), exact()).unwrap();
    assert!((made.height.unwrap() - 7.0).abs() < 1e-6);
    near(made.volumes.cavity, 110.0 * 80.0 * 50.0 - PI * 50.0 * 50.0);
    let along = |shrinkage| MouldHalves {
        shrinkage,
        ..MouldHalves::default()
    };
    assert!(mould(lying(), along([2.0, 1.0, 1.0])).is_ok());
    let refused = mould(lying(), along([1.0, 1.0, 2.0])).unwrap_err();
    assert_eq!(refused.key, "err_mould_round");
}

#[test]
fn a_round_block_holds_the_corners() {
    let x = MouldHalves {
        round: true,
        side: 5.0,
        above: 10.0,
        below: 10.0,
        ..exact()
    };
    let v = mould(cuboid([0.0; 3], [60.0, 80.0, 20.0]), x)
        .unwrap()
        .volumes;
    near(v.cavity, PI * 55.0 * 55.0 * 10.0);
    near(v.core, PI * 55.0 * 55.0 * 30.0 - 96_000.0);
}

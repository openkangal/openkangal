// SPDX-License-Identifier: AGPL-3.0-or-later
//! M8 as a plain cylinder in a hole of 6.8, 16 deep: they share
//! 16 pi (4^2 - 3.4^2) = 223.1787 mm3, 0.6 a side, and that is the thread
//! (0.5413 * 1.25 + 0.05 = 0.7266).

use super::{on_part, pair_in_threads, Threads};
use crate::clash::pair::Body;
use crate::clash::{Kind, Options};
use glam::DVec3;
use kangal_kernel::boolean;
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::Frame;
use kangal_kernel::hlr::ThreadCylinder;
use kangal_kernel::primitive::{make_box, make_cylinder};
use kangal_kernel::transform::Transform;

fn at(x: f64, y: f64, z: f64) -> Transform {
    Transform::translation(DVec3::new(x, y, z))
}

fn body(solid: Solid) -> Body<'static> {
    Body::alone(solid)
}

/// A block of 40 x 40 x 30 with a hole of 6.8, 16 deep, from its top.
fn block() -> Body<'static> {
    let block = make_box(&Frame::WORLD, 40.0, 40.0, 30.0).unwrap();
    let hole = make_cylinder(&Frame::WORLD, 3.4, 20.0).unwrap();
    let hole = hole.transformed(&at(20.0, 20.0, 14.0));
    let cut = boolean::subtract(&block, &hole).unwrap();
    body(cut.solid().unwrap().clone())
}

/// A pin of 8 with its end at height `z`, `x` beside the hole's axis.
fn screw(x: f64, z: f64, pitch: f64) -> (Body<'static>, ThreadCylinder) {
    let pin = make_cylinder(&Frame::WORLD, 4.0, 30.0).unwrap();
    let thread = ThreadCylinder {
        origin: DVec3::new(20.0 + x, 20.0, z),
        axis: DVec3::Z,
        length: 25.0,
        diameter: 8.0,
        pitch,
        internal: false,
    };
    (body(pin.transformed(&at(20.0 + x, 20.0, z))), thread)
}

fn told(x: f64, z: f64, pitch: f64, tapped: Option<f64>) -> (Option<Kind>, f64, bool) {
    let (pin, thread) = screw(x, z, pitch);
    let own: Vec<ThreadCylinder> = tapped
        .map(|pitch| ThreadCylinder {
            origin: DVec3::new(20.0, 20.0, 30.0),
            axis: -DVec3::Z,
            length: 16.0,
            diameter: 8.0,
            pitch,
            internal: true,
        })
        .into_iter()
        .collect();
    let (row, silent) = pair_in_threads(
        (&[block()], &own),
        (&[pin], &[thread]),
        &Options::default(),
        None,
    );
    let volume = row.as_ref().map_or(0.0, |r| r.volume);
    (row.map(|r| r.kind), volume, silent)
}

#[test]
fn a_screw_in_its_thread_is_silent_and_one_beside_it_is_a_clash() {
    // Without the rule: a clash of the volume by hand.
    let (pin, _) = screw(0.0, 14.0, 1.25);
    let (row, silent) =
        pair_in_threads((&[block()], &[]), (&[pin], &[]), &Options::default(), None);
    let row = row.expect("a clash");
    assert!(!silent && row.kind == Kind::Clash);
    let ring = 16.0 * std::f64::consts::PI * (16.0 - 3.4 * 3.4);
    assert!((ring - 223.1787).abs() < 1e-4);
    assert!((row.volume - ring).abs() < 1e-6 * ring, "{}", row.volume);

    assert_eq!(told(0.0, 14.0, 1.25, None), (None, 0.0, true));
    assert_eq!(told(0.0, 14.0, 1.25, Some(1.25)), (None, 0.0, true));
    assert_eq!(told(1.0, 14.0, 1.25, None).0, Some(Kind::Clash));
    // 2 mm too long: it goes into the bottom of the hole.
    assert_eq!(told(0.0, 12.0, 1.25, None).0, Some(Kind::Clash));
    // A fine thread in the hole of the coarse one, and too narrow a hole.
    assert_eq!(told(0.0, 14.0, 1.25, Some(1.0)).0, Some(Kind::Clash));
    assert_eq!(told(0.0, 14.0, 0.75, None).0, Some(Kind::Clash));
}

#[test]
fn threads_belong_to_their_part() {
    let (_, thread) = screw(0.0, 14.0, 1.25);
    let all: Threads = vec![(3, thread), (4, thread)];
    assert_eq!(on_part(&all, 3).len(), 1);
    assert!(on_part(&all, 5).is_empty());
}

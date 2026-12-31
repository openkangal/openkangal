// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::MeshOptions;
use kangal_geom::geom::Frame;
use kangal_geom::primitive::make_box;

/// Points put close and closer to a corner, as a fault would: it ends with the
/// place, far below the largest number of nodes.
#[test]
fn a_mesh_that_grows_without_end_is_stopped_with_the_place() {
    let s = make_box(&Frame::WORLD, 10.0, 10.0, 10.0).unwrap();
    let opts = MeshOptions::new(5.0);
    let mut m = Mesher::new(&s, &opts).unwrap();
    m.build_skin().unwrap();
    let stopped = (0..200_000).find_map(|i| {
        let p = DVec3::splat(1.0 / f64::from(i + 1));
        m.new_vertex(p, On::Face(0));
        m.check_growth(FailedIn::Recovery).err()
    });
    let why = stopped.expect("it is stopped");
    let failure = why.failure().expect("with a place");
    assert!(failure.reason.contains("without end"), "{why}");
    assert!(DVec3::from(failure.point).length() < 0.01);
    assert!(m.dt.pts.len() < 40_000, "{}", m.dt.pts.len());
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! The same input gives the same mesh, acute parts end, failures say where
//! (docs/design/mesher-robustness.md).

mod common;

use common::*;
use glam::DVec3;
use kangal_geom::brep::Solid;
use kangal_geom::geom::{Frame, Plane};
use kangal_geom::profile::{find_loops, regions};
use kangal_volmesh::quality_limits::QualityLimits;
use kangal_volmesh::quality_report::{quality_report, Rating};
use kangal_volmesh::{mesh_solid, surface_mesh, MeshError, MeshOptions, MeshStage, Order, Told};

fn prism(pts: &[[f64; 2]], h: f64) -> Solid {
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
    };
    let regs = regions(&find_loops(&polyline(pts), 1e-9));
    kangal_geom::prism::prism(&plane, &regs, 0.0, h).0
}

#[test]
fn the_same_part_gives_the_same_mesh() {
    let s = bracket();
    let o = MeshOptions::new(6.0);
    let (a, b) = (mesh_solid(&s, &o).unwrap(), mesh_solid(&s, &o).unwrap());
    assert_eq!(a.mesh.nodes, b.mesh.nodes);
    assert_eq!(a.mesh.blocks[0].conn, b.mesh.blocks[0].conn);
    assert_eq!(a.mesh.side_sets, b.mesh.side_sets);
    assert!(a.stats.notes.is_empty(), "{:?}", a.stats.notes);
}

/// Wedges down to 12°: the mesh closes, its volume is right and it does not
/// run down to the smallest size at the tip.
#[test]
fn an_acute_wedge_does_not_run_away() {
    for angle in [40.0f64, 25.0, 12.0] {
        let top = 40.0 * angle.to_radians().tan();
        let s = prism(&[[0.0, 0.0], [40.0, 0.0], [40.0, top]], 15.0);
        let vm = mesh_solid(&s, &MeshOptions::new(4.0)).unwrap();
        report(&format!("wedge {angle}"), &s, &vm);
        check_mesh(&s, &vm);
        let v = kangal_volmesh::quality::volume(&vm.mesh);
        assert!(rel(v, 0.5 * 40.0 * top * 15.0) < 1e-10, "{v}");
        // A size of 4 asks for a few hundred corners at most.
        assert!(vm.stats.nodes < 30_000, "{} nodes", vm.stats.nodes);
    }
}

/// Two boxes with a common face in one body: their points coincide. The
/// failure names faces or edges of the part and a point on them.
#[test]
fn a_failure_says_where() {
    let at = |x: f64| Frame {
        origin: DVec3::new(x, 0.0, 0.0),
        ..Frame::WORLD
    };
    let make = |x| kangal_geom::primitive::make_box(&at(x), 10.0, 8.0, 6.0).unwrap();
    let s = Solid::side_by_side(&[&make(0.0), &make(10.0)]);
    let mut o = MeshOptions::new(4.0);
    o.order = Order::Linear;
    o.face_names = (0..s.faces.len()).map(|f| format!("Pad.{f}")).collect();
    let e = mesh_solid(&s, &o).unwrap_err();
    println!("{e}");
    let f = e.failure().expect("a failure with a place").clone();
    assert!(!f.names.is_empty(), "{f:?}");
    let p = DVec3::from(f.point);
    let inside = p.cmpge(DVec3::splat(-1e-9)).all()
        && p.cmple(DVec3::new(20.0, 8.0, 6.0) + DVec3::splat(1e-9))
            .all();
    assert!(inside, "{p}");
    for name in &f.names {
        assert!(e.to_string().contains(name.as_str()), "{e}");
    }
    // It ends with what was tried, and the size at the place is known.
    assert!(e.to_string().contains("ways were tried"), "{e}");
    assert!(f.size > 0.0 && f.size <= 4.0, "{}", f.size);
}

/// The stages of a mesh are told in order, each with its name.
#[test]
fn the_progress_is_told() {
    static TOLD: std::sync::Mutex<Vec<Told>> = std::sync::Mutex::new(Vec::new());
    let mut o = MeshOptions::new(6.0);
    o.tell = Some(|told| TOLD.lock().unwrap().push(told));
    mesh_solid(&block(20.0, 10.0, 10.0), &o).unwrap();
    let told = TOLD.lock().unwrap().clone();
    use MeshStage::{Check, Inside, Shapes, Sizes, Skin};
    let stages: Vec<MeshStage> = told.iter().map(|t| t.stage).collect();
    assert_eq!(stages, [Skin, Inside, Sizes, Shapes, Check]);
    let counted = |(k, t): (usize, &Told)| (t.at, t.of, t.tried) == (k, 5, 0);
    assert!(told.iter().enumerate().all(counted), "{told:?}");
}

#[test]
fn a_stop_is_no_failure_to_retry() {
    let mut o = MeshOptions::new(6.0);
    o.stop = Some(|| true);
    assert_eq!(
        mesh_solid(&block(20.0, 10.0, 10.0), &o).unwrap_err(),
        MeshError::Stopped
    );
    // Too fine a size is refused as such, not tried even finer.
    let mut o = MeshOptions::new(0.5);
    o.max_nodes = 100;
    assert_eq!(
        mesh_solid(&block(20.0, 10.0, 10.0), &o).unwrap_err(),
        MeshError::TooManyNodes(100)
    );
}

/// A pin hole across a shaft: a narrow bore between two curved rims. Its
/// skin must not close with flat triangles from wall to wall where many
/// elements go around a circle, nor be given up where only three or four do.
#[test]
fn a_bore_across_a_shaft_stays_open_at_any_fineness() {
    let across = Frame::new(DVec3::new(55.0, 0.0, -15.0), DVec3::Z, DVec3::X).unwrap();
    let drill = kangal_geom::primitive::make_cylinder(&across, 2.0, 30.0).unwrap();
    let s = subtract(&shaft(), &drill);
    let mut last = 0;
    for around in [3, 4, 6, 9, 12, 16] {
        let mut o = MeshOptions::new(8.0);
        (o.sag, o.min_size) = (Some(1.28), Some(1.0));
        o.per_circle = Some(around);
        o.max_nodes = 30_000;
        let vm = mesh_solid(&s, &o).unwrap_or_else(|e| panic!("{around} around: {e}"));
        check_mesh(&s, &vm);
        // The chords take away a little of a round part, less with more.
        let off = rel(kangal_volmesh::quality::volume(&vm.mesh), brep_volume(&s));
        println!(
            "{around}: {} nodes, volume off by {off:.2e}",
            vm.mesh.nodes.len()
        );
        assert!(off < if around < 9 { 0.05 } else { 0.01 });
        if around >= 6 {
            assert!(vm.mesh.nodes.len() > last, "{around}");
            last = vm.mesh.nodes.len();
        }
    }
}

/// Sizes that ask for more nodes than can be counted end as too many.
#[test]
fn absurdly_small_sizes_are_refused_not_counted_over() {
    let s = block(1.0, 1.0, 1.0);
    let mut o = MeshOptions::new(1e-300);
    o.sag = Some(1e-300);
    assert!(matches!(
        mesh_solid(&s, &o),
        Err(MeshError::TooManyNodes(_))
    ));
}

/// A round bar at any size: the skin and the inside are made for the same
/// sizes. Near 25 the strips around it are most easily twice as many as the
/// inside is filled for.
#[test]
fn a_round_bar_is_good_at_every_size() {
    let bar = kangal_geom::primitive::make_cylinder(&Frame::WORLD, 50.0, 300.0).unwrap();
    for size in [
        60.0, 50.0, 40.0, 36.0, 30.0, 27.0, 25.0, 24.8, 24.5, 21.0, 15.0,
    ] {
        let mut o = MeshOptions::new(size);
        (o.sag, o.min_size) = (Some(0.16 * size), Some(size / 8.0));
        o.max_turn = std::f64::consts::FRAC_PI_4;
        let vm = mesh_solid(&bar, &o).unwrap_or_else(|e| panic!("at {size}: {e}"));
        report(&format!("bar at {size}"), &bar, &vm);
        check_mesh(&bar, &vm);
        let again = vm.stats.notes.iter().find(|n| n.starts_with("meshed "));
        assert_eq!(again, None, "at {size}");
        let r = quality_report(&vm.mesh, &QualityLimits::default(), 1).unwrap();
        assert_eq!(
            r.verdict.rating,
            Rating::Good,
            "{size}: {}",
            r.verdict.reason
        );
        let off = rel(kangal_volmesh::quality::volume(&vm.mesh), brep_volume(&bar));
        assert!(off < 0.005, "at {size}: {off}");
    }
}

/// Where the sag decides, a circle has the pieces it needs, and not twice as
/// many because one fewer was a trace too few.
#[test]
fn a_circle_is_not_split_twice_for_a_trace_of_the_sag() {
    let bar = kangal_geom::primitive::make_cylinder(&Frame::WORLD, 50.0, 300.0).unwrap();
    for sag in [1.0, 0.8, 0.6, 0.55, 0.5, 0.45, 0.4, 0.25] {
        let mut o = MeshOptions::new(25.0);
        (o.sag, o.min_size) = (Some(sag), Some(3.0));
        o.max_turn = std::f64::consts::FRAC_PI_4;
        let needed = std::f64::consts::PI / (1.0 - sag / 50.0f64).acos();
        let skin = surface_mesh(&bar, &o).unwrap();
        let circles = skin.edges.iter().zip(&bar.edges);
        for (points, _) in circles.filter(|(_, e)| e.is_closed()) {
            let pieces = points.len() as f64 - 1.0;
            assert!(
                (needed - 1e-9..needed + 1.5).contains(&pieces),
                "{pieces} pieces, {needed:.2} needed for a sag of {sag}"
            );
        }
    }
}

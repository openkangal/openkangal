// SPDX-License-Identifier: AGPL-3.0-or-later
//! Everyday parts at five sizes: how many are meshed, how many are refused and
//! why, without and with the rule that joins slivers
//! (docs/design/mesh-joined-faces.md, "Everyday parts"). Long, so it is only run by
//! name: `cargo test --release -p kangal-volmesh --test everyday -- --ignored --nocapture`.

mod common;
#[path = "common/machine_parts.rs"]
mod machine_parts;

use common::*;
use glam::DVec3;
use kangal_geom::brep::Solid;
use kangal_geom::geom::{Frame, Plane};
use kangal_geom::primitive::make_cylinder;
use kangal_geom::profile::{find_loops, regions};
use kangal_turbo::{wheel, WheelKind, WheelSpec};
use kangal_volmesh::{mesh_solid, MeshOptions};
use machine_parts as part;

/// The volume may be off by this part, whatever is joined by the rule.
const VOLUME: f64 = 0.03;

fn cylinder(at: [f64; 3], along: DVec3, r: f64, l: f64) -> Solid {
    let f = Frame::new(at.into(), along, along.any_orthonormal_vector()).unwrap();
    make_cylinder(&f, r, l).unwrap()
}

/// Eleven fins 1.5 thick and 25 high on a base of 4.
fn heat_sink() -> Solid {
    let mut outline = vec![[0.0, 0.0], [71.5, 0.0]];
    for n in (0..11).rev() {
        let x = 7.0 * f64::from(n);
        outline.extend([[x + 1.5, 29.0], [x, 29.0]]);
        if n > 0 {
            outline.extend([[x, 4.0], [x - 5.5, 4.0]]);
        }
    }
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Z,
    };
    let loops = find_loops(&polyline(&outline), 1e-9);
    kangal_geom::prism::prism(&plane, &regions(&loops), 0.0, 60.0).0
}

/// A cup of a wall of 0.8 with a bore that leaves a sliver of its rim.
fn cup() -> Solid {
    let body = cylinder([0.0; 3], DVec3::Z, 22.0, 20.0);
    let room = cylinder([0.0, 0.0, 0.8], DVec3::Z, 21.2, 20.0);
    let bore = cylinder([0.0, 0.0, 15.9], DVec3::X, 4.0, 30.0);
    subtract(&subtract(&body, &room), &bore)
}

/// A round milled into the edge of a block at a slant, so that it runs out to
/// nothing in the middle of the top.
fn running_out() -> Solid {
    let along = DVec3::new(1.0, 0.0, 0.08).normalize();
    let cutter = cylinder([-5.0, 0.0, 18.0], along, 3.0, 90.0);
    subtract(&block(60.0, 40.0, 20.0), &cutter)
}

/// A bore that touches the side of a block from inside, 0.05 of wall left.
fn nearly_open() -> Solid {
    let bore = cylinder([30.0, 5.05, -1.0], DVec3::Z, 5.0, 22.0);
    subtract(&block(60.0, 40.0, 20.0), &bore)
}

/// A compressor wheel with root fillets around the noses of its blades.
fn bladed_wheel() -> Solid {
    let mut spec = WheelSpec::preset(WheelKind::RadialCompressor);
    spec.blades = 6;
    wheel::build(&spec.wheel().unwrap()).unwrap().solid
}

#[test]
#[ignore = "long: every part at five sizes, twice; meant for a release build"]
fn everyday_parts_are_meshed_or_refused_with_a_place() {
    let parts: [(&str, fn() -> Solid, f64); 17] = [
        ("bracket", bracket, 6.0),
        ("shaft", shaft, 6.0),
        ("ribbed bracket", part::ribbed_bracket, 6.0),
        ("flange", part::flange, 6.0),
        ("housing", part::housing, 7.0),
        ("keyway shaft", part::keyway_shaft, 5.0),
        ("stepped pin", part::stepped_pin, 3.0),
        ("thin cover", part::thin_cover, 5.0),
        ("pipe tee", part::pipe_tee, 6.0),
        ("lever", part::lever, 5.0),
        ("clamp", part::clamp, 4.0),
        ("free-form top", part::free_form, 5.0),
        ("heat sink", heat_sink, 5.0),
        ("cup", cup, 6.0),
        ("running out", running_out, 6.0),
        ("nearly open", nearly_open, 6.0),
        ("bladed wheel", bladed_wheel, 5.0),
    ];
    let mut wrong = Vec::new();
    for by_rule in [false, true] {
        let (mut made, mut refused) = (0, Vec::new());
        for (name, build, usual) in parts {
            let s = build();
            for share in [3.0, 2.0, 1.0, 0.7, 0.5] {
                let size = usual * share;
                let mut o = MeshOptions::new(size);
                (o.sag, o.min_size) = (Some(0.16 * size), Some(size / 8.0));
                o.max_turn = std::f64::consts::FRAC_PI_4;
                o.joined.by_rule = by_rule;
                let what = format!("{name} at {size:.1}, by the rule: {by_rule}");
                let begun = std::time::Instant::now();
                match mesh_solid(&s, &o) {
                    Ok(vm) => {
                        made += 1;
                        let v = kangal_volmesh::quality::volume(&vm.mesh);
                        let off = rel(v, brep_volume(&s));
                        let (n, least) = (vm.stats.tets, vm.stats.min_dihedral);
                        let took = begun.elapsed().as_secs_f64();
                        println!(
                            "{what}: {n} elements from {least:.1} deg, volume {off:.1e}, {took:.1} s"
                        );
                        vm.stats.notes.iter().for_each(|n| println!("    {n}"));
                        if off > VOLUME {
                            wrong.push(format!("{what}: volume off by {off:.3}"));
                        }
                    }
                    Err(e) => {
                        let took = begun.elapsed().as_secs_f64();
                        println!("{what}: {e}, {took:.1} s");
                        if e.failure().is_none() {
                            wrong.push(format!("{what}: no place: {e}"));
                        }
                        refused.push(what);
                    }
                }
            }
        }
        println!("by the rule {by_rule}: {made} meshed, {refused:?} refused");
    }
    assert!(wrong.is_empty(), "{wrong:#?}");
}

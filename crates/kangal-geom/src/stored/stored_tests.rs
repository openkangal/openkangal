// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies written and read back are the same to the last bit; bytes that
//! were changed never give a panic.

use super::bytes::checksum;
use super::*;
use crate::boolean::{subtract, unite};
use crate::brep::Solid;
use crate::curve::Curve;
use crate::geom::Frame;
use crate::primitive::{make_box, make_cone, make_cylinder, make_sphere, make_torus};
use crate::surface::{Cylinder, Surface};
use crate::sweep::SweepSurface;
use crate::testing::{spline_sphere, tube_solid, Lcg};
use crate::{check_solid, tess};
use glam::DVec3;
use std::sync::Arc;

fn at(x: f64, y: f64, z: f64, axis: DVec3) -> Frame {
    Frame::new(DVec3::new(x, y, z), axis, DVec3::new(0.3, 0.5, 0.8)).unwrap()
}

/// A valve body: a block with a boss, a bore along it, a smaller one across
/// it (their crossing is no conic), a countersink and a ball seat.
fn valve_body() -> Vec<Solid> {
    let block = make_box(&at(0.0, 0.0, 0.0, DVec3::Z), 60.0, 40.0, 30.0).unwrap();
    let mid = tess::tessellate(&block).bounds().unwrap();
    let c = (mid.0 + mid.1) * 0.5;
    let tool = |axis: DVec3, r: f64| {
        let f = Frame::new(c - axis * 80.0, axis, axis.any_orthogonal_vector()).unwrap();
        make_cylinder(&f, r, 160.0).unwrap()
    };
    let boss = make_cylinder(&at(c.x, c.y, c.z, DVec3::Z), 12.0, 30.0).unwrap();
    let mut states = vec![block];
    let mut step = |f: &dyn Fn(&Solid) -> Solid| {
        let next = f(states.last().unwrap());
        check_solid(&next).unwrap();
        states.push(next);
    };
    step(&|s| unite(s, &boss).unwrap().solid().unwrap().clone());
    step(&|s| {
        subtract(s, &tool(DVec3::X, 8.0))
            .unwrap()
            .solid()
            .unwrap()
            .clone()
    });
    step(&|s| {
        subtract(s, &tool(DVec3::new(0.0, 0.8, 0.6), 5.0))
            .unwrap()
            .solid()
            .unwrap()
            .clone()
    });
    step(&|s| {
        let ball = make_sphere(&at(c.x, c.y, c.z + 30.0, DVec3::Z), 9.0).unwrap();
        subtract(s, &ball).unwrap().solid().unwrap().clone()
    });
    states
}

fn stored(bodies: &[Solid]) -> Vec<u8> {
    let (mut pool, mut topology, mut w) = (Pool::default(), Writer::default(), Writer::default());
    topology.index(bodies.len());
    bodies
        .iter()
        .for_each(|b| solid::write(&mut topology, &mut pool, b));
    pool.write(&mut w);
    w.raw(&topology.finish().unwrap());
    w.finish().unwrap()
}

fn read(bytes: &[u8]) -> Result<Vec<Solid>, Damaged> {
    let mut r = Reader::new(bytes);
    let pool = PoolReader::read(&mut r)?;
    let bodies = r.list(1, |r| solid::read(r, &pool))?;
    r.end()?;
    Ok(bodies)
}

#[test]
fn the_states_of_a_part_come_back_to_the_last_bit() {
    let mut bodies = valve_body();
    assert!(
        bodies
            .iter()
            .flat_map(|b| &b.edges)
            .any(|e| matches!(e.curve, Curve::Intersection(_))),
        "two bores of unequal radius cross in a marched curve"
    );
    let f = at(1.0, 2.0, 3.0, DVec3::Y);
    bodies.push(make_cone(&f, 9.0, 4.0, 12.0).unwrap());
    bodies.push(make_torus(&f, 20.0, 6.0).unwrap());
    bodies.push(spline_sphere(7.0));
    bodies.push(tube_solid());
    bodies.push(bodies[2].clone().into_sheet());
    let mut apart = tube_solid();
    apart.edges.iter_mut().for_each(|e| e.gap = 4e-3);
    bodies.push(apart);
    let bytes = stored(&bodies);
    let back = read(&bytes).unwrap();
    assert_eq!(back, bodies);
    // `==` holds -0 for 0: the bytes do not.
    assert_eq!(stored(&back), bytes);
    // The same surface is there once, however many states have it.
    let one: usize = bodies
        .iter()
        .map(|b| stored(std::slice::from_ref(b)).len())
        .sum();
    assert!(bytes.len() * 10 < one * 9, "{} of {one}", bytes.len());
}

#[test]
fn a_swept_surface_comes_back_with_its_joints() {
    let n = 48;
    let ring = |k: usize, r: f64, z: f64| {
        let a = std::f64::consts::TAU * k as f64 / n as f64;
        DVec3::new(r * a.cos(), 0.7 * r * a.sin(), z + (2.0 * a).sin())
    };
    let sections: Vec<[DVec3; 3]> = (0..n)
        .map(|k| [ring(k, 20.0, 0.0), ring(k, 22.0, 0.5), ring(k, 22.0, 3.0)])
        .collect();
    let params: Vec<f64> = (0..=n).map(|k| 2.5 * k as f64).collect();
    let weights = vec![0.8; n];
    for joints in [vec![0], vec![0, 12, 30]] {
        let s = SweepSurface::interpolate_pieces(&params, &sections, &weights, &joints).unwrap();
        let mut pool = Pool::default();
        let s = Surface::Sweep(Arc::new(s));
        assert_eq!(pool.surface(&s), Some(0));
        assert_eq!(pool.surface(&s), Some(0), "written once");
        let mut w = Writer::default();
        pool.write(&mut w);
        let bytes = w.finish().unwrap();
        let back = PoolReader::read(&mut Reader::new(&bytes)).unwrap();
        assert_eq!(back.surfaces, [s.clone()]);
        let p = DVec3::new(15.0, 11.0, 2.0);
        assert_eq!(back.surfaces[0].project(p), s.project(p), "the same seeds");
    }
}

#[test]
fn the_display_mesh_comes_back_to_the_last_bit() {
    let body = valve_body().pop().unwrap();
    let m = tess::tessellate(&body);
    let mut w = Writer::default();
    mesh::write(&mut w, &m);
    let bytes = w.finish().unwrap();
    let (faces, edges) = (body.faces.len(), body.edges.len());
    let back = mesh::read(&mut Reader::new(&bytes), faces, edges).unwrap();
    assert_eq!(format!("{back:?}"), format!("{m:?}"));
    assert!(mesh::read(&mut Reader::new(&bytes), faces - 1, edges).is_err());
}

#[test]
fn a_number_that_is_not_finite_is_not_kept() {
    let mut b = valve_body().remove(0);
    b.vertices[0].x = f64::NAN;
    let (mut pool, mut w) = (Pool::default(), Writer::default());
    solid::write(&mut w, &mut pool, &b);
    assert!(w.finish().is_none());
}

/// The bytes of a pool of these records.
fn pool_of(surfaces: &[Writer], curves: &[Writer]) -> Result<PoolReader, Damaged> {
    let bytes = |records: &[Writer]| -> Vec<Vec<u8>> {
        let copy = |w: &Writer| w.clone().finish().unwrap();
        records.iter().map(copy).collect()
    };
    let mut w = Writer::default();
    for records in [bytes(surfaces), bytes(curves)] {
        w.records(records.iter().map(Vec::as_slice));
    }
    PoolReader::read(&mut Reader::new(&w.finish().unwrap()))
}

/// Numbers that are finite and still make no curve or surface: refused when
/// they are read, and not written.
#[test]
fn values_that_make_no_curve_or_surface_are_refused() {
    let record = |kind: u8, vectors: &[DVec3], numbers: &[f64]| {
        let mut w = Writer::default();
        w.u8(kind);
        vectors.iter().for_each(|v| w.vec3(*v));
        numbers.iter().for_each(|x| w.f64(*x));
        w
    };
    let (o, x, y, z) = (DVec3::ZERO, DVec3::X, DVec3::Y, DVec3::Z);
    let skew = DVec3::new(0.6, 0.8, 0.0);
    let surface = |w: Writer| pool_of(&[w], &[]).err().map(|d| d.0);
    let curve = |w: Writer| pool_of(&[], &[w]).err().map(|d| d.0);
    assert_eq!(surface(record(0, &[o, x, y], &[])), None);
    assert_eq!(surface(record(1, &[o, x, y, z], &[4.0])), None);
    assert_eq!(curve(record(0, &[o, x], &[])), None);
    assert_eq!(curve(record(1, &[o, x, y], &[4.0])), None);
    for (what, odd) in [
        ("skew plane", record(0, &[o, x, skew], &[])),
        ("left-handed frame", record(1, &[o, y, x, z], &[4.0])),
        ("negative radius", record(1, &[o, x, y, z], &[-4.0])),
        ("flat cone", record(2, &[o, x, y, z], &[4.0, 0.0])),
        ("empty sphere", record(3, &[o, x, y, z], &[0.0])),
        ("spindle torus", record(4, &[o, x, y, z], &[2.0, 5.0])),
    ] {
        assert!(surface(odd).is_some(), "{what}");
    }
    for (what, odd) in [
        ("long direction", record(0, &[o, 2.0 * x], &[])),
        ("skew circle", record(1, &[o, x, skew], &[4.0])),
        ("no radius", record(1, &[o, x, y], &[0.0])),
        ("flat ellipse", record(2, &[o, x, y], &[4.0, 0.0])),
    ] {
        assert!(curve(odd).is_some(), "{what}");
    }
    let mut pool = Pool::default();
    let odd = Surface::Cylinder(Cylinder {
        frame: Frame::WORLD,
        radius: -4.0,
    });
    assert_eq!(pool.surface(&odd), None);
    let mut block = valve_body().remove(0);
    let e = &mut block.edges[0];
    std::mem::swap(&mut e.t0, &mut e.t1);
    let mut w = Writer::default();
    solid::write(&mut w, &mut pool, &block);
    assert!(w.finish().is_none(), "an edge that runs backwards");
}

/// The places of an intersection curve rise from its start.
#[test]
fn an_intersection_curve_out_of_order_is_not_kept() {
    let body = valve_body().pop().unwrap();
    let marched = body.edges.iter().find_map(|e| match &e.curve {
        Curve::Intersection(m) => Some(m.as_ref().clone()),
        _ => None,
    });
    let mut m = marched.unwrap();
    let mut pool = Pool::default();
    // Kept until the end: the pool knows curves by their place in memory.
    let sound = Curve::Intersection(Arc::new(m.clone()));
    assert!(pool.curve(&sound).is_some());
    m.params.swap(1, 2);
    assert_eq!(pool.curve(&Curve::Intersection(Arc::new(m))), None);
    drop(sound);
}

/// Every length and index is held against what is there: changed bytes
/// give an error or another body, never a panic or a huge list.
#[test]
fn changed_bytes_never_panic() {
    let bytes = stored(&valve_body());
    let sum = checksum(&bytes);
    let mut random = Lcg(7);
    let mut refused = 0;
    for round in 0..1500 {
        let mut b = bytes.clone();
        // The topology, mostly indices and counts, is at the end: as many
        // changes there.
        let from = if round % 2 == 0 { b.len() * 4 / 5 } else { 0 };
        let k = random.range(from as f64, b.len() as f64) as usize;
        b[k] ^= 1 << (round % 8);
        assert_ne!(checksum(&b), sum);
        refused += usize::from(read(&b).is_err());
    }
    assert!(refused > 20, "{refused}");
    for cut in (0..bytes.len()).step_by(bytes.len() / 97) {
        assert!(read(&bytes[..cut]).is_err());
        assert_ne!(checksum(&bytes[..cut]), sum);
    }
}

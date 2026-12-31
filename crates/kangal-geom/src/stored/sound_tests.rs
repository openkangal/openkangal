// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies the program makes are sound; what no operation makes is not.

use super::*;
use crate::boolean::subtract;
use crate::brep::CoEdge;
use crate::geom::Frame;
use crate::primitive::{make_box, make_cone, make_cylinder, make_sphere, make_torus};
use crate::tess;
use crate::testing::{spline_sphere, tube_solid};

fn plate() -> Solid {
    make_box(&Frame::WORLD, 60.0, 40.0, 8.0).unwrap()
}

/// A plate with a bore through it.
fn bored() -> Solid {
    let at = Frame::new(DVec3::new(5.0, 5.0, -10.0), DVec3::Z, DVec3::X).unwrap();
    let tool = make_cylinder(&at, 4.0, 40.0).unwrap();
    subtract(&plate(), &tool).unwrap().solid().unwrap().clone()
}

#[test]
fn what_the_program_makes_is_sound() {
    let f = Frame::WORLD;
    let mut all = vec![
        plate(),
        bored(),
        make_cylinder(&f, 4.0, 20.0).unwrap(),
        make_cone(&f, 9.0, 4.0, 12.0).unwrap(),
        make_cone(&f, 9.0, 0.0, 12.0).unwrap(),
        make_sphere(&f, 9.0).unwrap(),
        make_torus(&f, 20.0, 6.0).unwrap(),
        spline_sphere(7.0),
        tube_solid(),
    ];
    all.push(bored().into_sheet());
    for s in &all {
        assert_eq!(body(s), Ok(()), "{} faces", s.faces.len());
        assert!(is_mesh_of(&tess::tessellate(s), s), "{}", s.faces.len());
    }
    // An open sheet, and the empty body beside a texture.
    let mut open = plate().into_sheet();
    open.faces.pop();
    open.shells[0].faces.pop();
    assert_eq!(body(&open), Ok(()));
    assert_eq!(body(&Solid::default()), Ok(()));
}

#[test]
fn what_no_operation_makes_is_refused() {
    let changes: [(&str, fn(&mut Solid)); 11] = [
        ("a face is missing", |s| {
            s.faces.pop();
            s.shells[0].faces.pop();
        }),
        ("a face has no boundary", |s| s.faces[0].loops.clear()),
        ("a boundary is empty", |s| s.faces[0].loops[0].clear()),
        ("a boundary is open", |s| {
            s.faces[0].loops[0].pop();
        }),
        ("a face is turned over", |s| s.faces[0].invert()),
        ("an edge is used twice", |s| {
            let first: CoEdge = s.faces[0].loops[0][0];
            s.faces[1].loops[0][0] = first;
        }),
        ("a face is in no shell", |s| {
            s.shells[0].faces.pop();
        }),
        ("a face is there twice", |s| s.shells[0].faces.push(0)),
        ("a shell is in no lump", |s| s.lumps[0].shells.clear()),
        ("a vertex is elsewhere", |s| s.vertices[0].x += 1.0),
        ("an edge is too long", |s| s.edges[0].t1 += 1e12),
    ];
    for (what, change) in changes {
        let mut s = plate();
        change(&mut s);
        assert!(body(&s).is_err(), "{what}");
    }
    // Round a circle more often than once: sampling it would not end.
    let mut s = make_cylinder(&Frame::WORLD, 4.0, 20.0).unwrap();
    let round = s.edges.iter_mut().find(|e| e.is_closed()).unwrap();
    round.t1 = round.t0 + 1e9 * std::f64::consts::TAU;
    assert!(body(&s).is_err());
}

#[test]
fn a_mesh_of_another_body_is_known() {
    let s = bored();
    let own = tess::tessellate(&s);
    let shifted = |by: DVec3| {
        let mut m = own.clone();
        m.tris.iter_mut().for_each(|t| t.p = t.p.map(|p| p + by));
        m.edges.iter_mut().for_each(|e| *e = e.map(|p| p + by));
        m
    };
    assert!(is_mesh_of(&shifted(DVec3::ZERO), &s));
    assert!(!is_mesh_of(&shifted(DVec3::new(0.0, 0.0, 3.0)), &s));
    let mut holed = own.clone();
    holed.tris.retain(|t| t.face != 2);
    assert!(!is_mesh_of(&holed, &s), "a face is not drawn");
    let mut bare = own.clone();
    bare.edges.clear();
    bare.edge_of.clear();
    assert!(!is_mesh_of(&bare, &s), "no edge is drawn");
    assert!(!is_mesh_of(&Mesh::default(), &s));
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Free-form faces told apart by their triangles: faces that cross are never
//! called apart, faces that pass each other are.

use super::apart::{apart, costly, Cover};
use super::chart::FaceChart;
use super::deep::deep_defects;
use crate::brep::Solid;
use crate::bspline::tests_surf::sample_block;
use crate::check::Defect;
use crate::geom::Plane;
use crate::prism::prism;
use crate::profile::{find_loops, regions, Curve2};
use crate::surface::Surface;
use crate::tess::face_triangles;
use crate::uv::edge_samples;
use glam::DVec2;

/// A round post inside the outline of the sample block, from `z0` to `z1`.
fn post(z0: f64, z1: f64) -> Solid {
    let circle = Curve2::Circle {
        center: DVec2::new(10.0, 8.0),
        radius: 3.0,
    };
    let profile = regions(&find_loops(&[circle], 1e-6));
    prism(&Plane::XY, &profile, z0, z1).0
}

/// Is the free-form top of the sample block apart from every face of `s`?
fn top_apart_from(s: &Solid) -> bool {
    let block = sample_block();
    let chart = |s: &Solid, f: usize| FaceChart::new(&s.vertices, &s.edges, &s.faces[f]).unwrap();
    let tris = |s: &Solid| face_triangles(s, &edge_samples(s, 32), 32);
    let top = (0..block.faces.len())
        .find(|&f| matches!(block.faces[f].surface, Surface::Bspline(_)))
        .unwrap();
    let (tb, ts) = (tris(&block), tris(s));
    let ct = chart(&block, top);
    let top_cover = Cover::new(&ct, tb[top].as_ref().unwrap());
    (0..s.faces.len()).all(|f| {
        assert!(costly(&block.faces[top].surface, &s.faces[f].surface));
        let c = chart(s, f);
        apart(&top_cover, &Cover::new(&c, ts[f].as_ref().unwrap()))
    })
}

#[test]
fn a_post_through_the_top_is_not_apart_from_it() {
    assert!(!top_apart_from(&post(2.0, 20.0)));
    // Only just through: the top reaches up to about 9 over the post.
    assert!(!top_apart_from(&post(8.4, 20.0)));
}

#[test]
fn posts_above_and_below_the_top_are_apart_from_it() {
    assert!(top_apart_from(&post(12.0, 20.0)));
    assert!(top_apart_from(&post(1.0, 4.0)));
}

/// The block and the post put into one shell: the deep check must still
/// report the crossing faces.
#[test]
fn the_deep_check_reports_a_shell_that_crosses_its_free_form_face() {
    let crossing = |post: &Solid| {
        let mut s = sample_block();
        let (v, e) = (s.vertices.len(), s.edges.len());
        s.vertices.extend(post.vertices.iter().copied());
        for edge in &post.edges {
            let mut edge = edge.clone();
            edge.start += v;
            edge.end += v;
            s.edges.push(edge);
        }
        for face in &post.faces {
            let mut face = face.clone();
            for ce in face.loops.iter_mut().flatten() {
                ce.edge += e;
            }
            s.faces.push(face);
            let f = s.faces.len() - 1;
            s.shells[0].faces.push(f);
        }
        deep_defects(&s)
            .iter()
            .any(|d| matches!(d, Defect::FacesCross { .. }))
    };
    assert!(crossing(&post(2.0, 20.0)));
    assert!(!crossing(&post(12.0, 20.0)));
}

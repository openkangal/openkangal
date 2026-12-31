// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two cubes of 10 mm beside each other along X, stretched alike but of
//! materials of 1000 and 3000 MPa: 10 MPa in the first, 30 in the second.

use super::*;
use crate::analysis::{Beyond, CutAt, Picture, Shown};
use crate::analysis_fields::Fields;
use crate::picture::{draw, Ground, Scene};
use kangal_analysis::{Hold, MeshSpec, Restraint, StaticCase, Watch};
use kangal_kernel::geom::Frame;
use kangal_kernel::primitive::make_box;

const STRAIN: f64 = 0.01;

fn cube(number: usize) -> (Fields, Inside) {
    let corner = DVec3::X * (10 * number) as f64;
    let solid = make_box(
        &Frame::new(corner, DVec3::Z, DVec3::X).unwrap(),
        10.0,
        10.0,
        10.0,
    );
    let solid = solid.unwrap();
    let mut stage = |_| true;
    let mut watch = Watch {
        stage: &mut stage,
        stopped: || false,
    };
    let mesh = MeshSpec::of_size(6.0);
    let meshed = kangal_analysis::mesh(&solid, &mesh, &mut watch).unwrap();
    let mut material = crate::material::builtin("Steel").unwrap();
    material.young_modulus = [1000.0, 3000.0][number];
    material.poisson_ratio = 0.0;
    let inside = Inside::new(Arc::new(meshed), &material, 0.0);
    let case = StaticCase {
        solid: &solid,
        material: inside.elastic,
        mesh,
        restraints: vec![Restraint {
            faces: vec![0],
            hold: Hold::Clamp,
            narrow: Vec::new(),
        }],
        loads: Vec::new(),
    };
    let found = kangal_analysis::compute_on(&inside.meshed, &case, &mut watch).unwrap();
    (Fields::of_static(found, true), inside)
}

fn cubes() -> Solved {
    let (mut all, mut parts) = (Fields::default(), Vec::new());
    let (mut skin, mut step) = (Skin::default(), Step::default());
    for number in 0..2 {
        let (own, inside) = cube(number);
        let first = [skin.nodes.len(), skin.triangles.len()];
        let stress = inside.elastic.young * STRAIN;
        for p in &own.skin.nodes {
            step.displacement.push(DVec3::X * p.x * STRAIN);
            step.stress.push([stress, 0.0, 0.0, 0.0, 0.0, 0.0]);
            step.von_mises.push(stress);
        }
        skin.nodes.extend(&own.skin.nodes);
        let moved = own.skin.triangles.iter();
        let moved = moved.map(|t| t.map(|n| n + first[0] as u32));
        skin.triangles.extend(moved);
        skin.parabolic = true;
        parts.push(Part {
            body: Some(number as u64),
            name: format!("Cube {number}"),
            nodes: [first[0], skin.nodes.len()],
            skin: [first[1], skin.triangles.len()],
            solid: None,
            yields: 0.0,
            inside: Some(inside),
        });
    }
    all.skin = Arc::new(skin);
    all.steps = vec![step];
    Solved {
        fields: Arc::new(all),
        parts,
        ..Solved::default()
    }
}

fn drawn(solved: &Solved, picture: &Picture) -> Scene {
    draw(
        solved,
        picture,
        None,
        &crate::test_words::words(),
        Ground::Light,
    )
    .unwrap()
}

/// The area on the plane `y`, and how many colours it has.
fn on_plane(scene: &Scene, y: f64) -> (f64, usize) {
    let mut colours = std::collections::BTreeSet::new();
    let mut area = 0.0;
    for ([a, b, c], own) in scene.shaded(0.0) {
        if [a, b, c].iter().all(|p| (p.y - y).abs() < 1e-9) {
            area += (b - a).cross(c - a).length() / 2.0;
            colours.extend(own);
        }
    }
    (area, colours.len())
}

fn cut_through_the_middle() -> Picture {
    Picture {
        cut: Some(CutAt {
            axis: 1,
            at: 5.0,
            far: false,
            normal: None,
        }),
        ..Picture::default()
    }
}

#[test]
fn a_cut_shows_the_inside_of_every_body_and_mixes_no_values() {
    let solved = cubes();
    let mut picture = cut_through_the_middle();
    let scene = drawn(&solved, &picture);
    assert!(scene.notes.is_empty(), "{:?}", scene.notes);
    let (area, colours) = on_plane(&scene, 5.0);
    assert!((area - 200.0).abs() < 1e-6, "{area}");
    assert_eq!(colours, 2);

    // One body alone.
    picture.bodies = vec![1];
    let alone = drawn(&solved, &picture);
    let (area, colours) = on_plane(&alone, 5.0);
    assert!((area - 100.0).abs() < 1e-6, "{area}");
    assert_eq!(colours, 1);
}

#[test]
fn a_limit_is_closed_inside_each_body() {
    // The displacement grows from 0 to 0.2 along X.
    let beyond = Picture {
        shown: Shown::Along(0),
        beyond: Some(Beyond {
            value: 0.05,
            above: true,
        }),
        ..Picture::default()
    };
    let scene = drawn(&cubes(), &beyond);
    assert!(scene.notes.is_empty(), "{:?}", scene.notes);
    let closing = |([a, b, c], _): &crate::command::Shaded| {
        let on = [a, b, c].iter().all(|p| (p.x - 5.0).abs() < 1e-6);
        f64::from(u8::from(on)) * (*b - *a).cross(*c - *a).length() / 2.0
    };
    let area: f64 = scene.shaded(0.0).iter().map(closing).sum();
    assert!((area - 100.0).abs() < 1e-6, "{area}");
}

#[test]
fn the_stress_of_an_element_is_that_of_its_own_material() {
    let solved = cubes();
    let all = solved.corner_stress(&solved.fields.steps[0]).unwrap();
    for (number, part) in solved.parts.iter().enumerate() {
        for corners in &all[part.skin[0]..part.skin[1]] {
            for stress in corners {
                assert!(
                    (stress[0] - [10.0, 30.0][number]).abs() < 1e-6,
                    "{stress:?}"
                );
            }
        }
    }
}

#[test]
fn without_the_mesh_of_one_body_the_surface_is_shown_and_that_is_said() {
    let mut solved = cubes();
    solved.parts[1].inside = None;
    let mut picture = cut_through_the_middle();
    assert_eq!(drawn(&solved, &picture).notes, ["ana_note_no_section"]);
    // The other alone needs only its own.
    picture.bodies = vec![0];
    assert!(drawn(&solved, &picture).notes.is_empty());
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sections, probes and sums on meshes of bricks, wedges and pyramids
//! (docs/design/result-tools.md).

mod common;

use common::*;
use glam::DVec3;
use kangal_field::generate::{box_mixed, linspace, Cell};
use kangal_field::FieldKind;
use kangal_post::*;

/// A block 4 x 2 x 2 with all shapes, its inside pushed out of place.
fn mixed(parabolic: bool) -> Model {
    let kinds = [Cell::Brick, Cell::Wedges, Cell::Joint, Cell::Tets];
    let half = linspace(0.0, 2.0, 2);
    let mut mesh = box_mixed(&linspace(0.0, 4.0, 4), &half, &half, |[i, _, _]| kinds[i]);
    if parabolic {
        mesh = mesh.to_parabolic();
    }
    mesh.map_nodes(|[x, y, z]| {
        let bow = x * (4.0 - x) * y * (2.0 - y) * z * (2.0 - z) / 4.0;
        [x + 0.12 * bow, y - 0.1 * bow, z + 0.08 * bow]
    });
    model(mesh)
}

fn even(p: DVec3) -> f64 {
    3.0 + 2.0 * p.x - p.y + 0.5 * p.z
}

#[test]
fn a_probe_reads_every_shape() {
    for parabolic in [false, true] {
        let model = mixed(parabolic);
        let field = scalar(&model, even);
        for i in 0..300u32 {
            let part = |k: u32, n: u32| f64::from(i * k % n) / f64::from(n - 1);
            let p = DVec3::new(4.0 * part(37, 101), 2.0 * part(53, 97), 2.0 * part(71, 89));
            let probe = probe(&model, &field, p, 1e-9).unwrap();
            close(probe.components[0], even(p), 1e-7);
        }
    }
}

/// The skin and the cut face close: they hold the volume behind the plane, and
/// the cut face has the area of the rectangle.
#[test]
fn a_cut_through_every_shape_closes() {
    for parabolic in [false, true] {
        let model = mixed(parabolic);
        for x in [0.5, 1.0, 1.7, 2.5, 3.3] {
            let plane = Plane::new(DVec3::new(x, 0.0, 0.0), DVec3::X).unwrap();
            let cut = cut_away(&model, plane);
            let (skin, cap) = (cut.skin.plain(), cut.cap.plain());
            close(volume(&[&skin, &cap]), 4.0 * x, 1e-9);
            close(area(&cap), 4.0, 1e-9);
        }
    }
}

/// A plane along the face between two layers of elements, and along the skin.
#[test]
fn a_plane_along_faces_gives_them_once() {
    let half = linspace(0.0, 2.0, 2);
    let bricks = model(box_mixed(&half, &half, &half, |_| Cell::Brick));
    for x in [0.0, 1.0] {
        let plane = Plane::new(DVec3::new(x, 0.0, 0.0), DVec3::X).unwrap();
        close(Section::new(&bricks, plane).sheet().area(), 4.0, 1e-12);
    }
}

/// An even flow through one end is that times its area, whatever its faces.
#[test]
fn a_flow_through_faces_with_four_sides() {
    for parabolic in [false, true] {
        let model = mixed(parabolic);
        let flow = vector(&model, |p| DVec3::new(1.0 + p.y, 5.0, -2.0));
        for (x, sign) in [(0.0, -1.0), (4.0, 1.0)] {
            let corners = |e: u32, f: u8| {
                let nodes = model.element(e);
                let ty = kangal_field::ElementType::ALL
                    .into_iter()
                    .find(|t| t.node_count() == nodes.len())
                    .unwrap();
                ty.faces()[f as usize].iter().map(|i| nodes[*i])
            };
            let on = |(e, f): &(u32, u8)| corners(*e, *f).all(|n| model.node(n).x == x);
            let faces: Vec<(u32, u8)> = model.outer_faces().iter().copied().filter(on).collect();
            close(
                flux(&model, Region::Faces(&faces), &flow).unwrap(),
                8.0 * sign,
                1e-12,
            );
        }
    }
}

/// Values per element, averaged to the nodes: an even one stays.
#[test]
fn an_even_value_per_element_stays_even() {
    let model = mixed(false);
    let data = vec![7.0; model.element_count()];
    let field = ResultField::new(
        &model,
        info("share"),
        Location::Element,
        FieldKind::Scalar,
        data,
    );
    let smooth = average_to_nodes(&model, &field.unwrap()).unwrap();
    assert!(smooth.data().iter().all(|v| (v - 7.0).abs() < 1e-14));
}

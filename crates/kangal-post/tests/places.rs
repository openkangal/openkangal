// SPDX-License-Identifier: AGPL-3.0-or-later
//! Finding elements, probes and paths against fields known exactly.

mod common;

use common::*;
use glam::DVec3;
use kangal_field::{generate::box_tet4, FieldKind};
use kangal_post::*;

fn linear(p: DVec3) -> f64 {
    3.0 + 2.0 * p.x - p.y + 0.5 * p.z
}

fn quadratic(p: DVec3) -> f64 {
    linear(p) + p.x * p.x - 2.0 * p.x * p.y + 0.7 * p.z * p.z + p.y * p.z
}

/// Points of the slanted block, given in its straight coordinates.
fn inside_block() -> impl Iterator<Item = DVec3> {
    (0..300u32).map(|i| {
        let part = |k: u32, n: u32| f64::from(i * k % n) / f64::from(n - 1);
        let (x, y, z) = (4.0 * part(37, 101), 2.0 * part(53, 97), 3.0 * part(71, 89));
        DVec3::new(x + 0.3 * y, y + 0.2 * z, z)
    })
}

#[test]
fn probes_reproduce_linear_and_quadratic_fields() {
    for (parabolic, exact) in [
        (false, linear as fn(DVec3) -> f64),
        (true, linear),
        (true, quadratic),
    ] {
        let model = slanted_block(parabolic);
        let field = scalar(&model, exact);
        for p in inside_block() {
            // Many of the points lie on the skin, where rounding decides.
            let probe = probe(&model, &field, p, 1e-9).unwrap();
            close(probe.components[0], exact(p), 1e-7);
            assert!(model
                .element(probe.place.element)
                .contains(&probe.nearest_node));
        }
    }
}

#[test]
fn curved_elements_are_searched_in_their_true_shape() {
    let model = quarter_tube();
    // The position is itself a field the elements hold exactly.
    let place = vector(&model, |p| p);
    for element in 0..model.element_count() as u32 {
        for natural in [DVec3::new(0.2, 0.3, 0.1), DVec3::new(0.01, 0.01, 0.97)] {
            let p = model.position(element, natural);
            let found = model.locate(p, 0.0).unwrap();
            assert_eq!(found.element, element);
            let read = place.value(&model, &found).unwrap();
            assert!(DVec3::new(read[0], read[1], read[2]).distance(p) < 1e-10);
        }
    }
}

#[test]
fn points_near_the_skin_are_taken_to_it() {
    let model = quarter_tube();
    let (sin, cos) = 0.4f64.sin_cos();
    let off = DVec3::new(2.5 * cos, 2.5 * sin, 0.4);
    assert!(model.locate(off, 0.1).is_none());
    let place = model.locate(off, 1.0).unwrap();
    close(place.distance, 0.5, 1e-3);
    // The nearest point lies straight below, on the curved face.
    let foot = DVec3::new(2.0 * cos, 2.0 * sin, 0.4);
    assert!(place.point.distance(foot) < 5e-3);
    let again = model.position(place.element, place.natural);
    assert!(again.distance(place.point) < 1e-12);

    let field = scalar(&model, |p| p.z);
    assert_eq!(
        probe(&model, &field, off, 0.0),
        Err(PostError::Outside { point: off.into() })
    );
}

#[test]
fn a_path_gives_values_over_its_length_and_gaps_outside() {
    let model = slanted_block(true);
    let field = scalar(&model, quadratic);
    let corners = [
        DVec3::new(0.5, 0.5, 0.5),
        DVec3::new(2.5, 0.5, 0.5),
        DVec3::new(2.5, 1.5, 0.5),
    ];
    let path = Path::polyline(&model, &corners, 7, 0.0).unwrap();
    let lengths: Vec<f64> = path.points.iter().map(|p| p.length).collect();
    assert_eq!(lengths, [0.0, 0.5, 1.0, 1.5, 2.0, 2.5, 3.0]);
    let values = path.values(&model, &field, Quantity::Component(0)).unwrap();
    for (p, value) in path.points.iter().zip(values) {
        close(value.unwrap(), quadratic(p.point), 1e-9);
    }
    // Corners between the even points are kept.
    let uneven = Path::polyline(&model, &corners, 5, 0.0).unwrap();
    assert_eq!(uneven.points.len(), 6);
    assert_eq!(uneven.points[3].point, corners[1]);

    // Through the bore of the tube: in, out and in again.
    let tube = quarter_tube();
    let line = Path::line(
        &tube,
        DVec3::new(1.2, 0.05, 0.5),
        DVec3::new(0.05, 1.2, 0.5),
        29,
        0.0,
    )
    .unwrap();
    let height = scalar(&tube, |p| p.z);
    let values = line.values(&tube, &height, Quantity::Component(0)).unwrap();
    assert!(values.iter().any(Option::is_none));
    for (p, value) in line.points.iter().zip(values) {
        let radius = p.point.truncate().length();
        if (radius - 1.0).abs() > 0.01 {
            assert_eq!(value.is_some(), radius > 1.0, "radius {radius}");
        }
    }
    let text = serde_json::to_string(&line).unwrap();
    assert_eq!(serde_json::from_str::<Path>(&text).unwrap(), line);
}

#[test]
fn fields_per_element_and_per_element_node() {
    let model = slanted_block(false);
    let count = model.element_count();
    let numbers: Vec<f64> = (0..count).map(|e| e as f64).collect();
    let constant = ResultField::new(
        &model,
        info("number"),
        Location::Element,
        FieldKind::Scalar,
        numbers,
    )
    .unwrap();
    // Element e has e + x at its nodes: a jump of one between neighbours.
    let jumping = (0..count as u32)
        .flat_map(|e| {
            let nodes = model.element(e);
            nodes
                .iter()
                .map(|&n| f64::from(e) + model.node(n).x)
                .collect::<Vec<_>>()
        })
        .collect();
    let jumping = ResultField::new(
        &model,
        info("jumping"),
        Location::ElementNode,
        FieldKind::Scalar,
        jumping,
    )
    .unwrap();
    for e in 0..count as u32 {
        let p = model.centre(e);
        let place = model.locate(p, 0.0).unwrap();
        assert_eq!(constant.value(&model, &place).unwrap(), [f64::from(e)]);
        close(
            jumping.value(&model, &place).unwrap()[0],
            f64::from(e) + p.x,
            1e-10,
        );
    }
    // Every triangle keeps its own points where values jump.
    let faces = model.outer_faces().to_vec();
    let sheet = Sheet::of_faces(&model, &faces).unwrap();
    let patch = sheet
        .paint(&model, &constant, Quantity::Component(0))
        .unwrap();
    for (t, e) in patch.triangles.iter().zip(&patch.elements) {
        assert!(t.iter().all(|&i| patch.values[i as usize] == f64::from(*e)));
    }

    let same = ResultField::new(
        &model,
        info("same"),
        Location::Element,
        FieldKind::Scalar,
        vec![7.0; count],
    )
    .unwrap();
    let averaged = average_to_nodes(&model, &same).unwrap();
    assert_eq!(averaged.location(), Location::Node);
    assert!(averaged.data().iter().all(|v| (v - 7.0).abs() < 1e-12));
}

#[test]
fn refusals_are_named() {
    use kangal_field::{ElementBlock, ElementType, Mesh};
    use std::sync::Arc;

    // A brick is read like any other shape, but not with a node that is missing, not cut off
    // in its last element, and not with a node nowhere.
    let brick = |nodes: Vec<[f64; 3]>, conn: Vec<u32>| Mesh {
        nodes,
        blocks: vec![ElementBlock {
            ty: ElementType::Hex8,
            conn,
        }],
        ..Mesh::default()
    };
    let corner = |k: u32| [k & 1, k >> 1 & 1, k >> 2].map(f64::from);
    let corners: Vec<[f64; 3]> = [0, 1, 3, 2, 4, 5, 7, 6].map(corner).to_vec();
    let whole: Vec<u32> = (0..8).collect();
    assert!(Model::new(Arc::new(brick(corners.clone(), whole.clone()))).is_ok());
    let mut nowhere = corners.clone();
    nowhere[3][1] = f64::NAN;
    for bad in [
        brick(corners[..7].to_vec(), whole.clone()),
        brick(corners, (0..7).collect()),
        brick(nowhere, whole),
    ] {
        assert!(matches!(Model::new(Arc::new(bad)), Err(PostError::Mesh(_))));
    }
    assert!(matches!(
        Model::new(Arc::new(Mesh::default())),
        Err(PostError::Mesh(_))
    ));

    let model = slanted_block(false);
    let nodes = model.node_count();
    let new = |data| ResultField::new(&model, info("t"), Location::Node, FieldKind::Scalar, data);
    assert!(matches!(
        new(vec![0.0; nodes + 1]),
        Err(PostError::FieldSize { .. })
    ));
    assert!(matches!(
        new(vec![f64::NAN; nodes]),
        Err(PostError::NotFinite { .. })
    ));
    assert!(matches!(
        ResultField::from_mesh(&model, info("missing")),
        Err(PostError::UnknownField(_))
    ));
    let heat = new(vec![1.0; nodes]).unwrap();
    for quantity in [
        Quantity::VonMises,
        Quantity::Magnitude,
        Quantity::Component(1),
        Quantity::Principal(0),
    ] {
        assert!(Measure::from(quantity).values(&model, &heat).is_err());
    }
    // A field of another mesh.
    let other = slanted_block(true);
    assert!(probe(&other, &heat, DVec3::ONE, 0.0).is_err());

    // Von Mises of a strain would be a wrong number.
    let strain = ResultField::new(
        &model,
        FieldInfo {
            shear: Shear::Engineering,
            ..info("strain")
        },
        Location::Node,
        FieldKind::Tensor,
        vec![1e-3; 6 * nodes],
    )
    .unwrap();
    assert!(Measure::from(Quantity::VonMises)
        .values(&model, &strain)
        .is_err());
    assert!(Measure::from(Quantity::Principal(0))
        .values(&model, &strain)
        .is_ok());
}

/// A place, path, sheet or section kept from a larger mesh.
#[test]
fn places_of_another_mesh_are_refused() {
    let large = slanted_block(false);
    let small = model(box_tet4(&[0.0, 1.0], &[0.0, 1.0], &[0.0, 1.0]));
    let field = |model: &Model| {
        let data = vec![1.0; model.node_count()];
        ResultField::new(model, info("t"), Location::Node, FieldKind::Scalar, data).unwrap()
    };
    let heat = field(&small);
    let [start, end] = [DVec3::new(0.2, 0.1, 0.1), DVec3::new(3.9, 1.9, 2.9)];
    let place = large.locate(end, 1.0).unwrap();
    assert!(place.element as usize >= small.element_count());
    assert!(heat.value(&small, &place).is_err());
    let read = Measure::from(Quantity::Component(0));
    assert!(read.value(&small, &heat, &place).is_err());
    let path = Path::line(&large, start, end, 5, 1.0).unwrap();
    assert!(path.values(&small, &heat, Quantity::Component(0)).is_err());
    let plane = Plane::new(DVec3::new(0.0, 0.0, 1.5), DVec3::Z).unwrap();
    let section = Section::new(&large, plane);
    assert!(section
        .sheet()
        .paint(&small, &heat, Quantity::Component(0))
        .is_err());
    let sum = integral(
        &small,
        Region::Section(&section),
        &heat,
        Quantity::Component(0),
    );
    assert!(sum.is_err());
    assert!(Path::line(&large, start, end, usize::MAX, 1.0).is_err());
}

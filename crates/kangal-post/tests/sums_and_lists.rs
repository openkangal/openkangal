// SPDX-License-Identifier: AGPL-3.0-or-later
//! Sums, linearised stress, extremes, axis systems and several results,
//! against a cantilever by beam theory and a tube.

mod common;

use common::*;
use glam::DVec3;
use kangal_post::*;

fn close_vectors(a: DVec3, b: DVec3, tolerance: f64) {
    assert!(a.distance(b) <= tolerance, "{a} is not {b}");
}

#[test]
fn every_section_of_the_beam_carries_the_end_force() {
    let beam = beam();
    let end = DVec3::new(LENGTH, 0.0, 0.5 * WIDTH);
    let force = DVec3::new(0.0, V, 0.0);
    // Square, on element faces, oblique, and along the clamped end.
    for (x, normal) in [
        (33.0, DVec3::X),
        (40.0, DVec3::X),
        (50.0, DVec3::new(1.0, 0.6, -0.3)),
        (0.0, DVec3::X),
    ] {
        let middle = DVec3::new(x, 0.0, 0.5 * WIDTH);
        let section = Section::new(&beam.model, Plane::new(middle, normal).unwrap());
        let sum = resultant(&beam.model, Region::Section(&section), &beam.stress, middle).unwrap();
        close_vectors(sum.force, force, 1e-6 * V);
        close_vectors(sum.moment, (end - middle).cross(force), 1e-6 * V * LENGTH);
    }
}

#[test]
fn face_sums_balance() {
    let beam = beam();
    let model = &beam.model;
    let clamp = faces_where(model, |p| p.x == 0.0);
    let sum = resultant(model, Region::Faces(&clamp), &beam.stress, DVec3::ZERO).unwrap();
    // The clamp pushes back.
    close(sum.force.y, -V, 1e-9 * V);
    close(sum.moment.z, -V * LENGTH, 1e-9 * V * LENGTH);
    let all = model.outer_faces().to_vec();
    let sum = resultant(model, Region::Faces(&all), &beam.stress, DVec3::ZERO).unwrap();
    close_vectors(sum.force, DVec3::ZERO, 1e-9 * V);
    close_vectors(sum.moment, DVec3::ZERO, 1e-9 * V * LENGTH);

    // Mean shear stress over the end is V / A; a face named twice counts once.
    let mut end = faces_where(model, |p| p.x == LENGTH);
    end.extend(end.clone());
    let shear = integral(
        model,
        Region::Faces(&end),
        &beam.stress,
        Quantity::Component(5),
    )
    .unwrap();
    close(shear.area, 2.0 * HALF * WIDTH, 1e-10);
    close(shear.integral, V, 1e-9 * V);
    close(shear.average, V / (2.0 * HALF * WIDTH), 1e-10);

    assert!(resultant(model, Region::Faces(&[]), &beam.stress, DVec3::ZERO).is_err());
    assert!(integral(
        model,
        Region::Faces(&[(9_999_999, 0)]),
        &beam.stress,
        Quantity::Mean
    )
    .is_err());
}

#[test]
fn flow_through_a_tube_is_the_same_at_every_radius() {
    let model = quarter_tube();
    // Heat flux of a line source: 1/r outward, a quarter turn, height 1.
    let heat = vector(&model, |p| {
        let arm = DVec3::new(p.x, p.y, 0.0);
        arm / arm.length_squared()
    });
    let quarter = std::f64::consts::FRAC_PI_2;
    for (radius, sign) in [(1.0, -1.0), (2.0, 1.0)] {
        let faces = faces_where(&model, |p| (p.truncate().length() - radius).abs() < 1e-9);
        let flow = flux(&model, Region::Faces(&faces), &heat).unwrap();
        close(flow, sign * quarter, 1e-3);
        let area = integral(&model, Region::Faces(&faces), &heat, Quantity::Magnitude).unwrap();
        close(area.area, quarter * radius, 1e-3);
        close(area.average, 1.0 / radius, 1e-3);
    }
}

#[test]
fn forces_at_nodes_add_up() {
    let beam = beam();
    let reaction = vector(&beam.model, |p| {
        if p.x == 0.0 {
            DVec3::new(p.y, -1.0, 0.0)
        } else {
            DVec3::ZERO
        }
    });
    let nodes: Vec<u32> = (0..beam.model.node_count() as u32)
        .filter(|&n| beam.model.node(n).x == 0.0)
        .collect();
    let twice = [nodes.clone(), nodes.clone()].concat();
    let sum = nodal_resultant(&beam.model, &reaction, &twice, DVec3::ZERO).unwrap();
    close(sum.force.x, 0.0, 1e-9);
    close(sum.force.y, -(nodes.len() as f64), 1e-9);
    let squares: f64 = nodes.iter().map(|&n| beam.model.node(n).y.powi(2)).sum();
    close(sum.moment.z, -squares, 1e-9);
    assert!(nodal_resultant(&beam.model, &reaction, &[], DVec3::ZERO).is_err());
}

#[test]
fn bending_and_shear_are_split_along_the_height() {
    let beam = beam();
    let (x, z) = (20.0, 3.0);
    let bottom = DVec3::new(x, -HALF, z);
    let top = DVec3::new(x, HALF, z);
    let parts = linearise(&beam.model, &beam.stress, bottom, top, None, 1e-9).unwrap();
    close(parts.thickness, 2.0 * HALF, 1e-12);
    let bending = V * (LENGTH - x) * HALF / INERTIA;
    close(parts.membrane[0], 0.0, 1e-8);
    close(parts.bending[0], bending, 1e-8);
    close(parts.peak[0][0], 0.0, 1e-8);
    close(parts.total[1][0], -bending, 1e-8);
    // The parabola of the shear: its mean, no bending, the rest is peak.
    let mean = V / (2.0 * HALF * WIDTH);
    close(parts.membrane[5], mean, 1e-8);
    close(parts.bending[5], 0.0, 1e-8);
    close(parts.peak[0][5], -mean, 1e-8);
    let equivalent = parts.von_mises.unwrap();
    close(equivalent.membrane, 3f64.sqrt() * mean, 1e-8);
    close(equivalent.bending, bending, 1e-8);
    let joined = (bending * bending + 3.0 * mean * mean).sqrt();
    close(equivalent.membrane_and_bending[0], joined, 1e-8);
    close(equivalent.total[0], bending, 1e-8);

    // In turned axes the same stress has another name.
    let turned = Axes::new(AxisKind::Cartesian, DVec3::ZERO, DVec3::X, DVec3::Y).unwrap();
    let parts = linearise(&beam.model, &beam.stress, bottom, top, Some(&turned), 1e-9).unwrap();
    close(parts.bending[2], bending, 1e-8);

    let outside = DVec3::new(x, 3.0 * HALF, z);
    assert!(matches!(
        linearise(&beam.model, &beam.stress, bottom, outside, None, 0.0),
        Err(PostError::LeavesSolid { .. })
    ));
    // A temperature is split too, without a von Mises stress.
    let heat = scalar(&beam.model, |p| 20.0 + p.y);
    let parts = linearise(&beam.model, &heat, bottom, top, None, 1e-9).unwrap();
    close(parts.membrane[0], 20.0, 1e-9);
    close(parts.bending[0], -HALF, 1e-9);
    assert!(parts.von_mises.is_none());
}

#[test]
fn extremes_keep_apart_and_leave_out_a_clamp() {
    let beam = beam();
    let model = &beam.model;
    let largest = V * LENGTH * HALF / INERTIA;
    let mut options = ExtremeOptions {
        count: 3,
        distance: 25.0,
        ..ExtremeOptions::default()
    };
    let list = extremes(model, &beam.stress, Quantity::Component(0), &options).unwrap();
    assert_eq!(list.highest.len(), 3);
    close(list.highest[0].value, largest, 1e-9);
    close(list.lowest[0].value, -largest, 1e-9);
    close(list.highest[0].point.x, 0.0, 0.0);
    close(list.highest[0].point.y, -HALF, 0.0);
    // Nodes stand every 10: the next one at least 25 away is at 30.
    close(list.highest[1].point.x, 30.0, 1e-9);
    close(list.highest[2].point.x, 60.0, 1e-9);

    options.without_faces = faces_where(model, |p| p.x == 0.0);
    let list = extremes(model, &beam.stress, Quantity::Component(0), &options).unwrap();
    close(list.highest[0].point.x, 10.0, 1e-9);
    close(list.highest[0].value, 0.9 * largest, 1e-9);

    // Without the elements of the first cell their nodes go as well.
    options.without_faces.clear();
    options.without_elements = (0..model.element_count() as u32)
        .filter(|&e| model.centre(e).x < 20.0)
        .collect();
    let list = extremes(model, &beam.stress, Quantity::Component(0), &options).unwrap();
    close(list.highest[0].point.x, 30.0, 1e-9);
    options.without_elements = (0..model.element_count() as u32).collect();
    assert!(extremes(model, &beam.stress, Quantity::Component(0), &options).is_err());
}

#[test]
fn a_tube_is_read_in_its_own_axes() {
    let model = quarter_tube();
    // Lame, inner pressure 30, radii 1 and 2: rr = 10 - 40/r2, tt = 10 + 40/r2.
    let round = |p: DVec3| {
        let square = p.x * p.x + p.y * p.y;
        (10.0 - 40.0 / square, 10.0 + 40.0 / square)
    };
    let stress = tensor(&model, "stress", |p| {
        let (rr, tt) = round(p);
        let r = p.truncate().normalize();
        [
            rr * r.x * r.x + tt * r.y * r.y,
            rr * r.y * r.y + tt * r.x * r.x,
            0.0,
            0.0,
            0.0,
            (rr - tt) * r.x * r.y,
        ]
    });
    let axes = Axes::new(AxisKind::Cylindrical, DVec3::ZERO, DVec3::Z, DVec3::X).unwrap();
    let turned = in_axes(&model, &stress, &axes).unwrap();
    assert!(turned.on_axis.is_empty());
    let found = principals(&model, &stress).unwrap();
    for (n, value) in turned.data.chunks(6).enumerate() {
        let p = model.node(n as u32);
        let (rr, tt) = round(p);
        for (value, exact) in value.iter().zip([rr, tt, 0.0, 0.0, 0.0, 0.0]) {
            close(*value, exact, 1e-10);
        }
        close(found[n].values[0], tt, 1e-10);
        let radius = p.with_z(0.0).normalize();
        close(found[n].directions[0].dot(radius), 0.0, 1e-9);
    }
    let radial = Measure {
        quantity: Quantity::Component(0),
        axes: Some(axes),
    };
    let bore = faces_where(&model, |p| (p.truncate().length() - 1.0).abs() < 1e-9);
    let pressure = integral(&model, Region::Faces(&bore), &stress, radial).unwrap();
    close(pressure.average, -30.0, 0.05);

    // On the axis itself x stands for the radius, and it is reported.
    let block = slanted_block(false);
    let pull = vector(&block, |_| DVec3::new(1.0, 2.0, 3.0));
    let read = in_axes(&block, &pull, &axes).unwrap();
    assert_eq!(read.on_axis.len(), 1);
    let first = read.on_axis[0] as usize * 3;
    assert_eq!(read.data[first..first + 3], [1.0, 2.0, 3.0]);
    assert!(Axes::new(AxisKind::Cartesian, DVec3::ZERO, DVec3::Z, -DVec3::Z).is_err());
}

#[test]
fn a_safety_factor_is_shown_like_any_value() {
    let beam = beam();
    let criterion = Criterion::VonMises {
        yield_strength: 250.0,
    };
    let safety = Measure::from(Quantity::Safety {
        criterion,
        most: 20.0,
    });
    let options = ExtremeOptions {
        count: 1,
        ..ExtremeOptions::default()
    };
    let list = extremes(&beam.model, &beam.stress, safety, &options).unwrap();
    close(
        list.lowest[0].value,
        250.0 * INERTIA / (V * LENGTH * HALF),
        1e-9,
    );
    close(list.highest[0].value, 20.0, 0.0);
    assert_eq!(safety.unit(&beam.stress), "");
}

#[test]
fn several_results() {
    let beam = beam();
    let model = &beam.model;
    let bending = &beam.stress;
    let pull = tensor(model, "pull", |_| [30.0, 0.0, 0.0, 0.0, 0.0, 0.0]);
    let both = combine(model, "both", &[(1.0, bending), (2.0, &pull)]).unwrap();
    let component = Quantity::Component(0);

    let change = compare(model, bending, &both, component).unwrap();
    close(change.largest, 60.0, 1e-12);
    close(change.rms, 60.0, 1e-9);
    let largest = V * LENGTH * HALF / INERTIA;
    close(change.relative.unwrap(), 60.0 / largest, 1e-9);

    let worst = envelope(model, "worst", &[bending, &pull], component, Keep::Largest).unwrap();
    let least = envelope(
        model,
        "least",
        &[bending, &pull],
        component,
        Keep::LargestAbsolute,
    )
    .unwrap();
    for n in 0..model.node_count() {
        let here = beam_stress(model.node(n as u32))[0];
        close(worst.field.data()[n], here.max(30.0), 1e-9);
        assert_eq!(worst.from[n], u32::from(here < 30.0));
        assert_eq!(least.from[n], u32::from(here.abs() < 30.0));
    }

    let mut other_unit = info("psi");
    other_unit.unit = "psi".into();
    let psi = ResultField::new(
        model,
        other_unit,
        Location::Node,
        kangal_field::FieldKind::Tensor,
        pull.data().to_vec(),
    )
    .unwrap();
    assert!(matches!(
        combine(model, "sum", &[(1.0, bending), (1.0, &psi)]),
        Err(PostError::Mismatch { .. })
    ));
    assert!(combine(model, "sum", &[]).is_err());
}

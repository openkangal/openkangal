// SPDX-License-Identifier: AGPL-3.0-or-later
//! Contacts, overlaps and warnings against hand calculations
//! (docs/design/connections.md).

mod common;

use common::*;
use glam::DVec3;
use kangal_connect::{find, ContactKind, FindError, Layout, Options, ProposalKind, WarningKind};
use kangal_geom::primitive::make_sphere;
use kangal_geom::transform::Transform;
use std::f64::consts::PI;

const O: DVec3 = DVec3::ZERO;

#[test]
fn stacked_plates_are_bonded_over_their_common_area() {
    let base = block(O, v(100.0, 60.0, 10.0));
    let top = block(v(80.0, 10.0, 10.0), v(40.0, 30.0, 5.0));
    let f = found(&[("Base", &base, O), ("Top", &top, O)], 0.1);
    assert_eq!(f.contacts.len(), 1, "{f:?}");
    let c = &f.contacts[0];
    assert!(c.closed_form);
    near(c.area, 600.0, 1e-9);
    assert!(c.gap.min.abs() < 1e-9 && c.gap.max.abs() < 1e-9);
    let ContactKind::PlaneOnPlane { normal } = c.kind else {
        panic!("{c:?}")
    };
    // Out of the base, turned like the assembly.
    assert!(normal.distance(askew().direction(DVec3::Z)) < 1e-9);
    assert!(c.centre.distance(askew().point(v(90.0, 25.0, 10.0))) < 1e-6);
    assert_eq!(f.proposals.len(), 1);
    let p = &f.proposals[0];
    assert_eq!(p.kind, ProposalKind::Bonded);
    assert!(p.sure && p.reason.contains("Base") && p.reason.contains("600 mm²"));
    assert!(f.warnings.is_empty(), "{:?}", f.warnings);
}

#[test]
fn a_mirrored_part_touches_as_well() {
    let base = block(O, v(20.0, 20.0, 10.0));
    let foot = drilled(
        &block(v(0.0, 0.0, -30.0), v(10.0, 10.0, 20.0)),
        5.0,
        5.0,
        2.0,
    );
    let mut parts = placed(&[("Base", &base, O), ("Foot", &foot, O)]);
    // z -30..-10 becomes 10..30.
    parts[1].transform = Transform {
        rot: glam::DMat3::from_diagonal(v(1.0, 1.0, -1.0)),
        translation: O,
    }
    .then(&askew());
    let f = find(&parts, &Options::default()).unwrap();
    assert_eq!(f.contacts.len(), 1, "{f:?}");
    near(f.contacts[0].area, 100.0 - 4.0 * PI, 1e-9);
    assert!(f.warnings.is_empty(), "{:?}", f.warnings);
}

#[test]
fn a_pin_in_a_hole_slides_and_a_press_fit_is_bonded() {
    let plate = drilled(&block(O, v(50.0, 50.0, 20.0)), 25.0, 25.0, 5.0);
    for (r, kind) in [
        (5.0, ProposalKind::Sliding),
        (4.96, ProposalKind::Sliding),
        (5.02, ProposalKind::Bonded),
    ] {
        let pin = rod(v(25.0, 25.0, -5.0), r, 30.0);
        let f = found(&[("Plate", &plate, O), ("Pin", &pin, O)], 0.1);
        let area: f64 = f.contacts.iter().map(|c| c.area).sum();
        near(area, 2.0 * PI * r * 20.0, 1e-9);
        for c in &f.contacts {
            let ContactKind::CylinderInHole {
                pin_diameter,
                hole_diameter,
                pin_first,
                ..
            } = c.kind
            else {
                panic!("{c:?}")
            };
            assert!(!pin_first);
            near(pin_diameter, 2.0 * r, 1e-12);
            near(hole_diameter, 10.0, 1e-12);
            assert!((c.gap.min - (5.0 - r)).abs() < 1e-9 && (c.gap.max - (5.0 - r)).abs() < 1e-9);
        }
        assert_eq!(f.proposals.len(), 1, "{f:?}");
        assert_eq!(f.proposals[0].kind, kind);
        assert!(f.bolts.is_empty());
        assert!(f.warnings.is_empty(), "{:?}", f.warnings);
    }
}

#[test]
fn a_pin_lying_on_the_side_of_its_hole_touches_along_a_line() {
    // Clearance 0.1, moved by 0.1: the gap is 0.1 (1 - cos t), so half the
    // way round is within 0.1.
    let plate = drilled(&block(O, v(50.0, 50.0, 20.0)), 25.0, 25.0, 5.0);
    let pin = rod(v(25.1, 25.0, -5.0), 4.9, 30.0);
    let f = found(&[("Plate", &plate, O), ("Pin", &pin, O)], 0.1);
    assert_eq!(f.proposals.len(), 1, "{f:?}");
    near(f.proposals[0].area, PI * 4.95 * 20.0, 0.05);
    assert!(f.contacts.iter().all(|c| matches!(
        c.kind,
        ContactKind::General {
            line_or_point: true
        }
    )));
    assert_eq!(f.proposals[0].kind, ProposalKind::Sliding);
    assert!(!f.proposals[0].sure);
}

#[test]
fn a_small_gap_is_told_and_a_smaller_tolerance_leaves_the_part_loose() {
    let base = block(O, v(100.0, 60.0, 10.0));
    let top = block(v(20.0, 10.0, 10.05), v(40.0, 30.0, 5.0));
    let parts = [("Base", &base, O), ("Top", &top, O)];
    let f = found(&parts, 0.1);
    assert_eq!(f.proposals.len(), 1);
    let p = &f.proposals[0];
    near(p.gap.unwrap().min, 0.05, 1e-6);
    near(p.area, 1200.0, 1e-9);
    assert!(!p.sure);
    assert!(p.reason.contains("gap of 0.05 mm"), "{}", p.reason);

    let f = found(&parts, 0.01);
    assert!(f.proposals.is_empty());
    assert_eq!(f.warnings.len(), 2, "{:?}", f.warnings);
    let WarningKind::Loose {
        nearest: Some((0, d)),
    } = f.warnings[1].kind
    else {
        panic!("{:?}", f.warnings)
    };
    near(d, 0.05, 1e-6);
}

#[test]
fn a_loose_part_is_named_with_its_nearest_neighbour() {
    let base = block(O, v(100.0, 60.0, 10.0));
    let top = block(v(0.0, 0.0, 10.0), v(40.0, 30.0, 5.0));
    let key = block(v(20.0, 10.0, 22.0), v(8.0, 4.0, 4.0));
    let f = found(
        &[("Base", &base, O), ("Top", &top, O), ("Key", &key, O)],
        0.1,
    );
    assert_eq!(f.warnings.len(), 1, "{:?}", f.warnings);
    let w = &f.warnings[0];
    assert_eq!(w.bodies, [2]);
    let WarningKind::Loose {
        nearest: Some((1, d)),
    } = w.kind
    else {
        panic!("{w:?}")
    };
    near(d, 7.0, 1e-9);
    assert!(
        w.text.contains("Key") && w.text.contains("7 mm"),
        "{}",
        w.text
    );
}

#[test]
fn groups_that_do_not_touch_are_told() {
    let cube = block(O, v(10.0, 10.0, 10.0));
    let f = found(
        &[
            ("A", &cube, O),
            ("B", &cube, v(10.0, 0.0, 0.0)),
            ("C", &cube, v(50.0, 0.0, 0.0)),
            ("D", &cube, v(60.0, 0.0, 0.0)),
            // At an edge of D only.
            ("E", &cube, v(70.0, 10.0, 0.0)),
        ],
        0.1,
    );
    let separate = f.warnings.iter().find_map(|w| match &w.kind {
        WarningKind::Separate { groups } => Some(groups.clone()),
        _ => None,
    });
    assert_eq!(separate, Some(vec![vec![0, 1], vec![2, 3]]));
    assert!(f
        .warnings
        .iter()
        .any(|w| matches!(w.kind, WarningKind::EdgeOnly { .. }) && w.bodies == [3, 4]));
    assert!(f
        .warnings
        .iter()
        .any(|w| matches!(w.kind, WarningKind::Loose { .. }) && w.bodies == [4]));
}

/// The volume of the only overlap warning.
fn overlap(f: &kangal_connect::Findings) -> f64 {
    let all: Vec<f64> = f
        .warnings
        .iter()
        .filter_map(|w| match w.kind {
            WarningKind::Overlap { volume, .. } => Some(volume),
            _ => None,
        })
        .collect();
    assert_eq!(all.len(), 1, "{:?}", f.warnings);
    all[0]
}

#[test]
fn overlapping_volumes_are_measured() {
    // A pin 0.5 too large for its hole.
    let plate = drilled(&block(O, v(50.0, 50.0, 20.0)), 25.0, 25.0, 5.0);
    let pin = rod(v(25.0, 25.0, -5.0), 5.5, 30.0);
    let f = found(&[("Plate", &plate, O), ("Pin", &pin, O)], 0.1);
    near(overlap(&f), PI * (5.5 * 5.5 - 25.0) * 20.0, 1e-6);

    // Two beams through each other, no corner of one in the other.
    let x = block(v(0.0, 18.0, 0.0), v(40.0, 4.0, 4.0));
    let y = block(v(18.0, 0.0, 1.0), v(4.0, 40.0, 4.0));
    let f = found(&[("X", &x, O), ("Y", &y, O)], 0.1);
    near(overlap(&f), 4.0 * 4.0 * 3.0, 1e-6);

    // The same part twice at one place.
    let cube = block(O, v(10.0, 10.0, 10.0));
    let f = found(&[("Cube", &cube, O), ("Copy", &cube, O)], 0.1);
    near(overlap(&f), 1000.0, 1e-6);

    // A small part wholly inside another.
    let small = block(v(3.0, 3.0, 3.0), v(2.0, 2.0, 2.0));
    let f = found(&[("Cube", &cube, O), ("Small", &small, O)], 0.1);
    near(overlap(&f), 8.0, 1e-6);
}

#[test]
fn a_ball_in_its_socket_and_a_shaft_on_a_plate() {
    let ball = make_sphere(&kangal_geom::geom::Frame::WORLD, 10.0).unwrap();
    let seat = cut(&block(v(-20.0, -20.0, -20.0), v(40.0, 40.0, 20.0)), &ball);
    let f = found(&[("Seat", &seat, O), ("Ball", &ball, O)], 0.1);
    assert_eq!(f.proposals.len(), 1, "{f:?}");
    near(f.proposals[0].area, 2.0 * PI * 100.0, 0.02);
    assert_eq!(f.proposals[0].kind, ProposalKind::Sliding);
    assert!(f.proposals[0].sure);

    // The gap r (1 - cos t) is within 0.1 up to cos t = 0.99.
    let plate = block(v(-50.0, -30.0, -10.0), v(100.0, 60.0, 10.0));
    let shaft = rod(O, 10.0, 50.0);
    let mut parts = placed(&[("Plate", &plate, O), ("Shaft", &shaft, O)]);
    parts[1].transform = Transform::rotation(O, DVec3::Y, PI / 2.0)
        .unwrap()
        .then(&Transform::translation(v(-25.0, 0.0, 10.0)))
        .then(&askew());
    let f = find(&parts, &Options::default()).unwrap();
    assert_eq!(f.contacts.len(), 1, "{f:?}");
    assert_eq!(
        f.contacts[0].kind,
        ContactKind::General {
            line_or_point: true
        }
    );
    near(f.contacts[0].area, 2.0 * 10.0 * 0.99f64.acos() * 50.0, 0.06);
    assert!(f.contacts[0].gap.min.abs() < 0.01);
}

#[test]
fn a_very_small_contact_is_told() {
    let base = block(O, v(100.0, 60.0, 10.0));
    let top = block(v(99.8, 0.0, 10.0), v(40.0, 60.0, 5.0));
    let f = found(&[("Base", &base, O), ("Top", &top, O)], 0.05);
    assert_eq!(f.warnings.len(), 1, "{:?}", f.warnings);
    let WarningKind::SmallArea { proposal: 0, share } = f.warnings[0].kind else {
        panic!("{:?}", f.warnings)
    };
    // 0.2 of the 40 mm.
    near(share, 0.005, 1e-6);
}

#[test]
fn a_hundred_parts_and_pins_in_a_row() {
    let cube = block(O, v(10.0, 10.0, 10.0));
    let names: Vec<String> = (0..100).map(|k| format!("Cube.{k}")).collect();
    let parts: Vec<_> = names
        .iter()
        .enumerate()
        .map(|(k, n)| {
            let at = v(10.0 * (k % 10) as f64, 10.0 * (k / 10) as f64, 0.0);
            (n.as_str(), &cube, at)
        })
        .collect();
    let f = found(&parts, 0.1);
    assert_eq!(f.contacts.len(), 180);
    assert!(f.contacts.iter().all(|c| (c.area - 100.0).abs() < 1e-6));
    assert!(f.warnings.is_empty(), "{:?}", f.warnings);

    let mut rail = block(O, v(100.0, 20.0, 10.0));
    for k in 0..4 {
        rail = drilled(&rail, 20.0 + 20.0 * k as f64, 10.0, 3.0);
    }
    let pin = rod(O, 3.0, 25.0);
    let mut parts = vec![("Rail", &rail, O)];
    let names = ["Pin.1", "Pin.2", "Pin.3", "Pin.4"];
    for (k, n) in names.iter().enumerate() {
        parts.push((*n, &pin, v(20.0 + 20.0 * k as f64, 10.0, 0.0)));
    }
    let f = found(&parts, 0.1);
    assert_eq!(f.groups.len(), 1, "{f:?}");
    assert_eq!(f.groups[0].proposals.len(), 4);
    let Layout::Row { step } = f.groups[0].layout else {
        panic!("{:?}", f.groups)
    };
    near(step.length(), 20.0, 1e-6);
}

#[test]
fn bad_input_is_refused_by_name() {
    let cube = block(O, v(10.0, 10.0, 10.0));
    let mut parts = placed(&[("A", &cube, O), ("B", &cube, v(10.0, 0.0, 0.0))]);
    let bad = Options {
        tolerance: 0.0,
        ..Options::default()
    };
    assert!(matches!(find(&parts, &bad), Err(FindError::BadOptions(_))));
    parts[1].id = parts[0].id;
    assert_eq!(
        find(&parts, &Options::default()).unwrap_err(),
        FindError::SameId(100)
    );
}

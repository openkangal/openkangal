// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;

const BOX: Region = Region::Box {
    center: [10.0, 0.0, 5.0],
    sides: [4.0, 6.0, 10.0],
    turned: [0.0; 3],
};

#[test]
fn another_shape_stays_in_the_same_place() {
    for i in 0..BODY_SHAPE {
        let r = as_shape(BOX, i);
        assert_eq!(shape_index(r), i);
        let (middle, half) = extent(r);
        assert!(middle.distance(DVec3::new(10.0, 0.0, 5.0)) < 1e-12);
        // It holds what the box held along its longest side.
        assert!((half.z - 5.0).abs() < 1e-12, "{r:?}");
    }
}

#[test]
fn a_region_is_drawn_on_its_border() {
    assert_eq!(outline(BOX).len(), 12);
    let ball = as_shape(BOX, 0);
    let middle = DVec3::new(10.0, 0.0, 5.0);
    for p in outline(ball).iter().flatten() {
        assert!((p.distance(middle) - 5.0).abs() < 1e-9);
    }
    let round = Region::Cylinder {
        ends: [[0.0; 3], [0.0, 8.0, 0.0]],
        radius: 3.0,
    };
    for p in outline(round).iter().flatten() {
        assert!((p.x.hypot(p.z) - 3.0).abs() < 1e-9);
        assert!((-1e-9..=8.0 + 1e-9).contains(&p.y));
    }
}

#[test]
fn every_row_shown_can_be_typed_into() {
    for i in 0..BODY_SHAPE {
        let mut c = SizeRegion {
            region: as_shape(BOX, i),
            ..SizeRegion::default()
        };
        for f in c.fields() {
            if let FieldValue::Angle(_) = f.value {
                c.set_field(f.key, FieldValue::Angle(0.25));
                let now = c.fields().into_iter().find(|g| g.key == f.key);
                assert_eq!(now.unwrap().value, FieldValue::Angle(0.25), "{}", f.key);
            }
            if let FieldValue::Length(_) = f.value {
                c.set_field(f.key, FieldValue::Length(3.25));
                let now = c.fields().into_iter().find(|g| g.key == f.key);
                assert_eq!(now.unwrap().value, FieldValue::Length(3.25), "{}", f.key);
            }
        }
        // A radius, a side or a size cannot be nothing.
        let before = c.fields();
        for key in [RADIUS, SIDE[0], SIZE] {
            c.set_field(key, FieldValue::Length(0.0));
        }
        assert_eq!(c.fields(), before);
    }
}

#[test]
fn a_turned_box_is_drawn_and_measured_as_it_lies() {
    // 20 x 10 x 4 turned by 90 degrees about Z reaches 5 along X and 10 along Y.
    let turned = Region::Box {
        center: [50.0, 20.0, 0.0],
        sides: [20.0, 10.0, 4.0],
        turned: [0.0, 0.0, std::f64::consts::FRAC_PI_2],
    };
    let (_, half) = extent(turned);
    assert!(half.distance(DVec3::new(5.0, 10.0, 2.0)) < 1e-9);
    for p in outline(turned).iter().flatten() {
        let off = (*p - DVec3::new(50.0, 20.0, 0.0)).abs();
        assert!(off.distance(DVec3::new(5.0, 10.0, 2.0)) < 1e-9);
    }
}

#[test]
fn another_body_has_to_be_picked_and_the_shape_before_comes_back() {
    let mut c = SizeRegion {
        region: BOX,
        ..SizeRegion::default()
    };
    let shape = |selected| FieldValue::Choice {
        options: SHAPES,
        selected,
    };
    c.set_field(SHAPE, shape(BODY_SHAPE));
    assert_eq!(c.ok_ready(), Some(Err("err_ana_region_no_body")));
    assert_eq!(c.request().pick, Some(SelFilter::Body));
    c.set_field(BEYOND, FieldValue::Length(3.0));
    c.set_field(BEYOND, FieldValue::Length(-1.0));
    assert!(matches!(c.region, Region::Body { beyond, .. } if beyond == 3.0));
    c.set_field(SHAPE, shape(1));
    assert_eq!(c.region, BOX);
}

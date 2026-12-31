// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the strength by direction.

use crate::*;

const T: f64 = ROOM_TEMPERATURE;

fn find(name: &str) -> Material {
    builtin::find(name).unwrap()
}

#[test]
fn wood_is_far_weaker_across_its_grain() {
    let own = find("Douglas fir").strength_along_at(T).unwrap();
    assert_eq!(own.pull, [Some(85.0), Some(2.3), Some(2.3)]);
    assert_eq!(own.push, [Some(49.9), Some(5.5), Some(5.5)]);
    assert_eq!(own.shear, [Some(1.4), Some(7.8), Some(7.8)]);
    // The table has no pull across the grain of this one.
    let maple = find("Sugar maple").strength_along_at(T).unwrap();
    assert_eq!(maple.pull, [Some(109.0), None, None]);
    // Nothing was found for the woods of Europe.
    let e = find("Spruce").strength_along_at(T).unwrap_err();
    assert_eq!(
        (e.property, e.error),
        (Property::StrengthByDirection, DataError::NotGiven)
    );
}

#[test]
fn a_strength_says_what_it_rests_on() {
    let ash = find("White ash");
    let quality = |slot: Slot| ash.slot(slot).unwrap().quality;
    assert_eq!(quality(Slot::CompressiveX), Quality::Typical);
    assert_eq!(quality(Slot::TensileX), Quality::Estimated);
    assert_eq!(quality(Slot::ShearStrengthYz), Quality::Estimated);
    for name in ["Carbon fibre, one direction", "Glass fibre, one direction"] {
        let m = find(name);
        assert_eq!(m.first_error(), None);
        assert!(
            !m.to_check().contains(&Property::StrengthByDirection),
            "{name}"
        );
        let own = m.strength_along_at(T).unwrap();
        assert!(
            own.pull[0] > own.push[1] && own.push[1] > own.pull[1],
            "{name}"
        );
        // Across the fibres in shear nothing was found.
        assert_eq!(own.shear[0], None);
    }
}

#[test]
fn it_goes_through_files_and_leaves_others_as_they_were() {
    let plain = serde_json::to_string(&find("Steel")).unwrap();
    assert!(!plain.contains("strength_along"), "{plain}");
    let mut m = find("Red oak");
    let text = serde_json::to_string(&m).unwrap();
    assert_eq!(serde_json::from_str::<Material>(&text).unwrap(), m);

    m.name = "Mine".into();
    let rows = csv::write_materials(std::slice::from_ref(&m));
    let back = csv::read_materials(&rows, "a sheet").unwrap();
    assert_eq!(back.refused, []);
    assert_eq!(
        back.materials[0].strength_along_at(T),
        m.strength_along_at(T)
    );
}

#[test]
fn a_strength_is_above_zero_and_a_stress() {
    let mut m = find("Red oak");
    let wrong = Value::constant(3.0, Unit::One);
    assert_eq!(
        m.set_slot(Slot::TensileY, Some(wrong)),
        Err(SlotError::WrongUnit)
    );
    let none = Value::constant(0.0, Unit::MPa);
    m.set_slot(Slot::TensileY, Some(none)).unwrap();
    assert!(m.strength_along_at(T).is_err());
    assert!(m.first_error().is_some());
    m.set_slot(Slot::TensileY, None).unwrap();
    assert_eq!(m.strength_along_at(T).unwrap().pull[1], None);
}

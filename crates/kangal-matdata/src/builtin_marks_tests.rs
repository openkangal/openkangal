// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of what the built-in library says about its values: guaranteed or
//! typical, the state of the material, and what is still to be checked
//! (docs/design/material-data.md, "Built-in library").

use crate::*;

fn find(name: &str) -> Material {
    builtin::find(name).unwrap()
}

fn note(m: &Material, slot: Slot) -> &str {
    &m.slot(slot).unwrap().note
}

#[test]
fn every_strength_says_whether_it_is_guaranteed() {
    for m in builtin::materials() {
        for slot in [Slot::Yield, Slot::Tensile, Slot::Compressive] {
            let Some(v) = m.slot(slot) else { continue };
            let said = ["Smallest value", "Typical value", "Mean"]
                .iter()
                .any(|s| v.note.starts_with(s));
            let by_quality = matches!(v.quality, Quality::Example | Quality::Estimated);
            assert!(said || by_quality, "{} {slot:?}: {}", m.name, v.note);
        }
    }
    assert!(note(&find("Steel S355"), Slot::Yield).starts_with("Smallest"));
    assert!(note(&find("Titanium Ti-6Al-4V"), Slot::Yield).starts_with("Typical"));
}

#[test]
fn values_that_depend_on_the_state_say_so() {
    let (dry, moist) = (find("PA6"), find("PA6, conditioned"));
    assert!(dry.description.starts_with("Dry") && dry.description.contains("PA6, conditioned"));
    let young = |m: &Material| m.isotropic_at(ROOM_TEMPERATURE).unwrap().0;
    assert_eq!((young(&dry), young(&moist)), (3300.0, 1000.0));
    let zinc = find("Zinc ZnAl4Cu1, die cast");
    for word in ["0.2 %", "1.5 mm", "8 weeks", "228"] {
        assert!(note(&zinc, Slot::Yield).contains(word), "{word}");
    }
    assert!(find("Silicon carbide").description.contains("sintered"));
    let bonded = find("Silicon carbide, reaction bonded");
    assert!(bonded.description.contains("free silicon"));
    assert!(note(&find("PLA"), Slot::Yield).contains("across them"));
}

#[test]
fn sources_that_differ_stand_beside_the_value() {
    let steel = find("Stainless steel 304");
    assert_eq!(steel.isotropic_at(ROOM_TEMPERATURE).unwrap().0, 200_000.0);
    assert!(note(&steel, Slot::Young).contains("193 GPa"));
    assert!(note(&find("Steel C45"), Slot::Young).contains("220"));
}

#[test]
fn what_is_still_to_be_checked_is_named() {
    let mut m = find("PA6, conditioned");
    let open = m.to_check();
    assert!(open.contains(&Property::Density) && !open.contains(&Property::YieldStrength));
    // Whoever compares a value names the source; the mark is gone.
    m.density.as_mut().unwrap().source = "Certificate 3.1".into();
    assert!(!m.to_check().contains(&Property::Density));
    assert!(is_to_check(Quality::Example, "") && !is_to_check(Quality::Typical, "A table"));
}

/// The values of the structural steels are compared; how much less thick
/// plates have stands beside the yield strength (EN 10025-2 to -6).
#[test]
fn structural_steels_are_checked_and_name_their_thickness() {
    for (name, thinner) in [
        ("Steel S235", ["225 up to 40", "215 up to 80"]),
        ("Steel S275", ["265 up to 40", "245 up to 80"]),
        ("Steel S355", ["345 up to 40", "325 up to 80"]),
        ("Steel S460", ["440 up to 40", "410 up to 80"]),
        ("Steel S690", ["650 up to 100", "630 up to 150"]),
    ] {
        let m = find(name);
        for word in thinner {
            assert!(note(&m, Slot::Yield).contains(word), "{name} {word}");
        }
        let open = m.to_check();
        for p in [
            Property::Density,
            Property::Elasticity,
            Property::Expansion,
            Property::YieldStrength,
            Property::TensileStrength,
        ] {
            assert!(!open.contains(&p), "{name} {p:?}");
        }
        assert_eq!(m.slot(Slot::Young).unwrap().quality, Quality::Standard);
    }
}

/// The nominal strengths of these classes are below the guaranteed ones.
#[test]
fn nominal_strengths_of_screws_name_the_guaranteed_ones() {
    for (class, least) in [("4.8", "340 and 420"), ("5.8", "420 and 520")] {
        let m = find(&format!("Screw steel {class}"));
        let said = note(&m, Slot::Yield);
        assert!(said.contains("nominal") && said.contains(least), "{said}");
    }
}

#[test]
fn a_stored_material_keeps_its_own_values() {
    let mut old = find("PEEK");
    let before = Value::constant(3600.0, Unit::MPa);
    old.set_slot(Slot::Young, Some(before)).unwrap();
    let text = serde_json::to_string(&old).unwrap();
    let back: Material = serde_json::from_str(&text).unwrap();
    assert_eq!(back.isotropic_at(ROOM_TEMPERATURE).unwrap().0, 3600.0);
}

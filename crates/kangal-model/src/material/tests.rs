// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the catalogue, the library and the table of a document.

use super::*;

#[test]
fn the_catalogue_has_every_family_unique_names_and_valid_values() {
    let all = catalogue();
    assert!(all.len() >= 25, "{}", all.len());
    for f in Family::ALL {
        assert!(all.iter().any(|m| m.family == f), "{f:?}");
    }
    for (i, m) in all.iter().enumerate() {
        assert!(m.is_valid(), "{}", m.name);
        assert!(
            all[..i].iter().all(|o| o.name != m.name),
            "{} twice",
            m.name
        );
    }
    assert_eq!(builtin("Steel").unwrap().density, 7850.0);
}

#[test]
fn the_user_library_round_trips_and_refuses_catalogue_names() {
    let mut lib = Library::default();
    let mut m = builtin("PA12 (SLS)").unwrap();
    m.name = "PA12 grey, our printer".into();
    m.density = 930.0;
    assert_eq!(lib.put(m.clone()), Ok(()));
    assert!(lib.changed);
    let mut taken = m.clone();
    taken.name = "Steel".into();
    assert_eq!(lib.put(taken), Err("err_material_name_builtin"));
    let mut bad = m.clone();
    bad.density = 0.0;
    assert_eq!(lib.put(bad), Err("err_material_values"));
    let back = Library::from_json(&lib.to_json());
    assert_eq!(back.user(), vec![lib.find(&m.name).unwrap()]);
    assert!(!back.changed);
    assert!(back
        .of_family(Family::Plastic)
        .iter()
        .any(|x| x.name == m.name));
    assert_eq!(Library::from_json("nonsense"), Library::default());
}

#[test]
fn a_body_material_overrides_the_part_material() {
    let mut t = MaterialTable::default();
    assert!(t.is_empty());
    t.set(Target::Part, builtin("Steel"));
    t.set(Target::Body(FeatureId(7)), builtin("ABS"));
    assert_eq!(t.of_body(FeatureId(7)).unwrap().name, "ABS");
    assert_eq!(t.of_body(FeatureId(3)).unwrap().name, "Steel");
    t.set(Target::Body(FeatureId(7)), None);
    assert_eq!(t.of_body(FeatureId(7)).unwrap().name, "Steel");
}

/// A material of which only the plain numbers are known.
const PLAIN_STEEL: &str = r#"{"name":"Steel","family":"Metal","density":7850.0,
    "young_modulus":210000.0,"poisson_ratio":0.3,"thermal_expansion":1.2e-5,
    "yield_strength":235.0,"color":[158,163,170]}"#;

#[test]
fn a_material_of_plain_numbers_keeps_them_and_is_written_as_it_was() {
    let plain: Material = serde_json::from_str(PLAIN_STEEL).unwrap();
    assert!(plain.data.is_none());
    let same: serde_json::Value = serde_json::from_str(PLAIN_STEEL).unwrap();
    assert_eq!(serde_json::to_value(&plain).unwrap(), same);
    let now = builtin("Steel").unwrap();
    assert!(plain.is_same_as(&now) && now.data.is_some());
    // Without tables every temperature has the same numbers.
    assert_eq!(plain.at(300.0), plain);
    // The full data come back whole; full data nobody can read does no harm.
    let mut text = serde_json::to_value(&now).unwrap();
    assert_eq!(
        serde_json::from_value::<Material>(text.clone()).unwrap(),
        now
    );
    text["data"] = serde_json::json!({ "made": "later" });
    assert_eq!(serde_json::from_value::<Material>(text).unwrap(), plain);
}

#[test]
fn numbers_typed_over_replace_their_values_only() {
    let mut m = builtin("Steel S355, 20 to 600 \u{b0}C").unwrap();
    m.yield_strength = 340.0;
    let data = m.edited_data();
    let quality = |p| data.quality(p);
    use kangal_matdata::{Property, Quality};
    assert_eq!(quality(Property::YieldStrength), Some(Quality::User));
    assert_eq!(quality(Property::Elasticity), Some(Quality::Standard));
    let hot = Material::from_data(&data).at(400.0);
    assert_eq!((hot.young_modulus, hot.yield_strength), (147_000.0, 340.0));
}

#[test]
fn project_libraries_favourites_and_the_ones_used_last_are_kept() {
    let mut project = kangal_matdata::Library::new("Gearbox");
    let mut m = builtin("Steel 42CrMo4").unwrap().full_data();
    m.name = "42CrMo4, heat 7".into();
    project.put(m).unwrap();
    let text = project.to_json();
    let mut lib = Library::default();
    assert_eq!(lib.attach("C:/work/gearbox.kmaterials", &text), Ok(0));
    assert_eq!(lib.attach("C:/work/gearbox.kmaterials", &text), Ok(0));
    assert!(lib.attach("x", "{}").is_err());
    lib.toggle_favourite("42CrMo4, heat 7");
    lib.note_used("Steel");
    lib.note_used("42CrMo4, heat 7");
    lib.rename(Shelf::Project(0), "42CrMo4, heat 7", "Heat 7")
        .unwrap();
    assert_eq!(
        lib.rename(Shelf::Builtin, "Steel", "X"),
        Err("err_material_read_only")
    );
    let mut back = Library::from_json(&lib.to_json());
    assert_eq!(back.projects()[0].name(), "Gearbox");
    assert_eq!(back.recent(), ["Heat 7", "Steel"]);
    assert!(back.is_favourite("Heat 7"));
    assert_eq!(
        back.place_of("heat 7"),
        Some((Shelf::Project(0), "Heat 7".into()))
    );
    // Its file was changed by somebody else in the meantime.
    back.refresh(|at| (at == "C:/work/gearbox.kmaterials").then(|| text.clone()));
    assert!(back.find("42CrMo4, heat 7").is_some() && back.changed);
    // Changes that did not get into the file outlast the next start.
    back.rename(Shelf::Project(0), "42CrMo4, heat 7", "Heat 8")
        .unwrap();
    back.mark_unwritten("C:/work/gearbox.kmaterials", true);
    let mut later = Library::from_json(&back.to_json());
    later.refresh(|_| Some(text.clone()));
    assert!(later.find("Heat 8").is_some());
    later.mark_unwritten("C:/work/gearbox.kmaterials", false);
    later.refresh(|_| Some(text.clone()));
    assert_eq!(later.find("Heat 8"), None);
    back.detach(0);
    assert_eq!(back.find("Heat 7"), None);
}

/// A file may hold any number: a body does not weigh nothing, or less.
#[test]
fn a_material_without_a_usable_density_weighs_as_the_default() {
    let mut doc = Document::default();
    let body = FeatureId(7);
    let mut m = builtin("Steel").unwrap();
    doc.state.materials.set(Target::Part, Some(m.clone()));
    assert_eq!(density_of(&doc, body), (7850.0 * 1e-9, true));
    for density in [0.0, -7850.0, f64::NAN, f64::INFINITY] {
        m.density = density;
        doc.state.materials.set(Target::Part, Some(m.clone()));
        assert_eq!(density_of(&doc, body), (DEFAULT_DENSITY * 1e-9, false));
    }
}

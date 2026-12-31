// SPDX-License-Identifier: AGPL-3.0-or-later
//! What must hold for every form, and what a file may say of one.

use super::*;
use crate::analysis::{SensorKind, Shown};
use std::collections::BTreeSet;

fn all_different<'a>(what: &str, ids: impl Iterator<Item = &'a str>) {
    let mut seen = BTreeSet::new();
    for id in ids {
        assert!(seen.insert(id), "{what} {id} is there twice");
        let plain = |c: char| c.is_ascii_lowercase() || c.is_ascii_digit() || c == '_';
        assert!(!id.is_empty() && id.chars().all(plain), "{what} {id:?}");
    }
}

#[test]
fn every_form_holds_together() {
    all_different("study", STUDIES.iter().map(|f| f.id));
    let loads: BTreeSet<&str> = load_forms().map(|l| l.id).collect();
    all_different("load", loads.into_iter());
    // Two kinds can show the same field: then it is one description, not two of one name.
    let mut fields: Vec<&FieldForm> = Vec::new();
    for f in STUDIES.iter().flat_map(|f| f.fields).copied() {
        if !fields.iter().any(|o| std::ptr::eq(*o, f)) {
            fields.push(f);
        }
    }
    all_different("field", fields.into_iter().map(|f| f.id));
    for form in STUDIES.iter().copied() {
        let kind = StudyKind::Form(Filled::usual(form));
        let about = kind.about();
        assert!((about.is_usable)(kind), "{} starts unusable", form.id);
        assert_eq!(about.shows, Shows::Form(form.id));
        assert!(about.first_sensors <= about.sensors.len());
        all_different("setting", form.settings.iter().map(|s| s.id));
        if let Some(list) = &form.list {
            all_different("setting", list.settings.iter().map(|s| s.id));
            let keys = |all: &'static [Setting]| all.iter().map(|s| s.key);
            let mut both = keys(form.settings).filter(|k| keys(list.settings).any(|o| o == *k));
            assert_eq!(both.next(), None, "one row for two settings");
        }
        for l in form.loads {
            all_different("setting", l.settings.iter().map(|s| s.id));
            let own = |id: &&str| l.settings.iter().any(|s| s.id == *id);
            assert!(l.idle_without.iter().all(own), "{}", l.id);
        }
        all_different("number", about.gives.numbers.iter().map(|g| g.id));
        all_different("table", form.tables.iter().map(|t| t.id));
        all_different("chart", form.charts.iter().map(|c| c.id));
        for shown in about.gives.fields {
            if let Shown::Form(f) = shown {
                assert_eq!(FieldId::find(f.0.id), Some(*f), "a field of no form");
            }
        }
        for sensor in about.sensors {
            if let SensorKind::Form(w) = sensor {
                assert!(w.study == form.id && w.given().is_some(), "{w:?}");
            }
        }
    }
}

/// The card of a finished study says what came out, whatever is watched in it.
#[test]
fn every_kind_gives_a_number() {
    for kind in StudyKind::all_new() {
        assert!(!kind.about().gives.numbers.is_empty(), "{}", kind.base());
    }
}

#[test]
fn a_form_comes_back_from_its_file_as_it_was() {
    for kind in StudyKind::all_new() {
        let text = serde_json::to_string(&kind).unwrap();
        assert_eq!(serde_json::from_str::<StudyKind>(&text).unwrap(), kind);
    }
    let turning = Filled::usual(&WHEEL).with("speed", 12_000.0).unwrap();
    let kind = StudyKind::Form(turning.with("axis", 0.0).unwrap());
    let text = serde_json::to_string(&kind).unwrap();
    assert!(text.contains(r#""axis":"x""#) && text.contains(r#""speed":12000.0"#));
    assert_eq!(serde_json::from_str::<StudyKind>(&text).unwrap(), kind);
}

#[test]
fn what_a_file_does_not_say_is_as_usual_and_what_no_one_knows_is_refused() {
    let read = |text: &str| serde_json::from_str::<StudyKind>(text);
    let usual = StudyKind::Form(Filled::usual(&WHEEL));
    assert_eq!(read(r#"{"Form":{"form":"bladed_wheel"}}"#).unwrap(), usual);
    let with = |settings: &str| {
        let text = r#"{"Form":{"form":"bladed_wheel","settings":{SET}}}"#;
        read(&text.replace("SET", settings))
            .unwrap_err()
            .to_string()
    };
    assert!(with(r#""colour":1"#).contains("colour"));
    // One sector is no wheel, nor does it turn about W.
    assert!(with(r#""sectors":1"#).contains("sectors"));
    assert!(with(r#""axis":"w""#).contains("axis"));
    let unknown = read(r#"{"Form":{"form":"wobble"}}"#).unwrap_err();
    assert!(unknown.to_string().contains("wobble"));
}

#[test]
fn a_setting_that_is_not_asked_for_leaves_the_stamp_alone() {
    let still = Filled::usual(&WHEEL);
    let other = still.with("order", 24.0).unwrap();
    assert_ne!(still, other);
    assert_eq!(still.stamp(), other.stamp());
    let turning = still.with("speed", 3000.0).unwrap();
    let ordered = other.with("speed", 3000.0).unwrap();
    assert_ne!(turning.stamp(), ordered.stamp());
}

#[test]
fn a_line_of_a_list_keeps_what_is_not_as_usual() {
    let list = MECHANISM.list.as_ref().unwrap();
    let usual = Settings::usual(list.settings);
    assert_eq!(list.kept("4", &usual), None);
    let slow = usual.with("coefficient", 0.1).unwrap();
    let all = vec![list.kept("4", &slow).unwrap()];
    assert_eq!(all[0].set.len(), 1);
    assert_eq!(list.settings_of(&all, "4"), slow);
    assert_eq!(list.settings_of(&all, "5"), usual);
    assert!(list.takes(&all) && list.stamp(&all).contains("coefficient 0.1"));
    // What is not asked for with the others does not count.
    let still = vec![list.kept("4", &usual.with("torque", 3.0).unwrap()).unwrap()];
    assert!(!list.stamp(&still).contains("torque"));
    let unknown = EntrySettings {
        of: "4".into(),
        set: [("colour".to_owned(), 1.into())].into_iter().collect(),
    };
    assert!(!list.takes(&[unknown]));
}

#[test]
fn values_have_only_what_the_form_names() {
    let good = FormValues::of(&WHEEL)
        .number("lowest", 120.0)
        .number("nearest_order", f64::NAN);
    assert!(good.fits(&WHEEL));
    assert_eq!(
        good.numbers.len(),
        1,
        "a number there is none of is left out"
    );
    assert!(!good.clone().number("weight", 1.0).fits(&WHEEL));
    // Columns are added behind the others, so rows saved before are shorter;
    // one with more cells than columns, or a table of another name, is not its.
    let columns = WHEEL.tables.iter().find(|t| t.id == "modes").unwrap();
    let row = |cells: usize| vec![vec![FormCell::Number(1.0); cells]];
    let count = columns.columns.len();
    let table = |id, cells| good.clone().table(id, row(cells)).fits(&WHEEL);
    assert!(count > 1 && table("modes", 1) && table("modes", count));
    assert!(!table("modes", count + 1));
    assert!(!table("weights", 1));
}

/// The values for the growth of a crack are asked for only when it can grow.
#[test]
fn a_material_is_asked_for_what_the_settings_need() {
    use kangal_matdata::Property;
    let reads = |form: &'static StudyForm, repeats: f64| {
        let form = Filled::usual(form).with("repeats", repeats);
        let kind = StudyKind::Form(form.unwrap());
        let needs = (kind.about().needing)(kind).unwrap();
        [Property::FractureToughness, Property::CrackGrowth].map(|p| needs.reads(p))
    };
    for form in [&CRACK_GROWTH, &CRACK_CASE] {
        let both = (reads(form, 0.0), reads(form, 1.0));
        assert_eq!(both, ([true, false], [true, true]), "{}", form.id);
    }
}

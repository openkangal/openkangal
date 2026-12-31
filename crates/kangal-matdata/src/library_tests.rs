// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of the library files: round trip, versions, duplicates, bad entries.

use crate::library::{export, LibraryError, OnDuplicate, Outcome, Refused, VERSION};
use crate::*;

fn mine(name: &str, density: f64) -> Material {
    let mut m = builtin::find("PA12 (SLS)").unwrap();
    m.name = name.into();
    m.density = Some(Value::constant(density, Unit::KgPerM3));
    m
}

fn file(materials: &[Material]) -> String {
    export("Shared", materials)
}

fn outcomes(l: &mut Library, text: &str, rule: OnDuplicate) -> Vec<Outcome> {
    let all = l.import(text, rule).unwrap();
    all.into_iter().map(|(_, o)| o).collect()
}

#[test]
fn everything_survives_a_round_trip() {
    let mut library = Library::new("Workshop");
    for m in builtin::materials() {
        let copy = Material {
            name: format!("Copy of {}", m.name),
            ..m.clone()
        };
        library.put(copy).unwrap();
    }
    let mut m = mine("Damped", 0.1 + 0.2);
    m.damping = Some(Damping::Rayleigh {
        mass: Value::constant(1.0 / 3.0, Unit::PerSecond),
        stiffness: Value::constant(1e-5, Unit::Second).note("From a test"),
    });
    library.put(m).unwrap();
    assert!(library.changed);
    let (back, refused) = Library::from_json(&library.to_json()).unwrap();
    assert_eq!(refused, []);
    assert!(!back.changed);
    assert_eq!(back.name, "Workshop");
    assert_eq!(back.materials(), library.materials());
    assert_eq!(back.to_json(), library.to_json());
}

#[test]
fn another_or_a_newer_file_is_refused() {
    let read = |t: &str| Library::from_json(t).unwrap_err();
    assert!(matches!(read("nonsense"), LibraryError::NotJson(_)));
    assert_eq!(read(r#"{"materials": []}"#), LibraryError::NotALibrary);
    let newer = file(&[]).replace("\"version\": 1", "\"version\": 99");
    assert_eq!(read(&newer), LibraryError::Newer { version: 99 });
    assert_eq!(VERSION, 1);
    let marked = format!("\u{feff}{}", file(&[]));
    assert!(Library::from_json(&marked).is_ok());
}

#[test]
fn names_of_the_built_in_library_and_wrong_values_are_refused() {
    let mut l = Library::default();
    assert_eq!(l.put(mine(" steel ", 950.0)), Err(Refused::BuiltinName));
    let wrong = l.put(mine("Mine", -1.0)).unwrap_err();
    assert!(matches!(wrong, Refused::Wrong(f) if f.property == Some(Property::Density)));
    assert!(l.materials().is_empty() && !l.changed);
    l.put(mine("Mine", 950.0)).unwrap();
    l.put(mine("MINE ", 960.0)).unwrap();
    assert_eq!(l.materials().len(), 1);
    assert_eq!(l.find("mine").unwrap().name, "MINE");
    assert_eq!(l.find("Steel"), builtin::find("Steel"));
    assert!(l.remove("Mine") && !l.remove("Mine"));
}

#[test]
fn duplicates_follow_the_rule() {
    let mut start = Library::default();
    start.put(mine("A", 950.0)).unwrap();
    let mut steel = mine("Steel", 940.0);
    steel.family = Family::Metal;
    let text = file(&[mine("A", 950.0), mine("a", 990.0), steel, mine("B", 900.0)]);
    assert_eq!(start.conflicts(&text).unwrap(), ["a", "Steel"]);

    let mut l = start.clone();
    assert_eq!(
        outcomes(&mut l, &text, OnDuplicate::Skip),
        [
            Outcome::Same,
            Outcome::Skipped,
            Outcome::Skipped,
            Outcome::Added
        ]
    );
    assert_eq!(l.own("A"), start.own("A"));

    let mut l = start.clone();
    assert_eq!(
        outcomes(&mut l, &text, OnDuplicate::Replace),
        [
            Outcome::Same,
            Outcome::Replaced,
            Outcome::AddedAs("Steel (2)".into()),
            Outcome::Added
        ]
    );
    assert_eq!(l.own("A"), Some(&mine("a", 990.0)));

    let mut l = start.clone();
    assert_eq!(
        outcomes(&mut l, &text, OnDuplicate::KeepBoth),
        [
            Outcome::Same,
            Outcome::AddedAs("a (2)".into()),
            Outcome::AddedAs("Steel (2)".into()),
            Outcome::Added
        ]
    );
    assert_eq!(l.materials().len(), 4);
    // With Skip the same file adds nothing more.
    let again = outcomes(&mut l, &text, OnDuplicate::Skip);
    assert!(!again.contains(&Outcome::Added));
}

#[test]
fn a_mistyped_entry_is_reported_and_never_lost() {
    let text = file(&[mine("Good", 950.0), mine("Bad", 950.0)]);
    let at = text.rfind("yield_strength").unwrap();
    let text = format!("{}yeild_strength{}", &text[..at], &text[at + 14..]);
    let (mut l, refused) = Library::from_json(&text).unwrap();
    assert_eq!(l.materials().len(), 1);
    assert_eq!(refused.len(), 1);
    assert_eq!(refused[0].0, "Bad");
    assert!(matches!(&refused[0].1, Refused::Unreadable(e) if e.contains("yeild_strength")));
    l.put(mine("Third", 900.0)).unwrap();
    assert!(l.to_json().contains("yeild_strength"));
    let imported = Library::default().import(&text, OnDuplicate::Skip).unwrap();
    assert!(matches!(
        imported[1].1,
        Outcome::Refused(Refused::Unreadable(_))
    ));
}

#[test]
fn a_material_with_wrong_values_stays_in_the_file() {
    let text = file(&[
        mine("Bad", -3.0),
        mine("Twice", 900.0),
        mine("twice", 901.0),
    ]);
    let (l, refused) = Library::from_json(&text).unwrap();
    assert_eq!(l.materials().len(), 1);
    assert_eq!(refused.len(), 2);
    let (again, refused) = Library::from_json(&l.to_json()).unwrap();
    assert_eq!(refused.len(), 2);
    assert_eq!(again, l);
}

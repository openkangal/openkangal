// SPDX-License-Identifier: AGPL-3.0-or-later
//! Every kind of study is out of date with the temperature its material is read at.

use super::*;

fn steel() -> Material {
    crate::material::builtin("Steel").expect("it is built in")
}

fn study(kind: StudyKind) -> Study {
    let mut study = Analysis::with_static_case().studies[0].clone();
    study.kind = kind;
    study
}

#[test]
fn what_reads_tables_says_at_which_temperature() {
    let steel = steel();
    let mut seen = 0;
    for kind in StudyKind::all_new() {
        let study = study(kind);
        let at = |celsius| needed_values(&study, Some(&steel), celsius);
        let reads = (kind.about().needing)(kind).is_some() || kind.form().is_some();
        // The stamps of studies without a temperature stay what they were.
        assert!(!at(None).ends_with(" C"), "{kind:?}");
        if reads {
            seen += 1;
            assert_ne!(at(None), at(Some(100.0)), "{kind:?}");
            assert_ne!(at(Some(100.0)), at(Some(200.0)), "{kind:?}");
        }
    }
    assert!(seen > 30, "{seen}");
}

/// The numbers a kind names are in its stamp: without them it is another.
#[test]
fn a_material_without_what_is_read_gives_another_stamp() {
    let full = steel();
    let bare = Material::from_data(&kangal_matdata::Material {
        name: full.name.clone(),
        ..kangal_matdata::Material::default()
    });
    for kind in StudyKind::all_new() {
        let Some(needs) = (kind.about().needing)(kind) else {
            continue;
        };
        let data = full.full_data();
        if !Property::ALL
            .iter()
            .any(|p| needs.reads(*p) && data.has(*p))
        {
            continue;
        }
        let study = study(kind);
        let of = |m| needed_values(&study, Some(m), None);
        assert_ne!(of(&full), of(&bare), "{kind:?}");
    }
}

#[test]
fn light_goes_by_the_name_of_the_glass() {
    let (one, mut other) = (steel(), steel());
    other.name = "Another".into();
    for kind in StudyKind::all_new() {
        let study = study(kind);
        let of = |m| needed_values(&study, Some(m), None);
        let light = kind.about().family == Family::Light;
        assert_eq!(of(&one) != of(&other), light, "{kind:?}");
    }
}

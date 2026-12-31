// SPDX-License-Identifier: AGPL-3.0-or-later
//! STEP files that say less than they should: records that cannot be read, a
//! cut-off end, no unit, places and products that are lost
//! (docs/design/import.md, "A damaged file").

use super::*;
use crate::export::step as out;
use crate::import::LengthUnit;
use glam::DVec3;
use kangal_kernel::measure::solid_properties;
use kangal_kernel::primitive::make_box;

pub(super) fn cube(name: &str, side: f64) -> out::Product {
    let f = Frame::new(DVec3::ZERO, DVec3::Z, DVec3::X).unwrap();
    out::Product {
        part_number: name.to_owned(),
        bodies: vec![out::Body::of(name, make_box(&f, side, side, side).unwrap())],
        ..Default::default()
    }
}

pub(super) fn written(model: &out::Model) -> String {
    let file = out::write(model, &out::Options::default(), "a.stp").unwrap();
    String::from_utf8(file.bytes).unwrap()
}

/// A product of two cubes, the second 100 mm along x.
fn two() -> String {
    let at = |x: f64| Transform::from_parts(DMat3::IDENTITY, DVec3::X * x).unwrap();
    let child = |product: usize, name: &str, x: f64| out::Occurrence {
        name: name.to_owned(),
        product,
        placement: at(x),
    };
    let root = out::Product {
        part_number: "Pair".to_owned(),
        children: vec![child(1, "Small.1", 0.0), child(2, "Large.1", 100.0)],
        ..Default::default()
    };
    written(&out::Model {
        products: vec![root, cube("Small", 10.0), cube("Large", 20.0)],
    })
}

fn opened(text: &str) -> Model {
    read(text.as_bytes(), "a.stp").unwrap_or_else(|e| panic!("{e:?}"))
}

fn volumes(m: &Model) -> Vec<f64> {
    let volume = |p: &Part| solid_properties(&p.solid).unwrap().volume.round();
    m.parts.iter().map(volume).collect()
}

/// The text with no unit that says it is one of length.
fn without_units(text: &str) -> String {
    text.replace("LENGTH_UNIT()", "")
}

#[test]
fn a_bad_record_nothing_needs_costs_nothing_but_a_word() {
    let text = two();
    assert_eq!(opened(&text).remark(), None, "a sound file says nothing");
    let bad = "DATA;\n#900001=NOTE('x',(1.2.3));\n#900002=NOTE(;\n";
    let m = opened(&text.replacen("DATA;\n", bad, 1));
    assert_eq!(volumes(&m), [1000.0, 8000.0]);
    let note = m.remark().unwrap();
    assert_eq!(note.key, "note_step_lacking");
    assert!(note.detail.contains("2 records"), "{}", note.detail);
}

/// Any one record lost: the file opens with what does not need it, or says
/// why not. Nothing is missing or misplaced without a word.
#[test]
fn whatever_record_is_lost_it_is_said() {
    let text = two();
    let lines: Vec<&str> = text.lines().collect();
    let records =
        (0..lines.len()).filter(|&k| lines[k].starts_with('#') && lines[k].ends_with(';'));
    let mut opened = 0;
    for k in records {
        let mut own = lines.clone();
        let broken = lines[k].replacen('(', "(,", 1);
        own[k] = &broken;
        match read(own.join("\n").as_bytes(), "a.stp") {
            Ok(m) => {
                opened += 1;
                let note = m.remark().expect("a remark");
                assert!(
                    note.detail.contains("1 record"),
                    "{}: {}",
                    lines[k],
                    note.detail
                );
                if m.parts.len() < 2 {
                    assert!(!m.refused.is_empty(), "{}: a part went silently", lines[k]);
                    assert!(note.detail.contains("left out"), "{}", note.detail);
                }
            }
            Err(e) => assert!(!e.detail.is_empty() || e.key == "err_step_no_solid"),
        }
    }
    assert!(opened > 100, "only {opened}");
}

#[test]
fn a_cut_off_file_gives_its_whole_solids_and_says_where_it_ends() {
    let text = two();
    let mut most = 0;
    for tenth in 1..10 {
        let at = text.len() * tenth / 10;
        match read(&text.as_bytes()[..at], "a.stp") {
            Ok(m) => {
                most = most.max(m.parts.len());
                let note = m.remark().unwrap();
                assert!(
                    note.detail.contains("ends in the middle"),
                    "{}",
                    note.detail
                );
            }
            Err(e) => assert_eq!(e.key, "err_step_cut_off", "{}", e.detail),
        }
    }
    assert!(most > 0, "some of them hold a whole solid");
}

#[test]
fn a_file_without_a_unit_says_so_and_takes_the_one_asked_for() {
    let text = without_units(&two());
    for (unit, side) in [(LengthUnit::Mm, 10.0), (LengthUnit::Inch, 254.0)] {
        let how = Taking {
            unit,
            ..Taking::default()
        };
        let m = read_telling(text.as_bytes(), "a.stp", how, &|_| ()).unwrap();
        assert_eq!(volumes(&m)[0], f64::powi(side, 3).round());
        let note = m.remark().unwrap();
        assert_eq!(note.key, "note_step_lacking");
        let said = format!("taken as {}", unit.id());
        assert!(note.detail.contains(&said), "{}", note.detail);
        // The places are in it too.
        let far = &m.instances.iter().find(|i| i.name == "Large.1").unwrap();
        let x = far.placement.point(DVec3::ZERO).x;
        assert!((x - 10.0 * side).abs() < 1e-6, "{x}");
    }
    // One that says its unit keeps it.
    let how = Taking {
        unit: LengthUnit::Inch,
        ..Taking::default()
    };
    let m = read_telling(two().as_bytes(), "a.stp", how, &|_| ()).unwrap();
    assert_eq!((volumes(&m)[0], m.remark()), (1000.0, None));
}

#[test]
fn a_part_larger_than_the_program_handles_is_refused_with_its_size() {
    let one = |side: f64| {
        let model = out::Model {
            products: vec![cube("Hall", side)],
        };
        read(written(&model).as_bytes(), "a.stp")
    };
    assert!(one(9e5).is_ok());
    let e = one(5e6).unwrap_err();
    assert_eq!(e.key, "err_import_too_large");
    assert!(e.detail.contains("5 km"), "{}", e.detail);
}

#[test]
fn names_in_an_old_code_page_keep_their_letters() {
    let text = two().replace("'Small'", "'Geh#use'");
    let mut bytes = text.into_bytes();
    while let Some(k) = bytes.windows(4).position(|w| w == b"Geh#") {
        bytes[k + 3] = 0xe4;
    }
    let m = read(&bytes, "a.stp").unwrap();
    assert!(m.parts.iter().any(|p| p.name == "Geh\u{e4}use"));
}

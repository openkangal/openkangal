// SPDX-License-Identifier: AGPL-3.0-or-later
//! What holds for every part of the catalogue.

use super::choices;
use crate::catalogue::{all, complete, data, mass, shape};
use crate::family::Choice;
use crate::part::{Data, Matching};
use std::collections::BTreeSet;
use std::time::Instant;

/// What is wrong with a part, if anything.
fn fault(choice: &Choice) -> Option<String> {
    let made = match shape(choice) {
        Ok(made) => made,
        Err(e) => return Some(e.to_string()),
    };
    if !made.solid.is_closed() {
        return Some("not closed".into());
    }
    if let Err(e) = kangal_kernel::check_solid(&made.solid) {
        return Some(format!("{e:?}"));
    }
    let numbers: BTreeSet<u32> = made.faces.iter().copied().collect();
    if numbers.len() != made.solid.faces.len() {
        return Some("faces without a number of their own".into());
    }
    let positive = |d: Data| d.dimensions.iter().all(|d| d.value > 0.0);
    match (data(choice).map(positive), mass(choice)) {
        (Ok(true), Ok(mass)) if mass > 0.0 => None,
        (data, mass) => Some(format!("dimensions {data:?}, mass {mass:?}")),
    }
}

/// All parts are looked at before the test says which are wrong.
#[test]
fn every_size_is_a_closed_solid_with_its_data() {
    let mut wrong = Vec::new();
    for family in all() {
        let t = Instant::now();
        let list = choices(*family);
        for choice in &list {
            wrong.extend(fault(choice).map(|why| format!("{choice:?}: {why}")));
        }
        let each = t.elapsed() / list.len() as u32;
        println!("{}: {} parts, {each:?} each", family.about().id, list.len());
    }
    assert!(wrong.is_empty(), "{}", wrong.join("\n"));
}

/// References to faces survive a change of size. (Parts of a cut face, and
/// balls after the first one, have numbers from 10 000 on; their count may
/// change.)
#[test]
fn the_faces_keep_their_numbers_from_size_to_size() {
    for family in all() {
        let numbers = |c: &Choice| -> BTreeSet<u32> {
            {
                let made = shape(c).unwrap();
                made.faces.iter().copied().filter(|n| *n < 10_000).collect()
            }
        };
        let id = family.about().id;
        let sizes = family.sizes();
        let Some(first) = sizes.first() else { continue };
        let usual = numbers(&Choice::new(id, first));
        for size in &sizes {
            assert_eq!(numbers(&Choice::new(id, size)), usual, "{id} {size}");
        }
    }
}

#[test]
fn names_are_unique_and_symbols_to_check_exist() {
    let ids: BTreeSet<&str> = all().iter().map(|f| f.about().id).collect();
    assert_eq!(ids.len(), all().len());
    for family in all() {
        let about = family.about();
        assert!(!about.source.compared.is_empty(), "{}", about.id);
        let d = data(&Choice::new(about.id, "")).unwrap();
        assert!(d.designation.contains(about.standard), "{}", d.designation);
        for symbol in about.source.to_check {
            let known = d.dimension(symbol).is_some();
            // A corner radius of a section, a side other bars have.
            let of_another_form = ["r", "d", "b", "t"].contains(symbol);
            assert!(known || of_another_form, "{} {symbol}", about.id);
        }
    }
}

/// Every part named as a match can be made.
#[test]
fn the_matching_parts_exist() {
    for family in all() {
        for size in family.sizes() {
            let d = data(&Choice::new(family.about().id, size)).unwrap();
            for m in &d.matching {
                let (Matching::Washer(c) | Matching::Nut(c)) = m;
                complete(c).unwrap_or_else(|e| panic!("{} {size}: {e}", family.about().id));
            }
        }
    }
}

#[test]
fn a_choice_is_small_text_and_comes_back() {
    let c = Choice::new("hexagon_screw", "M8").long(30.0).class("10.9");
    let text = serde_json::to_string(&c).unwrap();
    assert_eq!(
        text,
        r#"{"family":"hexagon_screw","size":"M8","length":30.0,"class":"10.9"}"#
    );
    assert_eq!(serde_json::from_str::<Choice>(&text).unwrap(), c);
}

#[test]
fn a_wrong_choice_is_refused_in_words() {
    let said = |c: Choice| shape(&c).unwrap_err().to_string();
    assert_eq!(
        said(Choice::new("hexagon_screw", "M7")),
        "This part has no size M7"
    );
    assert_eq!(
        said(Choice::new("hexagon_screw", "M8").long(300.0)),
        "The length must be from 8 to 200 mm"
    );
    assert!(said(Choice::new("no_such", "M8")).contains("no_such"));
}

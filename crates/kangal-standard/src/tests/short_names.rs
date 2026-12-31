// SPDX-License-Identifier: AGPL-3.0-or-later
//! The short names of standard parts (docs/design/product-tree.md).

use crate::catalogue::all;
use crate::{data, is_designation, short_name, Choice};

#[test]
fn size_length_and_standard_are_enough() {
    let screw = Choice::new("socket_head_screw", "M3").long(10.0);
    assert_eq!(short_name(&screw).unwrap(), "M3x10 ISO 4762");
    let nut = Choice::new("hexagon_nut", "M8");
    assert_eq!(short_name(&nut).unwrap(), "M8 ISO 4032");
    // Another strength is not left out.
    let strong = screw.class("12.9");
    assert_eq!(short_name(&strong).unwrap(), "M3x10 ISO 4762 12.9");
    assert_eq!(short_name(&Choice::new("no_such_kind", "M3")), None);
}

#[test]
fn every_kind_has_one_that_is_shorter_than_its_designation() {
    for kind in all() {
        let about = kind.about();
        let choice = Choice::new(about.id, "");
        let short = short_name(&choice).expect("a known kind");
        let long = data(&choice).expect("the usual part").designation;
        println!("{short} | {long}");
        assert!(!short.is_empty() && !short.starts_with(' '), "{short}");
        let count = |text: &str| text.chars().count();
        assert!(count(&short) <= count(&long), "{short} | {long}");
        assert!(is_designation(&long, &choice), "{long}");
        assert!(!is_designation("SCR-001", &choice));
    }
}

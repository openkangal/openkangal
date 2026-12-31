// SPDX-License-Identifier: AGPL-3.0-or-later
//! Files that ask for more than they have (docs/design/import.md, "What a
//! file may ask for"): each is refused with a reason, in little memory.

use super::tests::file;
use super::*;

const MM: &str = "1H,,1H;,,,,,,,,,,,1.0,2,2HMM,,,,0.0001,,,,11;";

fn refused(entities: &[(u32, i32, &str)]) -> ImportError {
    read(&file(MM, entities), "a.igs").unwrap_err()
}

#[test]
fn a_net_of_two_large_counts_is_refused() {
    let many = ",0.".repeat(20_000);
    let e = refused(&[(128, 0, &format!("128,20000,20000,3,3,0,0,0,0,0{many};"))]);
    assert_eq!(e.key, "err_iges_bad_entity");
    assert!(e.detail.contains("20001 by 20001"), "{}", e.detail);
}

#[test]
fn a_degree_no_curve_has_is_refused() {
    let many = ",0.".repeat(2_000);
    let e = refused(&[(126, 0, &format!("126,900,800,0,0,1,0{many};"))]);
    assert!(e.detail.contains("the degree 800"), "{}", e.detail);
}

/// Ten curves, each of a thousand times the next one.
#[test]
fn curves_made_of_each_other_are_refused() {
    let of = |next: usize| format!("102,1000{};", format!(",{next}").repeat(1000));
    let texts: Vec<String> = (0..10).map(|k| of(2 * k + 3)).collect();
    let mut all: Vec<(u32, i32, &str)> = texts.iter().map(|t| (102, 0, t.as_str())).collect();
    all.push((110, 0, "110,0.,0.,0.,0.,0.,0.;"));
    let e = refused(&all);
    assert!(e.detail.contains("far more often"), "{}", e.detail);
}

/// A curve on a surface that is made of the curve; one that is its own
/// parameter curve.
#[test]
fn a_curve_that_stands_on_itself_is_refused() {
    refused(&[(142, 0, "142,0,3,1,0,0;"), (118, 0, "118,1,1,0,0;")]);
    let flat = "128,1,1,1,1,0,0,1,0,0,0.,0.,1.,1.,0.,0.,1.,1.,1.,1.,1.,1.,\
                0.,0.,0.,1.,0.,0.,0.,1.,0.,1.,1.,0.,0.,1.,0.,1.;";
    let e = refused(&[(142, 0, "142,0,3,1,0,0;"), (128, 0, flat)]);
    assert!(e.detail.contains("nested too deep"), "{}", e.detail);
}

#[test]
fn numbers_at_the_ends_of_their_range_are_refused() {
    let least = i64::MIN;
    refused(&[(102, 0, &format!("102,1,{least};"))]);
    let edges = format!("504,1,7,9,{least},9,{least};");
    refused(&[
        (510, 0, "510,3,1,1,5;"),
        (190, 0, "190,11,13;"),
        (508, 0, "508,1,0,15,1,1,0;"),
        (110, 0, "110,0.,0.,0.,1.,0.,0.;"),
        (502, 0, "502,1,0.,0.,0.;"),
        (116, 0, "116,0.,0.,0.;"),
        (123, 0, "123,0.,0.,1.;"),
        (504, 0, &edges),
    ]);
}

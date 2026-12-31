// SPDX-License-Identifier: AGPL-3.0-or-later
//! When the bending of a seam is called rough.

use super::rough_bending;

#[test]
fn elements_larger_than_the_throat_are_named() {
    // Averaged over two elements of 10 mm.
    let said = rough_bending(Some(20.0), 4.0).expect("rough");
    assert!(
        said.contains("10.0 mm") && said.contains("4.0 mm"),
        "{said}"
    );
    assert_eq!(rough_bending(Some(8.0), 4.0), None);
    assert_eq!(rough_bending(None, 4.0), None);
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Unit tests of the part-side surface texture helpers (base64).

use super::*;

#[test]
fn base64_round_trips() {
    for n in 0..20 {
        let bytes: Vec<u8> = (0..n).map(|i| (i * 37 + 5) as u8).collect();
        let text = base64_encode(&bytes);
        assert_eq!(text.len() % 4, 0);
        assert_eq!(base64_decode(&text).unwrap(), bytes);
    }
    assert_eq!(base64_encode(b"Man"), "TWFu");
    assert_eq!(base64_encode(b"Ma"), "TWE=");
    assert!(base64_decode("T*Fu").is_none());
}

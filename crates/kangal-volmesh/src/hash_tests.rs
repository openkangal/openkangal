// SPDX-License-Identifier: AGPL-3.0-or-later
//! Unit tests of `hash`.

use super::*;
use std::hash::BuildHasher;

#[test]
fn neighbouring_keys_spread_over_the_buckets() {
    // Both ends of the hash are used by the table: its low bits pick the
    // bucket, its high bits the tag.
    let build = BuildHasherDefault::<KeyHasher>::default();
    let (mut low, mut high) = (vec![0u32; 256], vec![0u32; 256]);
    let mut n = 0;
    for a in 0..40u32 {
        for b in a + 1..40 {
            for c in b + 1..40 {
                let h = build.hash_one([a, b, c]);
                low[(h & 255) as usize] += 1;
                high[(h >> 56) as usize] += 1;
                n += 1;
            }
        }
    }
    let mean = n / 256;
    for count in low.iter().chain(&high) {
        assert!(*count > mean / 3 && *count < mean * 3, "{count} of {mean}");
    }
}

#[test]
fn a_map_keeps_its_keys() {
    let mut m: HashMap<(u32, u32), u32> = HashMap::default();
    for i in 0..1000 {
        m.insert((i, i * 7 + 1), i);
    }
    assert_eq!(m.len(), 1000);
    assert!((0..1000).all(|i| m[&(i, i * 7 + 1)] == i));
}

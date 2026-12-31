// SPDX-License-Identifier: AGPL-3.0-or-later
//! A hash map keyed by the packed index of a grid cell or corner
//! (docs/design/large-documents.md, "Meshing"): one multiplication and a
//! shift mix the key. The maps are looked up, never iterated, so their order
//! does not reach a result.

use std::collections::HashMap;
use std::hash::{BuildHasherDefault, Hasher};

/// A map from packed grid indices.
pub(crate) type KeyMap<V> = HashMap<u64, V, BuildHasherDefault<KeyHasher>>;

/// A [`KeyMap`] with room for `n`.
pub(crate) fn key_map<V>(n: usize) -> KeyMap<V> {
    KeyMap::with_capacity_and_hasher(n, BuildHasherDefault::default())
}

/// Mixes one `u64`.
#[derive(Default)]
pub(crate) struct KeyHasher(u64);

impl Hasher for KeyHasher {
    fn write_u64(&mut self, x: u64) {
        let h = (self.0 ^ x).wrapping_mul(0x9E37_79B9_7F4A_7C15);
        self.0 = h ^ (h >> 32);
    }

    fn write(&mut self, bytes: &[u8]) {
        for &b in bytes {
            self.write_u64(u64::from(b));
        }
    }

    fn finish(&self) -> u64 {
        self.0
    }
}

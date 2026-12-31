// SPDX-License-Identifier: AGPL-3.0-or-later
//! The digest of a marched curve, worked out once for as long as the curve
//! lives (docs/design/long-operations.md, "What a face was found to be").
//!
//! Such a curve holds thousands of numbers, and each check, chart and set of
//! samples of an edge asks for its digest anew. Edges share the curve, so the
//! digest is kept by where it lies in memory. The weak reference beside it
//! makes that safe: while it is there the place is not used for another curve,
//! and the curve cannot be changed in place.

use super::marched::MarchedCurve;
use crate::recent::Digest;
use std::collections::HashMap;
use std::sync::{Arc, Mutex, Weak};

type Known = HashMap<usize, (Weak<MarchedCurve>, u128)>;

static KNOWN: Mutex<Option<Known>> = Mutex::new(None);

/// The curves that are gone are dropped when there are this many.
const MANY: usize = 1 << 14;

pub(crate) fn digest(curve: &Arc<MarchedCurve>) -> u128 {
    let place = Arc::as_ptr(curve) as usize;
    let known = |held: &Option<Known>| Some(held.as_ref()?.get(&place)?.1);
    // After a panic elsewhere nothing is kept any more.
    if let Some(key) = KNOWN.lock().ok().and_then(|held| known(&held)) {
        return key;
    }
    let mut d = Digest::new();
    d.marched(curve);
    let key = d.key();
    if let Ok(mut held) = KNOWN.lock() {
        let held = held.get_or_insert_with(HashMap::new);
        if held.len() >= MANY {
            held.retain(|_, (curve, _)| curve.strong_count() > 0);
        }
        if held.len() < MANY {
            held.insert(place, (Arc::downgrade(curve), key));
        }
    }
    key
}

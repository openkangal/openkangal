// SPDX-License-Identifier: AGPL-3.0-or-later

//! The free curve of one set of spline values, built once and shared by all
//! equations on it (docs/design/spline.md, "Offset"). The central
//! differences of the solver ask for the same few value sets over and over:
//! an offset copy has hundreds of equations on one source.

use std::collections::HashMap;
use std::sync::{Arc, Mutex};

use super::free_curve::from_values;
use crate::curve_offset::FreeCurve;
use crate::sketch::SketchEntity;

/// Enough for the value sets of one solver step of a large spline.
const KEPT: usize = 1024;

thread_local! {
    /// Curves built on this thread, for the tests that bound the work.
    #[doc(hidden)]
    pub static BUILT: std::cell::Cell<usize> = const { std::cell::Cell::new(0) };
}

/// The curves of one source spline, by its values.
pub(super) struct CurveCache {
    template: SketchEntity,
    curves: Mutex<HashMap<Vec<u64>, Option<Arc<FreeCurve>>>>,
}

impl CurveCache {
    pub(super) fn new(template: SketchEntity) -> Arc<CurveCache> {
        Arc::new(CurveCache {
            template,
            curves: Mutex::default(),
        })
    }

    /// The curve through `values`.
    pub(super) fn get(&self, values: &[f64]) -> Option<Arc<FreeCurve>> {
        let key: Vec<u64> = values.iter().map(|v| v.to_bits()).collect();
        let mut curves = self.curves.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(curve) = curves.get(&key) {
            return curve.clone();
        }
        BUILT.with(|b| b.set(b.get() + 1));
        let curve = from_values(&self.template, values).map(Arc::new);
        if curves.len() >= KEPT {
            curves.clear();
        }
        curves.insert(key, curve.clone());
        curve
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the Sweep, Multi-sections Surface and Develop dialogs tell of the
//! sheet they show (docs/design/surface-options.md §23,
//! docs/design/ducts-and-edits.md §1, §3).

use super::form::row;
use crate::command::{number_text, Field, FieldValue, Legend, Overlay, Shaded, Unit};
use crate::commands::surface_analysis::ramp;
use crate::gsd_surface::Folds;
use crate::units::Quantity;
use kangal_kernel::develop::stretch::{FlatSkin, Stretched, MUCH};
use kangal_kernel::gsd_surface::{Fold, Lightened};
use std::sync::Arc;

/// The colour of a stretch the profile folds along.
pub(super) const FOLD: [u8; 3] = [210, 40, 40];

fn length(key: &'static str, value: f64) -> Field {
    row(
        key,
        FieldValue::Reading {
            value,
            unit: Unit::Length,
            approx: false,
        },
    )
}

/// The control points before and after, and how far the sheet may have moved.
pub(super) fn light(l: &Lightened) -> Vec<Field> {
    vec![
        row("f_gsd_lighter_before", FieldValue::Count(l.before)),
        row("f_gsd_lighter_after", FieldValue::Count(l.after)),
        length("f_gsd_lighter_bound", l.bound),
    ]
}

/// How many folds there are, the radius the path has at the worst and the one
/// it needs there.
pub(super) fn folds(all: &[Fold]) -> Vec<Field> {
    let short = |f: &Fold| f.needs - f.has;
    let Some(worst) = all.iter().max_by(|a, b| short(a).total_cmp(&short(b))) else {
        return Vec::new();
    };
    vec![
        row("f_gsd_sweep_folds", FieldValue::Count(all.len())),
        length("f_gsd_sweep_fold_has", worst.has),
        length("f_gsd_sweep_fold_needs", worst.needs),
    ]
}

/// The folds of a sheet of flat pieces and their sharpest angle.
pub(super) fn bent(f: &Folds) -> Vec<Field> {
    let sharpest = FieldValue::Reading {
        value: f.sharpest,
        unit: Unit::Angle,
        approx: false,
    };
    vec![
        row("f_gsd_ms_folds", FieldValue::Count(f.count)),
        row("f_gsd_ms_sharpest", sharpest),
    ]
}

/// The change of length left when a surface is laid flat, in per cent.
pub(super) fn stretched(s: &Stretched) -> Vec<Field> {
    let share = |key, v: f64| {
        let value = FieldValue::Reading {
            value: 100.0 * v,
            unit: Unit::Of(Quantity::Real),
            approx: true,
        };
        row(key, value)
    };
    let mut rows = vec![
        share("f_develop_least", s.least),
        share("f_develop_most", s.most),
        share("f_develop_mean", s.mean),
        share("f_develop_area", s.area[1] / s.area[0] - 1.0),
    ];
    if s.most.max(-s.least) > MUCH {
        rows.push(row("f_develop_much", FieldValue::Info("info_develop_much")));
    }
    rows
}

/// Steps of colour to each side of no change.
const BANDS: i32 = 4;

/// The change of length in colours: red longer when flat, blue shorter.
pub(super) fn stretch_picture(skin: &FlatSkin) -> Overlay {
    let s = &skin.stretched;
    let most = s.most.max(-s.least).max(1e-4);
    let colour = |e: f64| ramp(0.5 + 0.5 * e / most);
    let shaded: Vec<Shaded> = (skin.shares()).map(|(p, e)| (p, e.map(colour))).collect();
    let level = |k: i32| most * f64::from(k) / f64::from(BANDS);
    Overlay {
        shaded: Arc::new(shaded),
        legend: Some(Legend {
            title: "Longer when flat (%)".into(),
            bands: (-BANDS..BANDS)
                .map(|k| colour(0.5 * (level(k) + level(k + 1))))
                .collect(),
            labels: (-BANDS..=BANDS)
                .map(|k| number_text(100.0 * level(k), 2))
                .collect(),
        }),
        ..Overlay::default()
    }
}

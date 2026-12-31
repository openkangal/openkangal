// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers and fields a drop or an impact gives to other studies, tables
//! and design loops (docs/design/impact-cases.md, "Results").

use super::gives::{list, one, Gives};
use super::{ImpactValues, Shielding, Shown, Values};
use crate::units::Quantity;

/// Nothing when the numbers broke down.
fn of(v: &Values, read: fn(&ImpactValues) -> Option<f64>) -> Vec<f64> {
    match v {
        Values::Impact(v) if !v.broke_down() => read(v).into_iter().collect(),
        _ => Vec::new(),
    }
}

/// Nothing when no shield was reached, or the numbers broke down.
fn of_shields(v: &Values, read: fn(&Shielding) -> f64) -> Vec<f64> {
    match v {
        Values::Impact(v) if !v.broke_down() => v.shield.iter().map(read).collect(),
        _ => Vec::new(),
    }
}

pub(super) const OF_IMPACT: Gives = Gives {
    numbers: &[
        one(
            "max_von_mises",
            "ana_max_von_mises",
            Quantity::Pressure,
            |v| of(v, |v| Some(v.von_mises.value)),
        ),
        one(
            "plastic_strain",
            "ana_plastic_strain",
            Quantity::Real,
            |v| of(v, |v| Some(v.plastic_strain().value)),
        ),
        one("blow_force", "ana_floor_force", Quantity::Force, |v| {
            of(v, |v| Some(v.hardest().force))
        }),
        // What a turning body let go has no one way back.
        one("rebound", "ana_rebound", Quantity::Real, |v| {
            of(v, |v| v.left.is_none().then_some(v.rebound))
        }),
        one("broken", "ana_broken", Quantity::Real, |v| {
            of(v, |v| Some(v.broken))
        }),
        // 0 to 3: held, bulged, torn, through.
        one("shield_state", "ana_shield_state", Quantity::Real, |v| {
            of_shields(v, |s| f64::from(s.verdict() as u8))
        }),
        one("shield_bulge", "ana_shield_bulge", Quantity::Length, |v| {
            of_shields(v, Shielding::bulge)
        }),
        one("shield_strain", "ana_shield_strain", Quantity::Real, |v| {
            of_shields(v, Shielding::strain)
        }),
        // 0 while all are closed.
        one("shield_hole", "ana_shield_hole", Quantity::Area, |v| {
            of_shields(v, |s| s.hole().map_or(0.0, |h| h.area))
        }),
        one("shield_taken", "ana_shield_taken", Quantity::Energy, |v| {
            of_shields(v, Shielding::taken)
        }),
        one(
            "unbalance_left",
            "ana_unbalance_left",
            Quantity::Real,
            |v| of(v, |v| v.left.map(|l| l.amount())),
        ),
        one("pull_left", "ana_pull_left", Quantity::Force, |v| {
            of(v, |v| v.left.map(|l| l.force()))
        }),
        // Over the time, evenly.
        list("forces", "ana_floor_forces", Quantity::Force, |v| match v {
            Values::Impact(v) if !v.broke_down() => v.history.iter().map(|p| p.force).collect(),
            _ => Vec::new(),
        }),
    ],
    fields: &[Shown::VonMises, Shown::Displacement, Shown::PlasticStrain],
    step: Some(("ana_moment_ms", Quantity::Real)),
};

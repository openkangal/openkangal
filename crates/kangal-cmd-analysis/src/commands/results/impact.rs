// SPDX-License-Identifier: AGPL-3.0-or-later
//! The numbers of a drop or an impact in Results
//! (docs/design/impact-cases.md).

use super::numbers::push_table;
use super::Results;
use crate::analysis::ImpactValues;
use crate::blow_words::{energy_off, left_text, shield_text, LEFT, SHIELD};
use crate::command::{Field, FieldValue};
use crate::i18n::tr;
use crate::room_tables::OVER_TIME;
use crate::units::Quantity as Q;

/// The kept moments; the picture is of the chosen one.
pub(super) const BLOW_MOMENTS: &str = "f_ana_blow_moments";
/// How each shield came out of it.
pub(super) const SHIELDS: &str = "f_ana_shields";
/// How hard the shaft bearings were pushed.
pub(super) const BEARINGS: &str = "f_ana_pushed_bearings";
pub(super) const ENERGIES: &str = "f_ana_energies";
pub(super) const FORCES: &str = "f_ana_blow_forces";

impl Results {
    pub(super) fn impact_rows(&self, v: &ImpactValues, out: &mut Vec<Field>) {
        let text = |key| Field {
            key,
            value: FieldValue::Text,
        };
        if v.ended.is_some() {
            out.push(text("f_ana_ended"));
        }
        // What the end of the run would say is no answer when it broke down.
        let usable = !v.broke_down();
        if usable && v.shield.is_some() {
            out.extend(SHIELD.map(text));
            push_table(out, SHIELDS, &self.tables.shields, None);
        }
        for key in [
            "f_ana_hit_with",
            "f_ana_blow_stress",
            "f_ana_plastic_most",
            "f_ana_blow_force",
        ] {
            out.push(text(key));
        }
        if v.hardest_filtered().is_some() {
            out.push(text("f_ana_blow_filtered"));
        }
        if v.contact.is_some() {
            out.push(text("f_ana_touches"));
        }
        out.push(text("f_ana_energy_taken"));
        if usable && v.left.is_none() {
            out.push(text("f_ana_rebound"));
        }
        if v.broken > 0.0 {
            out.push(text("f_ana_broken"));
        }
        if usable && v.left.is_some() {
            out.extend(LEFT.map(text));
        }
        if usable && !v.bearings.is_empty() {
            push_table(out, BEARINGS, &self.tables.pushed, None);
        }
        if v.quality.is_some() {
            out.push(text("f_ana_blow_trust"));
            out.push(text("f_ana_blow_balance"));
        }
        let step = Some(self.picture.step);
        push_table(out, BLOW_MOMENTS, &self.tables.modes, step);
        let rooms = self.tables.rooms.is_some().then_some(OVER_TIME);
        out.extend(
            [FORCES, ENERGIES]
                .into_iter()
                .chain(rooms)
                .map(|key| Field {
                    key,
                    value: FieldValue::Chart,
                }),
        );
    }

    pub(super) fn impact_text(&self, key: &str, v: &ImpactValues) -> String {
        let f = &self.format;
        let number = |v| f.result_number(Q::Real, v);
        let percent = |part: f64| format!("{} %", number(100.0 * part));
        let at = |value: String, ms: f64| format!("{value} ({} ms)", number(ms));
        match key {
            "f_ana_ended" => v.ended.clone().unwrap_or_default(),
            "f_ana_hit_with" => {
                let energy = f.result(Q::Energy, v.energy());
                format!("{} m/s, {energy}", number(v.speed))
            }
            "f_ana_blow_stress" => at(f.result(Q::Pressure, v.von_mises.value), v.stressed_at),
            "f_ana_plastic_most" => percent(v.plastic_strain().value),
            "f_ana_blow_force" => {
                let hardest = v.hardest();
                at(f.result(Q::Force, hardest.force), hardest.time)
            }
            "f_ana_blow_filtered" => (v.hardest_filtered())
                .map(|[force, ms]| at(f.result(Q::Force, force), ms))
                .unwrap_or_default(),
            "f_ana_touches" => (v.contact)
                .map(|[from, to]| format!("{} - {} ms", number(from), number(to)))
                .unwrap_or_default(),
            "f_ana_energy_taken" => percent(v.taken()),
            "f_ana_rebound" => percent(v.rebound),
            "f_ana_broken" => percent(v.broken),
            "f_ana_blow_trust" => (v.quality.as_ref())
                .map(|q| tr(self.lang, q.trust.key()).to_owned())
                .unwrap_or_default(),
            "f_ana_blow_balance" => (v.quality.as_ref())
                .map(|q| energy_off(q, f, self.lang))
                .unwrap_or_default(),
            key => {
                let shield = (v.shield.as_ref()).and_then(|s| shield_text(key, s, f, self.lang));
                let left = || v.left.and_then(|l| left_text(key, &l, f));
                shield.or_else(left).unwrap_or_default()
            }
        }
    }
}

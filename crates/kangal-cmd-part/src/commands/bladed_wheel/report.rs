// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the sizing of a wheel says in the dialog: its figures as read-only
//! rows, the limits it passes and why it fails in words.

use crate::bladed_wheel::turbo::duty::{Figure, Sized};
use crate::bladed_wheel::turbo::sizing::{Limit, SizingError, Warning};
use crate::command::{Field, FieldValue, Unit};
use crate::i18n::{tr, Lang};
use crate::units::Quantity;

/// The figures as rows; estimates carry the sign of an approximate value.
pub(super) fn figures(s: &Sized) -> Vec<Field> {
    s.figures
        .iter()
        .map(|&(figure, value)| {
            // No more digits than an estimate deserves.
            let value = rounded(value, if figure == Figure::Speed { 5 } else { 4 });
            let read = |unit: Unit, approx: bool| FieldValue::Reading {
                value,
                unit,
                approx,
            };
            let plain = Unit::Of(Quantity::Real);
            let (key, value) = match figure {
                Figure::Efficiency => ("f_bw_efficiency", read(plain, true)),
                Figure::Power => ("f_bw_shaft_power", read(plain, true)),
                Figure::Speed => ("f_bw_rpm", read(plain, false)),
                Figure::TipSpeed => ("f_bw_tip_speed", read(plain, false)),
                Figure::OutletTemperature => ("f_bw_outlet_temperature", read(plain, true)),
                Figure::SlipFactor => ("f_bw_slip", read(plain, true)),
                Figure::Loading => ("f_bw_work_number", read(plain, false)),
                Figure::Reaction => ("f_bw_reaction", read(plain, false)),
                Figure::SpecificSpeed => ("f_bw_specific_speed", read(plain, false)),
                Figure::SuctionNeed => ("f_bw_suction_need", read(plain, true)),
                Figure::DiffuserInlet => ("f_bw_diffuser_inlet", read(Unit::Length, false)),
                Figure::DiffuserOutlet => ("f_bw_diffuser_outlet", read(Unit::Length, false)),
                Figure::DiffuserVanes => ("f_bw_diffuser_vanes", FieldValue::Count(value as usize)),
                Figure::DiffuserAngle => ("f_bw_diffuser_angle", read(Unit::Angle, false)),
                Figure::Partners => ("f_bw_partners", FieldValue::Count(value as usize)),
            };
            Field { key, value }
        })
        .collect()
}

/// `v` with `digits` digits that count.
pub(in crate::commands) fn rounded(v: f64, digits: i32) -> f64 {
    if v == 0.0 || !v.is_finite() {
        return v;
    }
    let step = 10f64.powi(v.abs().log10().floor() as i32 + 1 - digits);
    (v / step).round() * step
}

/// How many figures stand before the refinements: what a designer looks at
/// first (efficiency, power, speed).
pub(super) const SHOWN: usize = 3;

pub(in crate::commands) fn sizing_error(e: SizingError) -> &'static str {
    match e {
        SizingError::BadInput(_) => "err_bw_duty",
        SizingError::Choked => "err_bw_choked",
        SizingError::NoWork => "err_bw_no_work",
    }
}

fn words(limit: Limit) -> &'static str {
    match limit {
        Limit::TipSpeed => "w_bw_tip_speed",
        Limit::InletMach => "w_bw_inlet_mach",
        Limit::OutletMach => "w_bw_outlet_mach",
        Limit::Slowing => "w_bw_slowing",
        Limit::Diffusion => "w_bw_diffusion",
        Limit::Choking => "w_bw_choking",
        Limit::Loading => "w_bw_loading",
        Limit::HubReaction => "w_bw_hub_reaction",
        Limit::BladePull => "w_bw_blade_pull",
        Limit::Width => "w_bw_width",
        Limit::Eye => "w_bw_eye",
        Limit::Cavitation => "w_bw_cavitation",
        Limit::SpeedNumber => "w_bw_speed_number",
    }
}

fn sentence(w: &Warning, lang: Lang) -> String {
    let number = |v: f64| crate::command::number_text(v, if v.abs() >= 100.0 { 0 } else { 2 });
    let sign = if w.value > w.allowed { ">" } else { "<" };
    format!(
        "{} ({} {sign} {})",
        tr(lang, words(w.limit)),
        number(w.value),
        number(w.allowed)
    )
}

/// The limits the sized wheel passes, a sentence each.
pub(in crate::commands) fn warnings(s: &Sized, lang: Lang) -> String {
    let all: Vec<String> = s.warnings.iter().map(|w| sentence(w, lang)).collect();
    all.join("; ")
}

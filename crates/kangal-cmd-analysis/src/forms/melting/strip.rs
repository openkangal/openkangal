// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two metals printed one on the other that cool together.

use super::refuse;
use crate::analysis::{FormCell, FormValues, Settings, Weight, MELTING};
use crate::forms::cell::warmth::growth;
use crate::material::Material;
use kangal_additive::formula::{Ply, Strip};
use kangal_analysis::AnalysisError;

const PLACES: [&str; 4] = [
    "Lower metal, below",
    "Lower metal, at the joint",
    "Upper metal, at the joint",
    "Upper metal, on top",
];

pub(super) fn of(s: &Settings, m: &Material) -> Result<FormValues, AnalysisError> {
    let grows = growth(m).ok_or_else(|| {
        refuse(format!(
            "{} does not say how much it grows when it gets warmer",
            m.name
        ))
    })?;
    let cools = s.get("cools");
    let own = Strip([
        Ply {
            young: m.young_modulus,
            grows: -cools * grows,
            thick: s.get("below"),
        },
        Ply {
            young: s.get("young"),
            grows: -cools * 1e-6 * s.get("grows"),
            thick: s.get("above"),
        },
    ]);
    let own = own
        .bowed()
        .ok_or_else(|| refuse(format!("{} has no stiffness", m.name)))?;
    let most = own.stress.iter().fold(0.0f64, |a, v| a.max(v.abs()));
    let row = |(name, stress): (&str, &f64)| {
        vec![FormCell::from(name.to_owned()), FormCell::from(*stress)]
    };
    let rise = own.rise(s.get("length"));
    let side = match own.curve {
        c if c > 0.0 => "its upper side becomes hollow",
        c if c < 0.0 => "its lower side becomes hollow",
        _ => "it stays straight",
    };
    let values = FormValues::of(&MELTING)
        .number("rise", rise)
        .number("stress", most)
        .table(
            "stress",
            PLACES.into_iter().zip(&own.stress).map(row).collect(),
        )
        .say(
            Weight::Note,
            format!(
                "Free to move, a strip of {:.0} mm bows by {rise:.3} mm: {side}.",
                s.get("length")
            ),
        );
    let below = own.stress[..2].iter().fold(0.0f64, |a, v| a.max(v.abs()));
    let values = match m.yield_strength > 0.0 && below > m.yield_strength {
        true => values.say(
            Weight::Warning,
            format!(
                "{} would yield: its stress of {below:.0} MPa is over its strength of {:.0} MPa. \
                 The real strip bows differently.",
                m.name, m.yield_strength
            ),
        ),
        false => values,
    };
    Ok(values.say(
        Weight::Note,
        "A narrow strip, elastic, with both metals joined and even in themselves: the zone where \
         they mix is left out, and a wide plate has higher stresses. Compare the stress of the \
         upper metal with its own strength.",
    ))
}

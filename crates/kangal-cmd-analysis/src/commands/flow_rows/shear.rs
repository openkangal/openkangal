// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a liquid whose viscosity follows its shear: only of own values.

use super::{number, row};
use crate::analysis::{FlowHeat, FlowShear, Flowing, Medium, ShearLaw};
use crate::command::{Field, FieldValue};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity};

const LAW: &str = "f_ana_flow_shear";
/// None, and then as [`ShearLaw::ALL`].
const LAWS: &[&str] = &[
    "ana_shear_none",
    "ana_shear_powers",
    "ana_shear_melt",
    "ana_shear_between",
];
const EXPONENT: &str = "f_ana_shear_exponent";
const FACTOR: &str = "f_ana_shear_factor";
const YIELDS: &str = "f_ana_shear_yields";
const SLOWEST: &str = "f_ana_shear_slowest";
const REST: &str = "f_ana_shear_rest";
const LIMIT: &str = "f_ana_shear_limit";
const FAST: &str = "f_ana_shear_fast";
const TIME: &str = "f_ana_shear_time";
const HALVES: &str = "f_ana_shear_halves";

fn asked(law: ShearLaw) -> &'static [&'static str] {
    match law {
        ShearLaw::Powers => &[FACTOR, EXPONENT, YIELDS, SLOWEST],
        ShearLaw::Melt => &[REST, LIMIT, EXPONENT],
        ShearLaw::Between => &[REST, FAST, TIME, EXPONENT],
    }
}

fn number_of<'a>(own: &'a mut FlowShear, key: &str) -> Option<&'a mut f64> {
    Some(match key {
        EXPONENT => &mut own.exponent,
        FACTOR => &mut own.factor,
        YIELDS => &mut own.yields,
        SLOWEST => &mut own.slowest,
        REST => &mut own.rest,
        LIMIT => &mut own.limit,
        FAST => &mut own.fast,
        TIME => &mut own.time,
        HALVES => &mut own.halves,
        _ => return None,
    })
}

fn numbers(own: &Flowing, shear: FlowShear) -> Vec<(&'static str, f64)> {
    let warm = own.heat != FlowHeat::None;
    let keys = asked(shear.law).iter().copied();
    let mut shear = shear;
    // A liquid that only thickens has no viscosity at rest to end.
    let ends = shear.exponent < 1.0 || shear.yields > 0.0;
    keys.filter(|key| *key != SLOWEST || ends)
        .chain(warm.then_some(HALVES))
        .filter_map(|key| number_of(&mut shear, key).map(|v| (key, *v)))
        .collect()
}

pub(super) fn rows(own: &Flowing, out: &mut Vec<Field>) {
    let shear = own.sheared();
    let selected = shear.map_or(0, |s| 1 + s.law as usize);
    let options = LAWS;
    out.push(row(LAW, FieldValue::Choice { options, selected }));
    if let Some(s) = shear {
        out.extend(numbers(own, s).into_iter().map(|(key, v)| number(key, v)));
    }
}

/// Takes `value` of row `key`, when it is one of these.
pub(super) fn set(own: &mut Flowing, key: &str, value: FieldValue) {
    if !matches!(own.medium, Medium::Own(_)) {
        return;
    }
    match value {
        FieldValue::Choice { selected, .. } if key == LAW => {
            let law = selected.checked_sub(1).and_then(|i| ShearLaw::ALL.get(i));
            own.shear = law.map(|law| {
                let mut new = FlowShear {
                    law: *law,
                    ..own.shear.unwrap_or(FlowShear::USUAL)
                };
                let [least, most] = new.exponents();
                new.exponent = new.exponent.clamp(least, most);
                new
            });
        }
        FieldValue::Number(v) => {
            let Some(mut new) = own.shear else { return };
            if let Some(place) = number_of(&mut new, key) {
                *place = v;
                own.shear = Some(new).filter(FlowShear::is_usable).or(own.shear);
            }
        }
        _ => {}
    }
}

pub(super) fn said(
    own: &Flowing,
    f: &NumberFormat,
    lang: Lang,
    out: &mut Vec<(&'static str, String)>,
) {
    let Some(s) = own.sheared() else { return };
    out.push((LAW, tr(lang, LAWS[1 + s.law as usize]).to_owned()));
    let all = numbers(own, s).into_iter();
    out.extend(all.map(|(key, v)| (key, f.result_number(Quantity::Real, v))));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::OwnFluid;

    fn keys(own: &Flowing) -> Vec<&'static str> {
        let mut out = Vec::new();
        rows(own, &mut out);
        out.iter().map(|f| f.key).collect()
    }

    #[test]
    fn a_law_asks_for_its_own_numbers() {
        let mut own = Flowing {
            medium: Medium::Own(OwnFluid::USUAL),
            ..Flowing::USUAL
        };
        assert_eq!(keys(&own), [LAW]);
        let law = |selected| FieldValue::Choice {
            options: LAWS,
            selected,
        };
        set(&mut own, LAW, law(1));
        assert_eq!(keys(&own), [LAW, FACTOR, EXPONENT, YIELDS, SLOWEST]);
        set(&mut own, EXPONENT, FieldValue::Number(1.4));
        set(&mut own, YIELDS, FieldValue::Number(-1.0));
        assert_eq!(own.shear.map(|s| (s.exponent, s.yields)), Some((1.4, 0.0)));
        assert!(!keys(&own).contains(&SLOWEST));
        // A melt never thickens.
        set(&mut own, LAW, law(2));
        assert_eq!(own.shear.map(|s| s.exponent), Some(1.0));
        own.heat = FlowHeat::Carried;
        assert_eq!(keys(&own), [LAW, REST, LIMIT, EXPONENT, HALVES]);
        set(&mut own, LAW, law(0));
        assert_eq!(own.shear, None);
    }
}

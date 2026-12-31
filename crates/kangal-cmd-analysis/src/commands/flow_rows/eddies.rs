// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of how the turbulence of a flow is told (docs/design/flow-turbulence.md): only
//! those that count for the rest that is chosen.

use super::{number, row};
use crate::analysis::{FlowEddies, FlowFollowed, FlowModel, FlowTuning, Flowing};
use crate::command::{Field, FieldValue};
use crate::i18n::{tr, Lang};
use crate::units::{NumberFormat, Quantity};

const MODEL: &str = "f_ana_flow_model";
/// In the order of [`FlowTuning::values`].
pub(super) const FACTORS: [&str; 4] = [
    "f_ana_flow_tune_leaves",
    "f_ana_flow_tune_heat",
    "f_ana_flow_tune_mixes",
    "f_ana_flow_tune_jets",
];
/// In the order of [`Flowing::takes_corrections`].
const CORRECTIONS: [&str; 3] = [
    "f_ana_flow_bends",
    "f_ana_flow_corners",
    "f_ana_flow_warm_layers",
];
pub(super) const SMALL: &str = "f_ana_flow_eddies_small";
const LONG: &str = "f_ana_flow_eddies_long";
const SEED: &str = "f_ana_flow_eddies_seed";
const COMPARED: &str = "f_ana_flow_compared";

fn corrections(of: &FlowEddies) -> [bool; 3] {
    [of.bends, of.corners, of.warm_layers]
}

pub(super) fn rows(own: &Flowing, out: &mut Vec<Field>) {
    if !own.may_swirl() {
        return;
    }
    let (eddies, model) = (&own.eddies, own.model_used());
    out.push(row(
        MODEL,
        FieldValue::Choice {
            // To follow eddies stands last.
            options: match own.takes_followed() {
                true => FlowModel::KEYS,
                false => &FlowModel::KEYS[..FlowModel::KEYS.len() - 1],
            },
            selected: model.index(),
        },
    ));
    if let FlowModel::Followed(f) = model {
        let [min, max] = FlowFollowed::SEED.map(i64::from);
        let value = f.seed.into();
        out.extend([
            number(SMALL, f.small),
            row(LONG, FieldValue::Length(f.long)),
            row(SEED, FieldValue::Integer { value, min, max }),
        ]);
    }
    if let FlowModel::Tunable(t) = model {
        let all = FACTORS.into_iter().zip(t.values());
        out.extend(all.map(|(key, v)| number(key, v)));
    }
    let all = CORRECTIONS.into_iter().zip(corrections(eddies));
    let shown = all.zip(own.takes_corrections()).filter(|(_, takes)| *takes);
    out.extend(shown.map(|((key, on), _)| row(key, FieldValue::Bool(on))));
    if own.takes_comparing() {
        out.push(row(COMPARED, FieldValue::Bool(eddies.compared)));
    }
}

/// Takes `value` of row `key`, when it is one of these.
pub(super) fn set(own: &mut Flowing, key: &str, value: FieldValue) {
    let own = &mut own.eddies;
    match value {
        FieldValue::Choice { selected, .. } if key == MODEL => {
            // The factors stay while the model does.
            if selected != own.model.index() {
                own.model = FlowModel::ALL.get(selected).copied().unwrap_or(own.model);
            }
        }
        FieldValue::Bool(on) if key == COMPARED => own.compared = on,
        FieldValue::Bool(on) => {
            let all = [&mut own.bends, &mut own.corners, &mut own.warm_layers];
            if let Some(at) = CORRECTIONS.iter().position(|k| *k == key) {
                *all[at] = on;
            }
        }
        FieldValue::Length(v) if key == LONG => {
            if let (FlowModel::Followed(f), true) = (&mut own.model, v >= 0.0 && v.is_finite()) {
                f.long = v;
            }
        }
        FieldValue::Integer { value, .. } if key == SEED => {
            let [least, most] = FlowFollowed::SEED.map(i64::from);
            if let FlowModel::Followed(f) = &mut own.model {
                f.seed = value.clamp(least, most) as u32;
            }
        }
        FieldValue::Number(v) if key == SMALL => {
            let [least, most] = FlowFollowed::SMALL;
            if let (FlowModel::Followed(f), true) = (&mut own.model, v.is_finite()) {
                f.small = v.clamp(least, most);
            }
        }
        FieldValue::Number(v) => {
            let at = FACTORS.iter().position(|k| *k == key);
            if let (Some(at), FlowModel::Tunable(t)) = (at, &mut own.model) {
                let [least, most] = FlowTuning::RANGES[at];
                if v.is_finite() {
                    *t.values_mut()[at] = v.clamp(least, most);
                }
            }
        }
        _ => {}
    }
}

/// What is not as usual, for the report.
pub(super) fn said(
    own: &Flowing,
    f: &NumberFormat,
    lang: Lang,
    out: &mut Vec<(&'static str, String)>,
) {
    if !own.may_swirl() {
        return;
    }
    let used = own.eddies_used();
    let word = |key: &str| tr(lang, key).to_owned();
    if used.model != FlowModel::Usual {
        out.push((MODEL, word(FlowModel::KEYS[used.model.index()])));
    }
    if let FlowModel::Followed(e) = used.model {
        out.push((SMALL, f.result_number(Quantity::Real, e.small)));
        if e.long > 0.0 {
            out.push((LONG, f.result(Quantity::Length, e.long)));
        }
        out.push((SEED, e.seed.to_string()));
    }
    if let FlowModel::Tunable(t) = used.model {
        let all = FACTORS.into_iter().zip(t.values());
        out.extend(all.map(|(key, v)| (key, f.result_number(Quantity::Real, v))));
    }
    let on = CORRECTIONS.into_iter().zip(corrections(&used));
    let on = on.chain([(COMPARED, used.compared)]).filter(|(_, on)| *on);
    out.extend(on.map(|(key, _)| (key, word("ana_yes"))));
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{FlowHeat, FlowOverTime, Swirls};

    fn keys(own: &Flowing) -> Vec<&'static str> {
        let mut out = Vec::new();
        rows(own, &mut out);
        out.iter().map(|f| f.key).collect()
    }

    #[test]
    fn only_what_counts_is_asked_for() {
        let mut own = Flowing::USUAL;
        assert_eq!(
            keys(&own),
            [MODEL, CORRECTIONS[0], CORRECTIONS[1], COMPARED]
        );
        own.heat = FlowHeat::Rising;
        assert!(keys(&own).contains(&CORRECTIONS[2]));
        own.eddies.model = FlowModel::Quick;
        assert!(!keys(&own).contains(&CORRECTIONS[2]));
        own.eddies.model = FlowModel::ALL[2];
        assert!(FACTORS.iter().all(|k| keys(&own).contains(k)));
        own.eddies.model = FlowModel::Stresses;
        own.time = Some(FlowOverTime::USUAL);
        assert_eq!(keys(&own), [MODEL]);
        own.swirls = Swirls::Laminar;
        assert!(keys(&own).is_empty());
    }

    /// Eddies are followed over time only; without it the usual equations stand in.
    #[test]
    fn eddies_are_followed_over_time_only() {
        let options = |own: &Flowing| {
            let mut out = Vec::new();
            rows(own, &mut out);
            match out[0].value {
                FieldValue::Choice { options, selected } => (options.len(), selected),
                other => panic!("{other:?}"),
            }
        };
        let mut own = Flowing::USUAL;
        assert_eq!(options(&own), (4, 0));
        own.time = Some(FlowOverTime::USUAL);
        own.eddies.model = FlowModel::ALL[4];
        assert_eq!(options(&own), (5, 4));
        assert_eq!(keys(&own), [MODEL, SMALL, LONG, SEED]);
        set(&mut own, LONG, FieldValue::Length(5.0));
        own.heat = FlowHeat::Carried;
        assert_eq!(options(&own), (4, 0));
        assert!(own.eddies_used().model == FlowModel::Usual);
        own.heat = FlowHeat::None;
        let FlowModel::Followed(f) = own.eddies_used().model else {
            panic!("{:?}", own.eddies)
        };
        assert_eq!(f.long, 5.0);
    }

    /// A switch that is out of sight does nothing, and is on again when it is back.
    #[test]
    fn what_is_not_shown_does_not_count() {
        let mut own = Flowing::USUAL;
        set(&mut own, CORRECTIONS[0], FieldValue::Bool(true));
        set(&mut own, COMPARED, FieldValue::Bool(true));
        assert!(own.eddies_used().bends && own.eddies_used().compared);
        own.eddies.model = FlowModel::Stresses;
        own.time = Some(FlowOverTime::USUAL);
        let used = own.eddies_used();
        assert!(!used.bends && !used.compared && own.eddies.bends);
    }

    #[test]
    fn a_factor_stays_in_its_range() {
        let mut own = Flowing::USUAL;
        own.eddies.model = FlowModel::ALL[2];
        set(&mut own, FACTORS[0], FieldValue::Number(9.0));
        set(&mut own, FACTORS[3], FieldValue::Number(0.5));
        let FlowModel::Tunable(t) = own.eddies.model else {
            panic!("{:?}", own.eddies)
        };
        assert_eq!((t.leaves, t.jets), (2.5, 0.5));
        // The same model again keeps them.
        let same = FieldValue::Choice {
            options: FlowModel::KEYS,
            selected: 2,
        };
        set(&mut own, MODEL, same);
        assert_eq!(own.eddies.model, FlowModel::Tunable(t));
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! A study held against a simple calculation (docs/design/
//! hand-calculation.md): the values of the inputs, those of the formula and
//! those the study has. `proposed.rs` reads inputs from the part, its
//! material and the loads; the formulas are in `kangal_handcalc`.

mod proposed;

use crate::analysis::{Analysis, HandCheck, HeatValues, Shown, Study, Values, LARGEST_K};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::analysis_source::Sources;
use crate::analysis_state::current_solution;
use crate::i18n::tr;
use crate::picture::{Solved, Words};
use crate::reading::Gauge;
use crate::table::{Cell, Table};
use crate::units::{NumberFormat, Quantity as Q};
use kangal_handcalc::{Against, Formula, Typed, Unit};
pub(crate) use proposed::Design;

/// A mode this part of the highest one is the part moving as a whole.
const STILL: f64 = 1e-3;

/// Where the value of an input is from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Origin {
    Typed,
    /// The part, its material or the study.
    Design,
    /// Nothing there says it: an example value.
    Example,
}

/// A result of the formula and what the study has for it.
#[derive(Clone, Copy, Debug)]
pub(crate) struct Compared {
    pub(crate) name: &'static str,
    unit: Unit,
    pub(crate) by_hand: f64,
    pub(crate) computed: Option<f64>,
}

/// A check worked out for the design as it is.
pub(crate) struct Worked {
    pub(crate) formula: &'static Formula,
    pub(crate) values: Vec<f64>,
    pub(crate) from: Vec<Origin>,
    /// Empty when the values make no case.
    pub(crate) results: Vec<Compared>,
    /// The assumptions that do not hold.
    pub(crate) doubts: Vec<&'static str>,
}

pub(crate) fn quantity(unit: Unit) -> Q {
    match unit {
        Unit::Length => Q::Length,
        Unit::Area => Q::Area,
        Unit::Force => Q::Force,
        Unit::Moment => Q::Moment,
        Unit::Stress => Q::Pressure,
        Unit::Angle => Q::Angle,
        Unit::Speed => Q::AngularVelocity,
        Unit::Velocity => Q::Velocity,
        Unit::Mass => Q::Mass,
        Unit::Energy => Q::Energy,
        Unit::Density => Q::Density,
        Unit::Frequency => Q::Frequency,
        Unit::StressIntensity => Q::StressIntensity,
        Unit::Temperature => Q::Temperature,
        Unit::HeatTransfer => Q::HeatTransfer,
        Unit::Power => Q::Power,
        // The stiffness of a spring has no quantity of its own.
        Unit::Stiffness | Unit::Number => Q::Real,
    }
}

/// `12.5 MPa`.
fn shown(f: &NumberFormat, unit: Unit, v: f64) -> String {
    let text = f.result(quantity(unit), v);
    match unit {
        Unit::Stiffness => format!("{text} N/mm"),
        _ => text,
    }
}

impl Compared {
    /// How much more the study has, as a part of the value by hand.
    pub(crate) fn difference(&self) -> Option<f64> {
        let computed = self.computed?;
        (self.by_hand != 0.0).then(|| (computed - self.by_hand) / self.by_hand.abs())
    }
}

/// `check` for the study and the design as they are; `None` when its study
/// or its formula is not known.
pub(crate) fn work(a: &Analysis, check: &HandCheck, sources: &Sources) -> Option<Worked> {
    let formula = kangal_handcalc::formula(&check.formula)?;
    let study = a.study(check.study)?;
    let design = Design::of(a, study, sources);
    let each = formula.inputs.iter().map(|input| {
        if let Some(v) = check.typed.get(input.id) {
            return (*v, Origin::Typed);
        }
        match design.proposed(input.proposed) {
            Some(v) => (v, Origin::Design),
            None => (input.usual, Origin::Example),
        }
    });
    let (values, from): (Vec<f64>, Vec<Origin>) = each.unzip();
    let solved = Solved::of(a, study, sources);
    let by_hand = formula.solve(&values);
    let results = by_hand.iter().flatten().zip(formula.outputs);
    let results = results.map(|(v, o)| Compared {
        name: o.name,
        unit: o.unit,
        by_hand: *v,
        computed: match o.against {
            Against::Nothing => None,
            Against::FirstFrequency => first_frequency(a, study, sources),
            Against::StressIntensity => largest_k(a, study, sources),
            Against::HighestTemperature => temperature(a, study, sources, |v| v.highest),
            Against::LowestTemperature => temperature(a, study, sources, |v| v.lowest),
            against => {
                let solved = solved.as_ref().filter(|_| study.gives_stress());
                solved.and_then(|s| read(s, against, check.at))
            }
        },
    });
    Some(Worked {
        formula,
        results: results.collect(),
        doubts: match by_hand {
            Some(_) => formula.doubts(&values),
            None => Vec::new(),
        },
        values,
        from,
    })
}

/// K, one of the temperatures of a study of heat.
fn temperature(
    a: &Analysis,
    study: &Study,
    sources: &Sources,
    of: fn(&HeatValues) -> f64,
) -> Option<f64> {
    match &current_solution(a, study, sources)?.values {
        Values::Heat(v) => Some(of(v) + ZERO_CELSIUS),
        _ => None,
    }
}

/// The largest stress intensity along the front of the crack of the study.
fn largest_k(a: &Analysis, study: &Study, sources: &Sources) -> Option<f64> {
    let Values::Form(v) = &current_solution(a, study, sources)?.values else {
        return None;
    };
    v.numbers.get(LARGEST_K)?.first().copied()
}

/// The first frequency at which the part swings and does not move freely.
fn first_frequency(a: &Analysis, study: &Study, sources: &Sources) -> Option<f64> {
    let solution = current_solution(a, study, sources)?;
    let all = || solution.as_frequency().into_iter().flat_map(|v| &v.modes);
    let highest = all().map(|m| m.frequency).fold(0.0, f64::max);
    all().map(|m| m.frequency).find(|f| *f > STILL * highest)
}

/// The value of the study at `at`, or its largest one (the smallest where
/// compression is looked for).
fn read(solved: &Solved, against: Against, at: Option<[f64; 3]>) -> Option<f64> {
    let (what, factor) = match against {
        Against::VonMises => (Shown::VonMises, 1.0),
        Against::FirstPrincipal => (Shown::PrincipalMax, 1.0),
        Against::ThirdPrincipal => (Shown::PrincipalMin, 1.0),
        // The largest shear stress is half the one after Tresca.
        Against::Shear => (Shown::Tresca, 0.5),
        Against::Displacement => (Shown::Displacement, 1.0),
        Against::FirstFrequency
        | Against::StressIntensity
        | Against::HighestTemperature
        | Against::LowestTemperature
        | Against::Nothing => return None,
    };
    let gauge = Gauge::of(solved, what, 0, None)?;
    let value = match at {
        Some(p) => gauge.at(p.into())?,
        None => {
            let all = gauge.values.on_nodes.iter().copied();
            match against {
                Against::ThirdPrincipal => all.reduce(f64::min)?,
                _ => all.reduce(f64::max)?,
            }
        }
    };
    Some(factor * value)
}

impl Worked {
    /// The inputs that are asked for, by their place in the formula.
    pub(crate) fn asked(&self) -> Vec<usize> {
        let all = 0..self.formula.inputs.len();
        all.filter(|i| self.formula.asks(*i, &self.values))
            .collect()
    }

    /// The value of input `i` in words.
    pub(crate) fn input(&self, i: usize, words: &Words) -> String {
        match self.formula.inputs[i].typed {
            Typed::Value(unit) => shown(words.format, unit, self.values[i]),
            Typed::Choice(of) => {
                let chosen = of.get(self.values[i] as usize);
                tr(words.lang, chosen.copied().unwrap_or_default()).to_owned()
            }
        }
    }

    pub(crate) fn table(&self, words: &Words) -> Table {
        let (lang, f) = (words.lang, words.format);
        let row = |r: &Compared| {
            let difference = r.difference();
            vec![
                Cell::text(tr(lang, r.name)),
                Cell::text(shown(f, r.unit, r.by_hand)),
                Cell::text(r.computed.map_or("-".into(), |v| shown(f, r.unit, v))),
                difference.map_or(Cell::text("-"), Cell::percent),
            ]
        };
        let heads = [
            "ana_col_result",
            "ana_col_by_hand",
            "ana_col_computed",
            "ana_col_difference",
        ];
        Table {
            heads: heads.map(|h| tr(lang, h).to_owned()).into(),
            rows: self.results.iter().map(row).collect(),
        }
    }

    /// The difference that is largest, as a part.
    fn worst(&self) -> Option<f64> {
        let all = self.results.iter().filter_map(Compared::difference);
        all.map(f64::abs).reduce(kangal_field::larger)
    }

    /// Does the study agree with the formula, and if not, why may that be?
    pub(crate) fn verdict(&self, words: &Words) -> String {
        let t = |key: &'static str| tr(words.lang, key);
        if self.results.is_empty() {
            let bad = self.formula.unusable(&self.values);
            let name = bad.map_or("", |i| tr(words.lang, i.name));
            return match bad {
                Some(_) => t("ana_hand_bad_value").replacen("{}", name, 1),
                None => t("ana_hand_no_case").to_owned(),
            };
        }
        let Some(worst) = self.worst() else {
            return t("ana_hand_nothing_to_compare").to_owned();
        };
        let usual = self.formula.usual_difference;
        let key = match (100.0 * worst <= usual, self.doubts.is_empty()) {
            (true, _) => "ana_hand_agrees",
            (false, false) => "ana_hand_expected",
            (false, true) if self.from.contains(&Origin::Example) => "ana_hand_examples",
            (false, true) => "ana_hand_differs",
        };
        t(key)
            .replacen("{}", &format!("{:.1}", 100.0 * worst), 1)
            .replacen("{}", &format!("{usual:.0}"), 1)
    }
}

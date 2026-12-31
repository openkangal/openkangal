// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the designs of a parameter study say of its inputs
//! (docs/design/parameter-study.md, "What matters"): which of them moves a
//! result, how the result follows each, and whether to believe it: how well
//! the designs are foretold when they are left out.

use super::inputs::{short_name, value_text};
use super::results::name_of;
use super::Setting;
use crate::analysis::{DesignResult, DesignRow, ParameterStudy, VariedValues};
use crate::command::{Axis, Chart, Series};
use crate::i18n::tr;
use crate::params::ParamKind;
use crate::table::{head, Cell, Table};
use kangal_optimize::{Fit, Level, NoTrust, Shares, Trust, Variable};

/// Steps of a drawn course.
const STEPS: usize = 40;

/// The designs a result is known of, as numbers.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Runs {
    /// The places of the inputs that count among those varied.
    pub(super) inputs: Vec<usize>,
    pub(super) variables: Vec<Variable>,
    /// Of an input of materials the number of the choice among those used.
    pub(super) at: Vec<Vec<f64>>,
    pub(super) values: Vec<f64>,
    /// Which row of the table each is.
    pub(super) rows: Vec<usize>,
    /// For each input of materials the places of those used in its list.
    used: Vec<Vec<f64>>,
    /// Designs without this result.
    without: usize,
}

/// The text key of a course.
fn fit_key(fit: Fit) -> &'static str {
    match fit {
        Fit::Smooth => "ana_fit_smooth",
        Fit::Straight => "ana_fit_straight",
        Fit::Square => "ana_fit_square",
    }
}

/// Can input `i` of `study` count? Not one that follows from others, nor one
/// that is the same in every design.
pub(crate) fn can_count(study: &ParameterStudy, i: usize) -> bool {
    let is_given =
        (study.varied.get(i)).is_some_and(|v| !matches!(v.values, VariedValues::Formula(_)));
    let mut all = study
        .outcome
        .iter()
        .flat_map(|t| &t.rows)
        .map(|r| r.values.get(i));
    let first = all.next();
    is_given && all.any(|v| Some(v) != first)
}

impl Runs {
    /// The designs of `study` with their `result`, over the inputs that count
    /// and are not `left_out`.
    pub(crate) fn of(
        setting: &Setting,
        study: &ParameterStudy,
        result: &DesignResult,
        left_out: &[usize],
    ) -> Runs {
        Runs::beside(setting, study, result, &[], left_out)
    }

    /// The same, of those designs only that also have the results `others`:
    /// fits of several results then stand on the same designs.
    pub(super) fn beside(
        setting: &Setting,
        study: &ParameterStudy,
        result: &DesignResult,
        others: &[DesignResult],
        left_out: &[usize],
    ) -> Runs {
        let counts = |i: &usize| can_count(study, *i) && !left_out.contains(i);
        let inputs: Vec<usize> = (0..study.varied.len()).filter(counts).collect();
        let rows = study.outcome.as_ref().map_or(&[][..], |t| &t.rows);
        let mut out = Runs::default();
        let known = |row: &DesignRow, of: &DesignResult| {
            let value = setting.analysis.result_of(study, row, of);
            value.filter(|v| v.is_finite())
        };
        for (place, row) in rows.iter().enumerate() {
            let has_others = others.iter().all(|o| known(row, o).is_some());
            match known(row, result).filter(|_| has_others) {
                Some(value) => {
                    out.values.push(value);
                    out.rows.push(place);
                    out.at.push(inputs.iter().map(|i| row.values[*i]).collect());
                }
                _ => out.without += 1,
            }
        }
        for (n, i) in inputs.iter().enumerate() {
            let v = &study.varied[*i];
            let mut own: Vec<f64> = out.at.iter().map(|p| p[n]).collect();
            own.sort_by(f64::total_cmp);
            own.dedup();
            let (low, high) = match own[..] {
                [low, .., high] => (low, high),
                _ => (0.0, 0.0),
            };
            let name = short_name(v);
            out.used.push(match v.values {
                VariedValues::Materials(_) => own.clone(),
                _ => Vec::new(),
            });
            out.variables.push(match (&v.values, v.kind) {
                (VariedValues::Materials(_), _) => {
                    for p in &mut out.at {
                        let place = own.iter().position(|o| *o == p[n]);
                        p[n] = place.unwrap_or(0) as f64;
                    }
                    Variable::of_choices(name, own.len())
                }
                (_, ParamKind::Integer) => Variable::new(name, low, high).stepped(1.0),
                _ => Variable::new(name, low, high),
            });
        }
        out.inputs = inputs;
        out
    }

    pub(crate) fn count(&self) -> usize {
        self.values.len()
    }

    /// The value a design has where input `n` is at `place`: of materials
    /// that in their list.
    pub(super) fn value_at(&self, n: usize, place: f64) -> f64 {
        let own = self.used[n].get(place as usize);
        own.copied().unwrap_or(place)
    }

    /// Where the fits have the design with the values `row`; none: a material
    /// no design has.
    pub(super) fn place_of(&self, row: &[f64]) -> Option<Vec<f64>> {
        let one = |(n, i): (usize, &usize)| {
            let value = *row.get(*i)?;
            if self.used[n].is_empty() {
                return Some(value);
            }
            let at = self.used[n].iter().position(|u| *u == value);
            at.map(|p| p as f64)
        };
        self.inputs.iter().enumerate().map(one).collect()
    }

    /// The design `row` with the inputs that count at `place`, and with what
    /// follows from them; else why there is none, in words.
    pub(super) fn design_at(
        &self,
        setting: &Setting,
        study: &ParameterStudy,
        row: &[f64],
        place: &[f64],
    ) -> Result<Vec<f64>, String> {
        let mut out = row.to_vec();
        for (n, i) in self.inputs.iter().enumerate() {
            out[*i] = self.value_at(n, place[n]);
        }
        let done = study.fill_formulas(setting.analysis, &mut out);
        done.map(|()| out).map_err(|e| e.text(setting.lang))
    }
}

/// What the designs say.
pub(crate) struct Matters {
    pub(crate) runs: Runs,
    /// None: the one that foretells best.
    fit: Option<Fit>,
    /// The one that was laid.
    laid: Option<Fit>,
    out: usize,
    pub(super) trust: Result<Trust, NoTrust>,
    /// Only of a fit that can be believed.
    shares: Option<Shares>,
}

impl Matters {
    /// Lays `fit` through the `runs`, or the one that foretells best, and
    /// foretells them with `out` left out at a time.
    pub(crate) fn read(runs: Runs, fit: Option<Fit>, out: usize) -> Matters {
        let (variables, at, values) = (&runs.variables, &runs.at, &runs.values);
        let own = match fit {
            Some(fit) => Trust::of(variables, at, values, fit, out).map(|t| (fit, t)),
            None => Trust::best(variables, at, values, out),
        };
        let laid = own.as_ref().ok().map(|t| t.0);
        let trust = own.map(|t| t.1);
        let believed = trust.as_ref().ok().filter(|t| t.level() != Level::No);
        Matters {
            shares: believed.map(Trust::shares),
            runs,
            fit,
            laid,
            out,
            trust,
        }
    }

    /// Is it still what these settings give?
    pub(crate) fn is_of(&self, runs: &Runs, fit: Option<Fit>, out: usize) -> bool {
        self.fit == fit && self.out == out && self.runs == *runs
    }

    pub(crate) fn has_shares(&self) -> bool {
        self.shares.is_some()
    }

    pub(crate) fn is_fitted(&self) -> bool {
        self.trust.is_ok()
    }

    fn names(&self, which: &[usize]) -> String {
        let all: Vec<&str> = (which.iter())
            .filter_map(|n| self.runs.variables.get(*n))
            .map(|v| v.name.as_str())
            .collect();
        all.join(", ")
    }

    /// Whether to believe the designs, in words.
    pub(crate) fn words(&self, setting: &Setting) -> String {
        let say = |key| tr(setting.lang, key).to_owned();
        let trust = match &self.trust {
            Ok(trust) => trust,
            Err(why) => {
                return match why {
                    NoTrust::NoInput => say("ana_matters_no_input"),
                    NoTrust::TooFew { needed } => say("ana_matters_too_few")
                        .replacen("{}", &self.runs.count().to_string(), 1)
                        .replacen("{}", &needed.to_string(), 1),
                    NoTrust::Constant => say("ana_matters_constant"),
                    NoTrust::Unchanged(n) => {
                        say("ana_matters_unchanged").replacen("{}", &self.names(&[*n]), 1)
                    }
                    NoTrust::Together(all) => {
                        say("ana_matters_together").replacen("{}", &self.names(all), 1)
                    }
                    NoTrust::Unclear => say("ana_matters_unclear"),
                    NoTrust::Alone => say("ana_matters_alone"),
                }
            }
        };
        let values = &self.runs.values;
        let low = values.iter().copied().fold(f64::INFINITY, f64::min);
        let high = values.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let part = |v: f64| crate::command::number_text(100.0 * v, 1);
        let key = match trust.level() {
            Level::Good => "ana_matters_good",
            Level::Rough => "ana_matters_rough",
            Level::No => "ana_matters_not",
        };
        let mut out = say(key)
            .replacen("{}", &part(trust.explained().max(0.0)), 1)
            .replacen("{}", &values.len().to_string(), 1)
            .replacen("{}", &part(trust.error() / (high - low)), 1);
        if let (None, Some(laid)) = (self.fit, self.laid) {
            out += ". ";
            out += &say("ana_matters_laid").replacen("{}", tr(setting.lang, fit_key(laid)), 1);
        }
        if self.runs.without > 0 {
            out += ". ";
            out += &say("ana_matters_without").replacen("{}", &self.runs.without.to_string(), 1);
        }
        if !trust.unseen().is_empty() {
            let pairs = trust.unseen().iter().take(3);
            let mut pairs: Vec<String> = pairs.map(|p| self.names(p)).collect();
            if trust.unseen().len() > pairs.len() {
                pairs.push("...".to_owned());
            }
            out += ". ";
            out += &say("ana_matters_unseen").replacen("{}", &pairs.join("; "), 1);
        }
        out
    }

    /// The inputs that count, the one that matters most first, with their
    /// shares by themselves and with the others.
    fn ranked(&self) -> Vec<(usize, f64, f64)> {
        let Some(s) = &self.shares else {
            return Vec::new();
        };
        let both = s.own.iter().zip(&s.total).enumerate();
        let mut all: Vec<_> = both.map(|(n, (own, total))| (n, *own, *total)).collect();
        all.sort_by(|a, b| b.2.total_cmp(&a.2));
        all
    }

    /// What each input causes of the change, in percent.
    pub(crate) fn shares_table(&self, setting: &Setting) -> Table {
        let heads = ["ana_col_parameter", "ana_col_with_others", "ana_col_alone"];
        let row = |(n, own, total): (usize, f64, f64)| {
            let name = Cell::text(self.names(&[n]));
            vec![name, Cell::percent(total), Cell::percent(own)]
        };
        Table {
            heads: heads.map(|h| tr(setting.lang, h).to_owned()).to_vec(),
            rows: self.ranked().into_iter().map(row).collect(),
        }
    }

    /// The same as bars, the longest at the top.
    pub(crate) fn bars(&self, setting: &Setting) -> Chart {
        let ranked = self.ranked();
        let count = ranked.len();
        let bar = |(at, (n, _, total)): (usize, (usize, f64, f64))| {
            let y = (count - at) as f64;
            Series {
                name: self.names(&[n]),
                points: vec![[0.0, y], [100.0 * total, y]],
            }
        };
        Chart {
            x: axis(tr(setting.lang, "ana_col_with_others").to_owned()),
            y: axis(tr(setting.lang, "ana_matters_rank").to_owned()),
            series: ranked.into_iter().enumerate().map(bar).collect(),
        }
    }

    /// The result over each input from its least to its largest value, the
    /// others in the middle. Materials have no way between them.
    pub(crate) fn courses(
        &self,
        setting: &Setting,
        study: &ParameterStudy,
        result: &DesignResult,
    ) -> Chart {
        let (f, a) = (setting.format, setting.analysis);
        let q = a.measures(study, result);
        let variables = &self.runs.variables;
        let middle: Vec<f64> = variables.iter().map(super::answers::middle).collect();
        let mut series = Vec::new();
        if let Ok(trust) = &self.trust {
            for (n, v) in variables.iter().enumerate() {
                if v.choices().is_some() {
                    continue;
                }
                let point = |[x, y]: [f64; 2]| {
                    let part = 100.0 * (x - v.low) / (v.high - v.low);
                    [part, f.to_display(q, y)]
                };
                let own = &study.varied[self.runs.inputs[n]];
                let ends = [v.low, v.high].map(|x| value_text(a, own, x, f));
                let course = trust.course(&middle, n, STEPS);
                series.push(Series {
                    name: format!("{} {} .. {}", v.name, ends[0], ends[1]),
                    points: course.into_iter().map(point).collect(),
                });
            }
        }
        Chart {
            x: axis(tr(setting.lang, "ana_matters_part").to_owned()),
            y: axis(head(&name_of(setting, study, result), f, q)),
            series,
        }
    }

    /// Every design as it was computed and as the others foretell it, from
    /// the least value to the largest.
    fn foretold(&self) -> Vec<(usize, f64, f64)> {
        let Ok(trust) = &self.trust else {
            return Vec::new();
        };
        let both = self.runs.values.iter().zip(trust.foretold()).enumerate();
        let mut all: Vec<_> = both.map(|(n, (v, f))| (n, *v, *f)).collect();
        all.sort_by(|a, b| a.1.total_cmp(&b.1));
        all
    }

    pub(crate) fn foretold_chart(
        &self,
        setting: &Setting,
        study: &ParameterStudy,
        result: &DesignResult,
    ) -> Chart {
        let (f, lang) = (setting.format, setting.lang);
        let q = setting.analysis.measures(study, result);
        let all = self.foretold();
        let line = |key, of: fn(&(usize, f64, f64)) -> f64| Series {
            name: tr(lang, key).to_owned(),
            points: (all.iter().enumerate())
                .map(|(n, r)| [(n + 1) as f64, f.to_display(q, of(r))])
                .collect(),
        };
        Chart {
            x: axis(tr(lang, "ana_matters_order").to_owned()),
            y: axis(head(&name_of(setting, study, result), f, q)),
            series: vec![
                line("ana_matters_computed", |r| r.1),
                line("ana_matters_foretold", |r| r.2),
            ],
        }
    }

    pub(crate) fn foretold_table(
        &self,
        setting: &Setting,
        study: &ParameterStudy,
        result: &DesignResult,
    ) -> Table {
        let (f, lang, a) = (setting.format, setting.lang, setting.analysis);
        let q = a.measures(study, result);
        let input = |n: &usize| {
            let v = &study.varied[*n];
            head(&short_name(v), f, a.quantity_of(v))
        };
        let mut heads: Vec<String> = self.runs.inputs.iter().map(input).collect();
        for key in ["ana_matters_computed", "ana_matters_foretold"] {
            heads.push(head(tr(lang, key), f, q));
        }
        // The rows of the table that have the result, in its order.
        let rows = study.outcome.iter().flat_map(|t| &t.rows);
        let has = |r: &&DesignRow| (a.result_of(study, r, result)).is_some_and(f64::is_finite);
        let known: Vec<_> = rows.filter(has).collect();
        let row = |(n, value, foretold): (usize, f64, f64)| {
            let own = known.get(n);
            let at = |i: &usize| {
                let v = &study.varied[*i];
                match own {
                    Some(r) if matches!(v.values, VariedValues::Materials(_)) => {
                        Cell::text(value_text(a, v, r.values[*i], f))
                    }
                    Some(r) => Cell::of(f, a.quantity_of(v), r.values[*i]),
                    None => Cell::text("-"),
                }
            };
            let mut cells: Vec<Cell> = self.runs.inputs.iter().map(at).collect();
            cells.extend([value, foretold].map(|v| Cell::of(f, q, v)));
            cells
        };
        Table {
            rows: self.foretold().into_iter().map(row).collect(),
            heads,
        }
    }
}

pub(super) fn axis(title: String) -> Axis {
    Axis {
        title,
        logarithmic: false,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Analysis, DesignOutcome, DesignTable, Varied};
    use crate::i18n::Lang;
    use crate::params::{ParamId, ParamRef};
    use crate::units::NumberFormat;

    /// Designs over two lengths whose mass is `law` of them.
    fn study(at: &[[f64; 2]], law: impl Fn([f64; 2]) -> Option<f64>) -> ParameterStudy {
        let varied = |id| Varied {
            document: "part".into(),
            parameter: ParamRef::User(ParamId(id)),
            name: format!("Length.{id}"),
            kind: ParamKind::Length,
            values: VariedValues::List(Vec::new()),
        };
        let row = |p: &[f64; 2]| DesignRow {
            values: p.to_vec(),
            outcome: match law(*p) {
                Some(mass) => DesignOutcome::Solved {
                    mass: Some(mass),
                    cases: Vec::new(),
                    numbers: Vec::new(),
                },
                None => DesignOutcome::Failed("no solid".into()),
            },
            finer: None,
            mesh_kept: None,
            meshed_anew: None,
        };
        ParameterStudy {
            varied: vec![varied(1), varied(2)],
            outcome: Some(DesignTable {
                rows: at.iter().map(row).collect(),
                ..DesignTable::default()
            }),
            ..ParameterStudy::default()
        }
    }

    fn grid() -> Vec<[f64; 2]> {
        let side = [0.0, 1.0, 2.0, 3.0];
        let row = |a: f64| side.map(|b| [a, 10.0 * b]);
        side.into_iter().flat_map(row).collect()
    }

    #[test]
    fn the_input_that_moves_the_result_comes_first() {
        // Changes of 3 and 1: shares of 9 and 1 in 10.
        let own = study(&grid(), |[a, b]| {
            (b < 30.0 || a < 3.0).then_some(5.0 + a + 0.1 * b / 3.0)
        });
        let (analysis, format) = (Analysis::new(), NumberFormat::default());
        let setting = Setting {
            analysis: &analysis,
            lang: Lang::En,
            format: &format,
        };
        let runs = Runs::of(&setting, &own, &DesignResult::Mass, &[]);
        assert_eq!((runs.count(), runs.without), (15, 1));
        let made = Matters::read(runs, Some(Fit::Straight), 1);
        assert!(made.has_shares());
        let ranked = made.ranked();
        assert_eq!(ranked[0].0, 0);
        assert!((ranked[0].2 - 0.9).abs() < 0.03, "{ranked:?}");
        let words = made.words(&setting);
        assert!(words.contains("100") && words.contains("15"), "{words}");
        assert_eq!(
            made.foretold_table(&setting, &own, &DesignResult::Mass)
                .rows
                .len(),
            15
        );
        assert_eq!(
            made.courses(&setting, &own, &DesignResult::Mass)
                .series
                .len(),
            2
        );
    }

    #[test]
    fn inputs_that_went_together_are_named() {
        let at: Vec<[f64; 2]> = (0..8).map(|n| [f64::from(n), 2.0 * f64::from(n)]).collect();
        let own = study(&at, |[a, _]| Some(1.0 + a * a));
        let (analysis, format) = (Analysis::new(), NumberFormat::default());
        let setting = Setting {
            analysis: &analysis,
            lang: Lang::En,
            format: &format,
        };
        let runs = Runs::of(&setting, &own, &DesignResult::Mass, &[]);
        let made = Matters::read(runs, Some(Fit::Smooth), 1);
        assert!(!made.has_shares() && made.words(&setting).contains("Length.2"));
        // One of them alone says all there is.
        let runs = Runs::of(&setting, &own, &DesignResult::Mass, &[1]);
        assert!(Matters::read(runs, Some(Fit::Square), 1).has_shares());
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! What becomes of the parts when the inputs of a parameter study scatter
//! (docs/design/parameter-study.md, "Scatter"): how many of them break a
//! limit, and the best design that stays good. Read from the courses laid
//! through the designs; nothing is said when one of them is not believed.

use super::inputs::short_name;
use super::matters::{axis, Matters, Runs};
use super::results::name_of;
use super::{difference, Setting};
use crate::analysis::{DesignResult, Goal, ParameterStudy, ScatterKind};
use crate::command::{number_text, Chart, Series};
use crate::i18n::tr;
use crate::table::head;
use kangal_optimize::scatter::{
    drawn, likeliest, on_fits, stays_good, Judged, Law, NoShare, Robust, Wanted,
};
use kangal_optimize::{Fit, Level, Limit, Sense, Trust};

/// Another seed draws other parts; one is enough, the bounds say how sure a
/// share is.
const SEED: u64 = 1;
/// Pieces of the drawn spread of a result.
const PIECES: usize = 30;

/// How the courses are laid and what is asked of the parts.
#[derive(Clone, Debug, PartialEq)]
pub(crate) struct Asked {
    /// None: the course that foretells best.
    pub(crate) fit: Option<Fit>,
    /// Designs left out at once to test it.
    pub(crate) out: usize,
    /// The inputs that do not count.
    pub(crate) left_out: Vec<usize>,
    pub(crate) parts: usize,
    /// Spreads that count beside the mean.
    pub(crate) spreads: f64,
    /// Parts that may break a limit, 0 to 1.
    pub(crate) failing: f64,
}

/// What was found, in words, and how the chosen result spreads.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Told {
    pub(crate) words: String,
    pub(crate) chart: Chart,
}

/// The courses of several results on the same designs.
struct Courses {
    limits: Vec<(Goal, Limit)>,
    /// Of the limits, then of the one more result.
    fits: Vec<(DesignResult, Matters)>,
    /// All of them stand on the same.
    runs: Runs,
}

/// Fills the gaps `{}` of the text `key` one by one.
pub(super) fn filled(setting: &Setting, key: &str, parts: &[&str]) -> String {
    let with = |text: String, part: &&str| text.replacen("{}", part, 1);
    parts.iter().fold(tr(setting.lang, key).to_owned(), with)
}

fn percent(part: f64) -> String {
    let own = 100.0 * part;
    // Small shares have their digits behind many zeros.
    let digits = match own.abs() {
        v if v >= 1.0 || v == 0.0 => 1,
        v => (1.0 - v.log10().floor()).min(9.0) as usize,
    };
    number_text(own, digits)
}

/// The course of `result` when it is believed, else why not, in words.
pub(super) fn course(
    setting: &Setting,
    study: &ParameterStudy,
    runs: Runs,
    result: &DesignResult,
    asked: &Asked,
) -> Result<Matters, String> {
    let made = Matters::read(runs, asked.fit, asked.out);
    let is_believed = made.trust.as_ref().is_ok_and(|t| t.level() != Level::No);
    if is_believed {
        return Ok(made);
    }
    let name = name_of(setting, study, result);
    Err(format!("{name}: {}", made.words(setting)))
}

impl Courses {
    /// Of every limit of `study` and of `more`.
    fn of(
        setting: &Setting,
        study: &ParameterStudy,
        more: &DesignResult,
        asked: &Asked,
    ) -> Result<Courses, String> {
        let limits: Vec<(Goal, Limit)> = (study.all_limits())
            .map(|g| {
                let name = name_of(setting, study, &g.result);
                let own = match g.is_least() {
                    true => Limit::at_least(name, g.limit),
                    false => Limit::at_most(name, g.limit),
                };
                (g.clone(), own)
            })
            .collect();
        let mut results: Vec<DesignResult> = limits.iter().map(|l| l.0.result.clone()).collect();
        if !results.contains(more) {
            results.push(more.clone());
        }
        let mut fits = Vec::new();
        for r in &results {
            let runs = Runs::beside(setting, study, r, &results, &asked.left_out);
            fits.push((r.clone(), course(setting, study, runs, r, asked)?));
        }
        let runs = Runs::beside(setting, study, more, &results, &asked.left_out);
        for v in &study.varied {
            let counts = runs.inputs.iter().any(|i| study.varied[*i] == *v);
            if study.scatter_of(v).is_some() && !counts {
                return Err(filled(
                    setting,
                    "ana_scatter_not_counted",
                    &[&short_name(v)],
                ));
            }
        }
        Ok(Courses { limits, fits, runs })
    }

    fn trust(&self, result: &DesignResult) -> Option<&Trust> {
        let own = self.fits.iter().find(|f| f.0 == *result)?;
        own.1.trust.as_ref().ok()
    }

    /// The limits with their courses.
    fn held(&self) -> Vec<(&Trust, &Limit)> {
        let both = self.limits.iter();
        both.filter_map(|(g, l)| Some((self.trust(&g.result)?, l)))
            .collect()
    }

    /// How the inputs scatter around the design at `place`.
    fn laws(&self, study: &ParameterStudy, place: &[f64]) -> Vec<Law> {
        let law = |(i, at): (&usize, &f64)| {
            let Some(s) = study.scatter_of(&study.varied[*i]) else {
                return Law::Fixed(*at);
            };
            let (at, spread) = (*at, s.wide);
            match s.kind {
                ScatterKind::Even => Law::Even {
                    low: at - spread,
                    high: at + spread,
                },
                ScatterKind::Normal => Law::Normal { mean: at, spread },
                ScatterKind::Skewed => Law::Skewed { mean: at, spread },
                ScatterKind::WeakestLink => Law::WeakestLink {
                    shape: spread,
                    scale: at,
                },
            }
        };
        self.runs.inputs.iter().zip(place).map(law).collect()
    }

    /// `Pad.1 Length 9.8 mm, Force 112 N`: the inputs at `place`, of those
    /// that scatter only when `scattered`.
    fn described(
        &self,
        setting: &Setting,
        study: &ParameterStudy,
        place: &[f64],
        scattered: bool,
    ) -> String {
        let one = |(n, at): (usize, &f64)| {
            let v = &study.varied[self.runs.inputs[n]];
            let is_shown = !scattered || study.scatter_of(v).is_some();
            is_shown.then(|| {
                let text = self.runs.place_text(setting, study, n, *at);
                format!("{} {text}", short_name(v))
            })
        };
        let all: Vec<String> = place.iter().enumerate().filter_map(one).collect();
        all.join(", ")
    }

    fn why(&self, setting: &Setting, study: &ParameterStudy, why: &NoShare) -> String {
        match why {
            NoShare::NoInput => tr(setting.lang, "ana_scatter_no_input").to_owned(),
            NoShare::Law(n) => {
                let own = self.runs.inputs.get(*n).map(|i| &study.varied[*i]);
                let name = own.map_or_else(String::new, short_name);
                filled(setting, "ana_scatter_bad_law", &[&name])
            }
            NoShare::Outside(part) => filled(setting, "ana_scatter_outside", &[&percent(*part)]),
            NoShare::NoneHolds(part) => {
                filled(setting, "ana_robust_none_holds", &[&percent(*part)])
            }
            // Those of courses were refused before.
            NoShare::NoParts
            | NoShare::BadFit(_)
            | NoShare::NoValue(_)
            | NoShare::Flat
            | NoShare::NotSettled
            | NoShare::TooFewFailures => tr(setting.lang, "ana_scatter_no_share").to_owned(),
        }
    }

    /// The likeliest failure in words; empty when it is not found.
    fn likeliest(&self, setting: &Setting, study: &ParameterStudy, laws: &[Law]) -> String {
        let held = self.held();
        let mut margin = |at: &[f64]| {
            // The nearest of the limits, each as a part of itself.
            let room = held.iter().map(|(fit, l)| {
                let off = match l.sense {
                    Sense::Least => l.bound - fit.value(at),
                    Sense::Most => fit.value(at) - l.bound,
                };
                off / l.bound.abs().max(fit.error()).max(f64::MIN_POSITIVE)
            });
            room.reduce(f64::min)
        };
        let Ok(own) = likeliest(laws, &mut margin) else {
            return String::new();
        };
        // Outside the designs a course says nothing.
        if !held.iter().all(|(f, _)| f.is_within(&own.at)) {
            return String::new();
        }
        let most = own.parts.iter().enumerate();
        let most = most.max_by(|a, b| a.1.total_cmp(b.1)).map_or(0, |m| m.0);
        let v = &study.varied[self.runs.inputs[most]];
        let at = self.described(setting, study, &own.at, true);
        let distance = number_text(own.distance, 2);
        filled(
            setting,
            "ana_scatter_likeliest",
            &[&at, &distance, &short_name(v)],
        )
    }

    /// The parts by the value of `result`, with its limit.
    fn spread_chart(
        &self,
        setting: &Setting,
        study: &ParameterStudy,
        result: &DesignResult,
        parts: &[Vec<f64>],
    ) -> Chart {
        let Some(trust) = self.trust(result) else {
            return Chart::default();
        };
        let (f, q) = (setting.format, setting.analysis.measures(study, result));
        let all: Vec<f64> = parts
            .iter()
            .map(|p| f.to_display(q, trust.value(p)))
            .collect();
        let low = all.iter().copied().fold(f64::INFINITY, f64::min);
        let high = all.iter().copied().fold(f64::NEG_INFINITY, f64::max);
        let name = name_of(setting, study, result);
        let mut series = Vec::new();
        if high > low {
            let wide = (high - low) / PIECES as f64;
            let mut counts = [0usize; PIECES];
            for v in &all {
                counts[(((v - low) / wide) as usize).min(PIECES - 1)] += 1;
            }
            let part = |c: usize| 100.0 * c as f64 / all.len() as f64;
            let most = counts.iter().copied().max().map_or(0.0, part);
            let piece = |(n, c): (usize, &usize)| {
                let from = low + n as f64 * wide;
                [[from, part(*c)], [from + wide, part(*c)]]
            };
            series.push(Series {
                name: name.clone(),
                points: counts.iter().enumerate().flat_map(piece).collect(),
            });
            if let Some(goal) = study.limit_of(result) {
                let at = f.to_display(q, goal.limit);
                series.push(Series {
                    name: tr(setting.lang, "ana_design_limit").to_owned(),
                    points: vec![[at, 0.0], [at, most]],
                });
            }
        }
        Chart {
            x: axis(head(&name, f, q)),
            y: axis(tr(setting.lang, "ana_axis_parts").to_owned()),
            series,
        }
    }
}

/// How many parts made as the design `row` break a limit, and how `shown`
/// spreads among them.
pub(crate) fn share(
    setting: &Setting,
    study: &ParameterStudy,
    shown: &DesignResult,
    asked: &Asked,
    row: &[f64],
) -> Result<Told, String> {
    let courses = Courses::of(setting, study, shown, asked)?;
    let place = courses.runs.place_of(row);
    let place = place.ok_or_else(|| tr(setting.lang, "ana_scatter_no_design").to_owned())?;
    let laws = courses.laws(study, &place);
    let why = |e: NoShare| courses.why(setting, study, &e);
    let parts = drawn(&laws, asked.parts, SEED).map_err(why)?;
    let design = courses.described(setting, study, &place, false);
    let mut words = format!("{design}: ");
    if courses.limits.is_empty() {
        // Without a limit nothing fails, but the spread can be told.
        let trust = courses.trust(shown);
        let is_outside = |p: &&Vec<f64>| trust.is_some_and(|t| !t.is_within(p));
        let outside = parts.iter().filter(is_outside).count() as f64 / parts.len() as f64;
        if outside > 0.01 {
            return Err(why(NoShare::Outside(outside)));
        }
        words += tr(setting.lang, "ana_scatter_no_limit");
    } else {
        let held = courses.held();
        let own = on_fits(&laws, &held, asked.parts, SEED).map_err(why)?;
        words += &filled(
            setting,
            "ana_scatter_share",
            &[
                &percent(own.share),
                &own.failed.to_string(),
                &own.parts.to_string(),
                &percent(own.bounds[0]),
                &percent(own.bounds[1]),
            ],
        );
        if held.len() > 1 {
            for (fit, limit) in &held {
                let broken = parts.iter().filter(|p| !limit.holds(fit.value(p))).count();
                let part = percent(broken as f64 / parts.len() as f64);
                words += "; ";
                words += &format!("{} {part} %", limit.name);
            }
        }
        let far = courses.likeliest(setting, study, &laws);
        if !far.is_empty() {
            words += ". ";
            words += &far;
        }
    }
    if let Some(trust) = courses.trust(shown) {
        let seen = kangal_optimize::Moments::of(parts.iter().map(|p| trust.value(p)));
        let (f, q) = (setting.format, setting.analysis.measures(study, shown));
        words += ". ";
        words += &filled(
            setting,
            "ana_scatter_spread",
            &[
                &name_of(setting, study, shown),
                &f.result(q, seen.mean()),
                &f.result(difference(q), seen.spread()),
            ],
        );
    }
    Ok(Told {
        words,
        chart: courses.spread_chart(setting, study, shown, &parts),
    })
}

/// The design that stays good by the first result of the order, over the
/// ranges the designs cover; what does not count stays as in the design `row`.
/// The words, and its values.
pub(crate) fn robust(
    setting: &Setting,
    study: &ParameterStudy,
    asked: &Asked,
    row: &[f64],
) -> Result<(String, Vec<f64>), String> {
    let wish = study.order.first();
    let wish = wish.ok_or_else(|| tr(setting.lang, "ana_robust_no_goal").to_owned())?;
    let courses = Courses::of(setting, study, &wish.result, asked)?;
    let none = || tr(setting.lang, "ana_scatter_no_share").to_owned();
    let runs = &courses.runs;
    let limits = courses.held();
    let allowed = |place: &[f64]| {
        let own = runs.design_at(setting, study, row, place);
        own.is_ok_and(|d| study.keeps_relations(setting.analysis, &d) == Ok(true))
    };
    let wanted = Wanted {
        goal: courses.trust(&wish.result).ok_or_else(none)?,
        sense: match wish.largest {
            true => Sense::Most,
            false => Sense::Least,
        },
        limits: &limits,
        allowed: &allowed,
        spreads: asked.spreads,
        failing: asked.failing,
        seed: SEED,
    };
    let laws = |at: &[f64]| courses.laws(study, at);
    let Robust { design, plain } =
        stays_good(&runs.variables, &laws, &wanted).map_err(|e| courses.why(setting, study, &e))?;
    let (f, q) = (
        setting.format,
        setting.analysis.measures(study, &wish.result),
    );
    let told = |key: &str, j: &Judged| {
        filled(
            setting,
            key,
            &[
                &courses.described(setting, study, &j.at, false),
                &f.result(q, j.value),
                &f.result(q, j.mean),
                &f.result(difference(q), j.spread),
                &percent(j.failing),
            ],
        )
    };
    let name = name_of(setting, study, &wish.result);
    let mut words = format!("{name}: {}", told("ana_robust_design", &design));
    if let Some(plain) = &plain {
        words += ". ";
        words += &told("ana_robust_plain", plain);
    }
    words += ". ";
    words += tr(setting.lang, "ana_robust_check");
    let values = runs.design_at(setting, study, row, &design.at)?;
    Ok((words, values))
}

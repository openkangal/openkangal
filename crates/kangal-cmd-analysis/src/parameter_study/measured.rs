// SPDX-License-Identifier: AGPL-3.0-or-later
//! Unknown inputs found back from what was measured on real parts (docs/
//! design/parameter-study.md, "Found back"): a table whose first line names
//! inputs that were known and results that were measured. The inputs it does
//! not name are looked for, on the courses laid through the designs.

use super::inputs::{short_name, value_text};
use super::matters::{axis, Matters, Runs};
use super::results::{input_read, name_of, offered};
use super::scattering::{course, filled, Asked};
use super::sheet::{value, without_unit};
use super::{difference, Setting};
use crate::analysis::{
    DesignResult, MeasuredRow, Measurement, ParameterStudy, Reads, VariedValues,
};
use crate::command::{Chart, Series};
use crate::i18n::tr;
use crate::params::ParamKind;
use crate::table::{head, Cell, Table};
use crate::units::Quantity;
use kangal_base::csv;
use kangal_optimize::{found_back, Back, NotFound};

/// The head of the column that says how much a row counts.
const WEIGHT: &str = "weight";
/// With fewer values left over than this the bands say little.
const FREE: usize = 5;

/// What was found.
#[derive(Clone, Debug, Default, PartialEq)]
pub(crate) struct Found {
    pub(crate) words: String,
    pub(crate) table: Table,
    pub(crate) chart: Chart,
    /// The designs as they were measured, with what was found: those to
    /// compute to see whether it is so.
    pub(crate) designs: Vec<Vec<f64>>,
}

/// Reads the table `text`: a line of heads and a line for each measurement.
/// Columns of anything else are left out. Else in words what is wrong.
pub(crate) fn read(
    setting: &Setting,
    study: &ParameterStudy,
    text: &str,
) -> Result<Measurement, String> {
    let separator = csv::separator(text);
    let rows = csv::rows(text, separator).rows;
    let Some((heads, rows)) = rows.split_first().filter(|(_, rows)| !rows.is_empty()) else {
        return Err(tr(setting.lang, "ana_vary_sheet_empty").to_owned());
    };
    let results = offered(setting, study);
    let of_head = |head: &String| -> Option<Reads> {
        for name in [head.as_str(), without_unit(head)] {
            if let Some(own) = input_read(study, name) {
                return Some(own);
            }
            let name = name.trim().to_lowercase();
            let own = results.iter().find(|o| o.name.to_lowercase() == name);
            if let Some(o) = own {
                return Some(Reads::Result(o.result.clone()));
            }
        }
        None
    };
    let columns: Vec<(usize, Reads)> = (heads.cells.iter().enumerate())
        .filter_map(|(n, h)| Some((n, of_head(h)?)))
        .collect();
    if !columns.iter().any(|c| matches!(c.1, Reads::Result(_))) {
        return Err(tr(setting.lang, "ana_measured_no_result").to_owned());
    }
    let mut heads_of = heads.cells.iter();
    let weights = heads_of.position(|h| h.trim().eq_ignore_ascii_case(WEIGHT));
    let mut out = Measurement {
        columns: columns.iter().map(|c| c.1.clone()).collect(),
        rows: Vec::new(),
    };
    for row in rows {
        let cell = |n: usize| row.cells.get(n).map_or("", |c| c.trim());
        let wrong = |n: usize| {
            let line = row.line.to_string();
            filled(
                setting,
                "ana_vary_sheet_wrong",
                &[&line, &heads.cells[n], cell(n)],
            )
        };
        let mut values = Vec::new();
        for (n, reads) in &columns {
            let (kind, quantity) = measures(setting, study, reads);
            let own = match cell(*n) {
                "" | "-" => None,
                text => {
                    let own = value(text, separator, kind, quantity, setting.format);
                    Some(own.ok_or_else(|| wrong(*n))?)
                }
            };
            values.push(own);
        }
        let weight = match weights.map(|n| (n, cell(n))) {
            None | Some((_, "")) => 1.0,
            Some((n, text)) => {
                let own = csv::number(text, separator);
                own.filter(|w| *w >= 0.0).ok_or_else(|| wrong(n))?
            }
        };
        out.rows.push(MeasuredRow { values, weight });
    }
    Ok(out)
}

fn place_of(study: &ParameterStudy, reads: &Reads) -> Option<usize> {
    let Reads::Input {
        document,
        parameter,
    } = reads
    else {
        return None;
    };
    let mut all = study.varied.iter();
    all.position(|v| v.document == *document && v.parameter == *parameter)
}

/// What the numbers of a column are.
fn measures(setting: &Setting, study: &ParameterStudy, reads: &Reads) -> (ParamKind, Quantity) {
    if let Reads::Result(r) = reads {
        return (ParamKind::Real, setting.analysis.measures(study, r));
    }
    let own = place_of(study, reads).and_then(|i| study.varied.get(i));
    own.map_or((ParamKind::Real, Quantity::Real), |v| {
        (v.kind, setting.analysis.quantity_of(v))
    })
}

/// `12 measured values; known: Force; looked for: Thickness`.
pub(crate) fn told(setting: &Setting, study: &ParameterStudy, m: &Measurement) -> String {
    let count = |r: &MeasuredRow| {
        let both = m.columns.iter().zip(&r.values);
        both.filter(|(c, v)| matches!(c, Reads::Result(_)) && v.is_some())
            .count()
    };
    let count: usize = m.rows.iter().map(count).sum();
    let known: Vec<usize> = (m.columns.iter())
        .filter_map(|c| place_of(study, c))
        .collect();
    let names = |all: Vec<String>| match all.is_empty() {
        true => "-".to_owned(),
        false => all.join(", "),
    };
    let sought = |(i, v): (usize, &crate::analysis::Varied)| {
        let is_given = !matches!(v.values, VariedValues::Formula(_)) && !known.contains(&i);
        is_given.then(|| short_name(v))
    };
    let sought: Vec<String> = study.varied.iter().enumerate().filter_map(sought).collect();
    let known: Vec<String> = known
        .iter()
        .map(|i| short_name(&study.varied[*i]))
        .collect();
    let parts = [count.to_string(), names(known), names(sought)];
    filled(
        setting,
        "ana_measured_told",
        &[&parts[0], &parts[1], &parts[2]],
    )
}

/// A measured value: its row, the result (by its place among the courses),
/// what was measured, and how much a miss counts.
struct Seen {
    row: usize,
    of: usize,
    value: f64,
    counts: f64,
}

/// The measured rows on the courses.
struct Looked<'a> {
    fits: Vec<(DesignResult, Matters)>,
    runs: &'a Runs,
    /// Which inputs, by their numbers among those that count, are looked for.
    sought: Vec<usize>,
    /// For each measured row the place of its design; what is looked for is 0.
    places: Vec<Vec<f64>>,
    seen: Vec<Seen>,
}

impl Looked<'_> {
    fn place(&self, row: usize, sought: &[f64]) -> Vec<f64> {
        let mut out = self.places[row].clone();
        for (n, v) in self.sought.iter().zip(sought) {
            out[*n] = *v;
        }
        out
    }

    fn value(&self, s: &Seen, sought: &[f64]) -> Option<f64> {
        let trust = self.fits[s.of].1.trust.as_ref().ok()?;
        Some(trust.value(&self.place(s.row, sought)))
    }
}

/// The results that were measured, each once.
fn results(m: &Measurement) -> Vec<DesignResult> {
    let mut out: Vec<DesignResult> = Vec::new();
    for c in &m.columns {
        if let Reads::Result(r) = c {
            if !out.contains(r) {
                out.push(r.clone());
            }
        }
    }
    out
}

/// Looks for the inputs `m` does not name; what does not count stays as in
/// the design `row`.
pub(crate) fn find(
    setting: &Setting,
    study: &ParameterStudy,
    m: &Measurement,
    asked: &Asked,
    row: &[f64],
) -> Result<Found, String> {
    let results = results(m);
    let first = results
        .first()
        .ok_or_else(|| tr(setting.lang, "ana_measured_no_result").to_owned())?;
    let runs = Runs::beside(setting, study, first, &results, &asked.left_out);
    let mut fits = Vec::new();
    for r in &results {
        let own = Runs::beside(setting, study, r, &results, &asked.left_out);
        fits.push((r.clone(), course(setting, study, own, r, asked)?));
    }
    let known: Vec<(usize, usize)> = (m.columns.iter().enumerate())
        .filter_map(|(c, r)| Some((c, place_of(study, r)?)))
        .collect();
    for (_, i) in &known {
        if !runs.inputs.contains(i) {
            let name = short_name(&study.varied[*i]);
            return Err(filled(setting, "ana_measured_not_varied", &[&name]));
        }
    }
    let is_known = |i: &usize| known.iter().any(|k| k.1 == *i);
    let sought: Vec<usize> = (0..runs.inputs.len())
        .filter(|n| !is_known(&runs.inputs[*n]))
        .collect();
    for n in &sought {
        if runs.variables[*n].choices().is_some() {
            let name = runs.variables[*n].name.as_str();
            return Err(filled(setting, "ana_measured_material", &[name]));
        }
    }
    let mut looked = Looked {
        fits,
        runs: &runs,
        sought,
        places: Vec::new(),
        seen: Vec::new(),
    };
    for (at, r) in m.rows.iter().enumerate() {
        let mut place = vec![0.0; runs.inputs.len()];
        for (n, i) in runs.inputs.iter().enumerate() {
            let Some((column, _)) = known.iter().find(|k| k.1 == *i) else {
                continue;
            };
            let (v, line) = (&runs.variables[n], (at + 1).to_string());
            let Some(own) = r.values[*column] else {
                return Err(filled(setting, "ana_measured_lacks", &[&line, &v.name]));
            };
            // A hair beyond an end is rounding.
            let slack = 1e-9 * (v.high - v.low);
            if !(v.low - slack..=v.high + slack).contains(&own) {
                return Err(filled(setting, "ana_measured_outside", &[&line, &v.name]));
            }
            place[n] = own.clamp(v.low, v.high);
        }
        looked.places.push(place);
        for (c, value) in m.columns.iter().zip(&r.values) {
            let (Reads::Result(result), Some(value)) = (c, value) else {
                continue;
            };
            let of = results.iter().position(|o| o == result).unwrap_or(0);
            if r.weight > 0.0 {
                looked.seen.push(Seen {
                    row: at,
                    of,
                    value: *value,
                    counts: r.weight.sqrt(),
                });
            }
        }
    }
    // A result with large numbers or many values must not rule: each counts
    // by how much it changes, and by how often it was measured.
    let count_of = |of: usize| looked.seen.iter().filter(|s| s.of == of).count();
    let scales: Vec<f64> = (looked.fits.iter().enumerate())
        .map(|(of, (_, fit))| {
            let values = fit.runs.values.iter().copied();
            let spread = kangal_optimize::Moments::of(values).spread();
            1.0 / (spread * (count_of(of).max(1) as f64).sqrt())
        })
        .collect();
    looked
        .seen
        .iter_mut()
        .for_each(|s| s.counts *= scales[s.of]);
    let ranges: Vec<[f64; 2]> = (looked.sought.iter())
        .map(|n| [runs.variables[*n].low, runs.variables[*n].high])
        .collect();
    let mut misses = |at: &[f64]| -> Option<Vec<f64>> {
        let one = |s: &Seen| Some(s.counts * (looked.value(s, at)? - s.value));
        looked.seen.iter().map(one).collect()
    };
    let back = found_back(&ranges, looked.seen.len(), &mut misses).map_err(|e| match e {
        NotFound::NoInput => tr(setting.lang, "ana_measured_all_known").to_owned(),
        NotFound::TooFew { needed } => filled(
            setting,
            "ana_measured_too_few",
            &[&looked.seen.len().to_string(), &needed.to_string()],
        ),
        NotFound::NoValue => tr(setting.lang, "ana_scatter_no_share").to_owned(),
    })?;
    let mut designs: Vec<Vec<f64>> = Vec::new();
    // What is not told has no value to compute with.
    let is_told = back.untold.is_empty();
    for at in (0..looked.places.len()).filter(|_| is_told) {
        let place = looked.place(at, &back.at);
        let own = looked.runs.design_at(setting, study, row, &place)?;
        if !designs.contains(&own) {
            designs.push(own);
        }
    }
    Ok(Found {
        words: words(setting, study, &looked, &back),
        table: table(setting, study, &looked, &back),
        chart: chart(setting, study, &looked, &back),
        designs,
    })
}

fn words(setting: &Setting, study: &ParameterStudy, looked: &Looked, back: &Back) -> String {
    let (f, a) = (setting.format, setting.analysis);
    let varied = |n: usize| &study.varied[looked.runs.inputs[looked.sought[n]]];
    let names = |all: &[usize]| {
        let all: Vec<String> = all.iter().map(|n| short_name(varied(*n))).collect();
        all.join(", ")
    };
    let mut parts = Vec::new();
    for (n, at) in back.at.iter().enumerate() {
        let v = varied(n);
        // What is not told has no number.
        if back.untold.contains(&n) {
            continue;
        }
        let mut text = format!("{} = {}", short_name(v), value_text(a, v, *at, f));
        if let Some(sure) = back.sure[n].filter(|_| !back.at_end.contains(&n)) {
            let q = a.quantity_of(v);
            text += &format!(" \u{b1} {}", f.result(difference(q), sure));
        }
        parts.push(text);
    }
    let mut out = parts.join(", ");
    let mut add = |text: String| {
        if !out.is_empty() {
            out += ". ";
        }
        out += &text;
    };
    if !back.untold.is_empty() {
        add(filled(
            setting,
            "ana_measured_untold",
            &[&names(&back.untold)],
        ));
    }
    if !back.at_end.is_empty() {
        add(filled(
            setting,
            "ana_measured_at_end",
            &[&names(&back.at_end)],
        ));
    }
    for other in back.others.iter().take(3) {
        let all: Vec<String> = (other.iter().enumerate())
            .map(|(n, at)| {
                let v = varied(n);
                format!("{} = {}", short_name(v), value_text(a, v, *at, f))
            })
            .collect();
        add(filled(setting, "ana_measured_as_good", &[&all.join(", ")]));
    }
    if looked.seen.len() < back.at.len() + FREE {
        add(tr(setting.lang, "ana_measured_few_left").to_owned());
    }
    // The courses are off themselves.
    let errors = looked.fits.iter().filter_map(|(r, fit)| {
        let trust = fit.trust.as_ref().ok()?;
        let q = a.measures(study, r);
        let off = f.result(difference(q), trust.error());
        Some(format!("{} {off}", name_of(setting, study, r)))
    });
    let errors: Vec<String> = errors.collect();
    add(filled(
        setting,
        "ana_measured_course_off",
        &[&errors.join(", ")],
    ));
    out
}

/// Every measured value beside the one computed with what was found.
fn table(setting: &Setting, study: &ParameterStudy, looked: &Looked, back: &Back) -> Table {
    let f = setting.format;
    let heads = [
        "ana_col_measured_row",
        "ana_col_result",
        "ana_measured_measured",
        "ana_measured_found",
        "ana_col_measured_off",
    ];
    let row = |s: &Seen| {
        let result = &looked.fits[s.of].0;
        let q = setting.analysis.measures(study, result);
        let found = looked.value(s, &back.at).unwrap_or(f64::NAN);
        let off = match s.value != 0.0 {
            true => Cell::text(format!(
                "{:+.1} %",
                100.0 * (found - s.value) / s.value.abs()
            )),
            false => Cell::text("-"),
        };
        vec![
            Cell::text((s.row + 1).to_string()),
            Cell::text(name_of(setting, study, result)),
            Cell::text(f.result(q, s.value)),
            Cell::text(f.result(q, found)),
            off,
        ]
    };
    Table {
        heads: heads.map(|h| tr(setting.lang, h).to_owned()).to_vec(),
        rows: looked.seen.iter().map(row).collect(),
    }
}

/// The first measured result over the first input that was known, or over the
/// rows.
fn chart(setting: &Setting, study: &ParameterStudy, looked: &Looked, back: &Back) -> Chart {
    let (f, a) = (setting.format, setting.analysis);
    let Some((result, _)) = looked.fits.first() else {
        return Chart::default();
    };
    let q = a.measures(study, result);
    let known = (0..looked.runs.inputs.len()).find(|n| !looked.sought.contains(n));
    let v = known.map(|n| (n, &study.varied[looked.runs.inputs[n]]));
    let x = |s: &Seen| match v {
        Some((n, v)) => f.to_display(a.quantity_of(v), looked.places[s.row][n]),
        None => (s.row + 1) as f64,
    };
    let line = |key: &str, of: &dyn Fn(&Seen) -> f64| {
        let own = looked.seen.iter().filter(|s| s.of == 0);
        let mut points: Vec<[f64; 2]> = own.map(|s| [x(s), f.to_display(q, of(s))]).collect();
        points.sort_by(|a, b| a[0].total_cmp(&b[0]));
        Series {
            name: tr(setting.lang, key).to_owned(),
            points,
        }
    };
    let title = match v {
        Some((_, v)) => head(&short_name(v), f, a.quantity_of(v)),
        None => tr(setting.lang, "ana_col_measured_row").to_owned(),
    };
    let found = |s: &Seen| looked.value(s, &back.at).unwrap_or(f64::NAN);
    Chart {
        x: axis(title),
        y: axis(head(&name_of(setting, study, result), f, q)),
        series: vec![
            line("ana_measured_measured", &|s| s.value),
            line("ana_measured_found", &found),
        ],
    }
}

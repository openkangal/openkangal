// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a parameter study as a table, one of them with everything it
//! gave, and a result over the first parameter as a chart (docs/design/
//! parameter-study.md, "What is shown").

use super::inputs::{short_name, value_text};
use super::results::{broken_text, name_of, offered, refused, usual_key, Offered};
use super::Setting;
use crate::analysis::{
    CaseNumbers, DesignOutcome, DesignResult, DesignRow, Designs, ItemId, ParameterStudy, Varied,
    VariedValues,
};
use crate::command::{Axis, Chart, Series};
use crate::i18n::tr;
use crate::result_tables::number_cell;
use crate::table::{head, Cell, Table};

/// The results of a case, in the order of the columns.
const OF_CASE: [DesignResult; 5] = [
    DesignResult::VonMises,
    DesignResult::Displacement,
    DesignResult::Safety,
    DesignResult::Frequency,
    DesignResult::LoadFactor,
];

/// The rows of `study` whose numbers are known, with the usual ones of each
/// case.
fn solved(study: &ParameterStudy) -> impl Iterator<Item = (&DesignRow, &[CaseNumbers])> {
    let rows = study.outcome.iter().flat_map(|t| &t.rows);
    rows.filter_map(|r| match &r.outcome {
        DesignOutcome::Solved { cases, .. } => Some((r, cases.as_slice())),
        DesignOutcome::Failed(_) => None,
    })
}

/// What a column has: a usual result of one case, or a result of the design.
type Column = (Option<usize>, DesignResult);

/// The usual results some row has, with the case each is of; the mass is of
/// none.
fn usual_columns(study: &ParameterStudy) -> Vec<Column> {
    let count = study.outcome.as_ref().map_or(0, |t| t.cases.len());
    let gives = |case: usize, result: &DesignResult| {
        solved(study).any(|(_, all)| all.get(case).is_some_and(|c| c.of(result).is_some()))
    };
    let mut out = vec![(None, DesignResult::Mass)];
    for case in 0..count {
        let own = OF_CASE.into_iter().filter(|r| gives(case, r));
        out.extend(own.map(|r| (Some(case), r)));
    }
    out
}

/// The columns of the table: the usual results, those the user asks something
/// of or looks at (`shown`), or with `everything` all there are.
fn columns(
    setting: &Setting,
    study: &ParameterStudy,
    shown: &DesignResult,
    everything: bool,
) -> Vec<Column> {
    let mut out = usual_columns(study);
    let asked = |r: &DesignResult| {
        r == shown
            || matches!(r, DesignResult::Formula(_))
            || study.limit_of(r).is_some()
            || study.order.iter().any(|w| w.result == *r)
    };
    for o in offered(setting, study) {
        // The usual ones have a column for each case already.
        let is_own = matches!(o.result, DesignResult::Number(_) | DesignResult::Formula(_));
        if is_own && (everything || asked(&o.result)) {
            out.push((None, o.result));
        }
    }
    out
}

fn case_name(setting: &Setting, study: &ParameterStudy, case: usize) -> String {
    let id: Option<&ItemId> = study.outcome.as_ref().and_then(|t| t.cases.get(case));
    let study = id.and_then(|id| setting.analysis.study(*id));
    study.map_or_else(String::new, |s| s.name.clone())
}

fn value_cell(setting: &Setting, v: &Varied, value: f64) -> Cell {
    match &v.values {
        VariedValues::Materials(_) => {
            Cell::text(value_text(setting.analysis, v, value, setting.format))
        }
        _ => Cell::of(setting.format, setting.analysis.quantity_of(v), value),
    }
}

/// How the mesh of a design came about, when it was to follow that of the first.
fn mesh_text(setting: &Setting, row: &DesignRow) -> String {
    let with = |key: &str, what: &str| tr(setting.lang, key).replacen("{}", what, 1);
    match (&row.mesh_kept, &row.meshed_anew) {
        (_, Some(why)) => with("ana_design_mesh_new", why),
        (Some(kept), None) => with("ana_design_mesh_kept", &format!("{:.0}", 100.0 * kept)),
        (None, None) => "-".into(),
    }
}

/// Every design with its numbers and why it is refused; `everything`: with
/// all numbers of all cases, as a file has them.
pub(crate) fn table(
    setting: &Setting,
    study: &ParameterStudy,
    shown: &DesignResult,
    everything: bool,
) -> Table {
    let (lang, f, a) = (setting.lang, setting.format, setting.analysis);
    let Some(outcome) = &study.outcome else {
        return Table::default();
    };
    let columns = columns(setting, study, shown, everything);
    let several = outcome.cases.len() > 1;
    let varied = study.varied.iter();
    let mut heads: Vec<String> = varied
        .map(|v| head(&short_name(v), f, a.quantity_of(v)))
        .collect();
    let is_ordered = !study.order.is_empty();
    if is_ordered {
        heads.push(tr(lang, "ana_col_design_place").to_owned());
    }
    let measures: Vec<_> = columns.iter().map(|c| a.measures(study, &c.1)).collect();
    heads.extend(columns.iter().zip(&measures).map(|((case, result), q)| {
        let name = match case.filter(|_| several) {
            Some(case) => {
                let key = usual_key(result);
                format!("{}: {}", case_name(setting, study, case), tr(lang, key))
            }
            None => name_of(setting, study, result),
        };
        head(&name, f, *q)
    }));
    let has_meshes = outcome.follow.is_some();
    if has_meshes {
        heads.push(tr(lang, "ana_col_design_mesh").to_owned());
    }
    heads.push(tr(lang, "ana_col_refused").to_owned());
    let places = a.places(study);
    let row = |(i, r): (usize, &DesignRow)| {
        let own = study.varied.iter().zip(&r.values);
        let mut cells: Vec<Cell> = own.map(|(v, x)| value_cell(setting, v, *x)).collect();
        if is_ordered {
            let place = places.get(i).copied().flatten();
            cells.push(Cell::text(place.map_or("-".to_owned(), |p| p.to_string())));
        }
        match &r.outcome {
            DesignOutcome::Solved { cases, .. } => {
                let all = columns.iter().zip(&measures);
                cells.extend(all.map(|((case, result), q)| {
                    let value = match case {
                        Some(case) => cases.get(*case).and_then(|c| c.of(result)),
                        None => a.result_of(study, r, result),
                    };
                    number_cell(f, *q, value)
                }));
            }
            DesignOutcome::Failed(_) => {
                cells.push(Cell::text(tr(lang, "ana_design_not_computed")));
                cells.extend(columns.iter().skip(1).map(|_| Cell::text("-")));
            }
        }
        if has_meshes {
            cells.push(Cell::text(mesh_text(setting, r)));
        }
        cells.push(Cell::text(refused(setting, study, r)));
        cells
    };
    Table {
        rows: outcome.rows.iter().enumerate().map(row).collect(),
        heads,
    }
}

/// Everything the design of row `at` gave, and on finer meshes, when it was
/// computed there too, with the change in percent.
pub(crate) fn one_design(setting: &Setting, study: &ParameterStudy, at: usize) -> Table {
    let (lang, f, a) = (setting.lang, setting.format, setting.analysis);
    let row = study.outcome.as_ref().and_then(|t| t.rows.get(at));
    let Some(row) = row.filter(|r| matches!(r.outcome, DesignOutcome::Solved { .. })) else {
        return Table::default();
    };
    let mut heads = vec![
        tr(lang, "ana_col_result").to_owned(),
        tr(lang, "ana_col_value").to_owned(),
    ];
    if row.finer.is_some() {
        heads.push(tr(lang, "ana_col_finer").to_owned());
        heads.push(tr(lang, "ana_col_finer_change").to_owned());
    }
    heads.push(tr(lang, "ana_col_refused").to_owned());
    let broken = a.broken(study, row);
    let line = |o: Offered| {
        let value = a.result_of(study, row, &o.result);
        let shown = |v: Option<f64>| v.map_or("-".to_owned(), |v| f.result(o.quantity, v));
        let mut cells = vec![Cell::text(o.name), Cell::text(shown(value))];
        if let Some(finer) = &row.finer {
            let other = a.result_in(study, row, finer, &o.result);
            let change = value.zip(other).filter(|(v, _)| *v != 0.0);
            let change = change.map(|(v, other)| 100.0 * (other - v) / v.abs());
            cells.push(Cell::text(shown(other)));
            cells.push(Cell::text(
                change.map_or("-".to_owned(), |c| format!("{c:+.1} %")),
            ));
        }
        let own = broken.iter().find(|b| b.goal.result == o.result);
        let why = own.map(|b| broken_text(setting, study, b));
        cells.push(Cell::text(why.unwrap_or_default()));
        cells
    };
    Table {
        heads,
        rows: offered(setting, study).into_iter().map(line).collect(),
    }
}

/// `result` over the first parameter: a line for each case, and for each
/// group of values of the other parameters.
pub(crate) fn chart(setting: &Setting, study: &ParameterStudy, result: &DesignResult) -> Chart {
    let (lang, f, a) = (setting.lang, setting.format, setting.analysis);
    let Some(first) = study.varied.first() else {
        return Chart::default();
    };
    let name = name_of(setting, study, result);
    let q = a.measures(study, result);
    let along = a.quantity_of(first);
    let is_own = matches!(result, DesignResult::Number(_) | DesignResult::Formula(_));
    let cases: Vec<Option<usize>> = match is_own {
        true => vec![None],
        false => (usual_columns(study).iter())
            .filter(|c| c.1 == *result)
            .map(|c| c.0)
            .collect(),
    };
    // Row by row the other values go along with the first, as do those that
    // follow from it: they make no line of their own.
    let is_apart = |v: &Varied| {
        study.plan.is_none()
            && study.designs == Designs::Every
            && !matches!(v.values, VariedValues::Formula(_))
    };
    let mut lines: Vec<(Option<usize>, Vec<f64>, Series)> = Vec::new();
    for (row, numbers) in solved(study) {
        let Some((x, others)) = row.values.split_first() else {
            continue;
        };
        let rest = study.varied[1..].iter().zip(others);
        let rest: Vec<(&Varied, f64)> = (rest.filter(|(v, _)| is_apart(v)))
            .map(|(v, value)| (v, *value))
            .collect();
        let others: Vec<f64> = rest.iter().map(|r| r.1).collect();
        for case in &cases {
            let value = match case {
                Some(case) => numbers.get(*case).and_then(|c| c.of(result)),
                None => a.result_of(study, row, result),
            };
            let Some(value) = value else { continue };
            let point = [f.to_display(along, *x), f.to_display(q, value)];
            let own = lines.iter().position(|l| l.0 == *case && l.1 == others);
            let own = own.unwrap_or_else(|| {
                let mut names = Vec::new();
                if let Some(case) = case.filter(|_| cases.len() > 1) {
                    names.push(case_name(setting, study, case));
                }
                names.extend(rest.iter().map(|(v, value)| {
                    format!("{} = {}", short_name(v), value_text(a, v, *value, f))
                }));
                if names.is_empty() {
                    names.push(name.clone());
                }
                let series = Series {
                    name: names.join(", "),
                    points: Vec::new(),
                };
                lines.push((*case, others.clone(), series));
                lines.len() - 1
            });
            lines[own].2.points.push(point);
        }
    }
    let mut series: Vec<Series> = lines.into_iter().map(|l| l.2).collect();
    for s in &mut series {
        s.points.sort_by(|a, b| a[0].total_cmp(&b[0]));
    }
    if let Some(goal) = study.limit_of(result) {
        let xs = || series.iter().flat_map(|s| &s.points).map(|p| p[0]);
        let ends = [xs().reduce(f64::min), xs().reduce(f64::max)];
        if let [Some(from), Some(to)] = ends {
            let limit = f.to_display(q, goal.limit);
            series.push(Series {
                name: tr(lang, "ana_design_limit").to_owned(),
                points: vec![[from, limit], [to, limit]],
            });
        }
    }
    let axis = |title| Axis {
        title,
        logarithmic: false,
    };
    Chart {
        x: axis(head(&short_name(first), f, along)),
        y: axis(head(&name, f, q)),
        series,
    }
}

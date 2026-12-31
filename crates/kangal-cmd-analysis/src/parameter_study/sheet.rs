// SPDX-License-Identifier: AGPL-3.0-or-later
//! A list of designs from a table, as a spreadsheet writes it (docs/design/
//! parameter-study.md, "Designs from a table"): the first line names the
//! inputs, each other line is a design. Numbers are in the units shown, or
//! have one of their own; a material is written by its name.

use super::inputs::named;
use crate::analysis::{Analysis, Designs, ParameterStudy, VariedValues};
use crate::i18n::{tr, Lang};
use crate::material::Library;
use crate::params::ParamKind;
use crate::units::{NumberFormat, Quantity};
use kangal_base::csv;

/// A cell as a value of `quantity`; a comma may be the decimal one.
pub(super) fn value(
    cell: &str,
    separator: char,
    kind: ParamKind,
    quantity: Quantity,
    f: &NumberFormat,
) -> Option<f64> {
    let v = match csv::number(cell, separator) {
        Some(v) => f.from_display(quantity, v),
        None => f.parse_quantity(quantity, cell).ok()?,
    };
    let fits = kind != ParamKind::Integer || v.fract() == 0.0;
    (v.is_finite() && fits).then_some(v)
}

/// The name in a head without the unit a saved table writes behind it.
pub(super) fn without_unit(head: &str) -> &str {
    match head.strip_suffix(')').and_then(|h| h.rsplit_once(" (")) {
        Some((name, _)) => name,
        None => head,
    }
}

/// Gives the inputs of `study` the values of the table `text`, a design for
/// each line; the inputs have to be chosen already. Columns of anything else,
/// such as the results of a saved table, are left out. Else in words what is
/// wrong; `study` stays as it was.
pub(crate) fn read(
    study: &mut ParameterStudy,
    a: &Analysis,
    text: &str,
    library: &Library,
    f: &NumberFormat,
    lang: Lang,
) -> Result<(), String> {
    let separator = csv::separator(text);
    let rows = csv::rows(text, separator).rows;
    let Some((heads, rows)) = rows.split_first().filter(|(_, rows)| !rows.is_empty()) else {
        return Err(tr(lang, "ana_vary_sheet_empty").to_owned());
    };
    let mut varied = study.varied.clone();
    for (at, v) in varied.iter_mut().enumerate() {
        if matches!(v.values, VariedValues::Formula(_)) {
            continue;
        }
        let is_own = |head: &String| {
            let all = [head.as_str(), without_unit(head)];
            all.iter()
                .any(|h| named(study, h).is_some_and(|n| n.0 == at))
        };
        let column = heads.cells.iter().position(is_own).ok_or_else(|| {
            let text = tr(lang, "ana_vary_sheet_lacks");
            text.replacen("{}", &v.name, 1)
        })?;
        let wrong = |line: usize, cell: &str| {
            let text = tr(lang, "ana_vary_sheet_wrong");
            [line.to_string(), v.name.clone(), cell.to_owned()]
                .iter()
                .fold(text.to_owned(), |t, part| t.replacen("{}", part, 1))
        };
        let quantity = a.quantity_of(v);
        let mut values = Vec::new();
        let mut materials = match &v.values {
            VariedValues::Materials(_) => Some(Vec::new()),
            _ => None,
        };
        for row in rows {
            let cell = row.cells.get(column).map_or("", |c| c.as_str());
            match &mut materials {
                Some(all) => {
                    let own = library.find(cell).ok_or_else(|| wrong(row.line, cell))?;
                    all.push(own);
                }
                None => {
                    let own = value(cell, separator, v.kind, quantity, f);
                    values.push(own.ok_or_else(|| wrong(row.line, cell))?);
                }
            }
        }
        v.values = match materials {
            Some(all) => VariedValues::Materials(all),
            None => VariedValues::List(values),
        };
    }
    study.varied = varied;
    study.designs = Designs::Together;
    study.plan = None;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Varied;
    use crate::params::{ParamId, ParamRef};

    fn study() -> ParameterStudy {
        let varied = |id, name: &str, kind| Varied {
            document: "part".into(),
            parameter: ParamRef::User(ParamId(id)),
            name: name.into(),
            kind,
            values: VariedValues::List(Vec::new()),
        };
        ParameterStudy {
            varied: vec![
                varied(1, "Pad.1\\FirstLimit\\Length", ParamKind::Length),
                varied(2, "Ribs", ParamKind::Integer),
            ],
            ..ParameterStudy::default()
        }
    }

    fn taken(text: &str) -> Result<Vec<Vec<f64>>, String> {
        let mut own = study();
        let (a, f) = (Analysis::new(), NumberFormat::default());
        read(&mut own, &a, text, &Library::default(), &f, Lang::En)?;
        Ok(own.wanted(&a).unwrap())
    }

    #[test]
    fn a_table_makes_a_design_of_each_line() {
        let text = "Ribs;Pad.1 Length (mm);Mass (kg)\n3;12,5;0.4\n3;2 cm;-\n4;12,5;\n";
        let rows = [[12.5, 3.0], [20.0, 3.0], [12.5, 4.0]];
        assert_eq!(taken(text).unwrap(), rows);
    }

    #[test]
    fn what_is_wrong_is_said_with_its_line() {
        assert!(taken("Ribs\n3\n").unwrap_err().contains("Pad.1"));
        let text = "Ribs,Pad.1 Length\n3,12\n2.5,12\n";
        let why = taken(text).unwrap_err();
        assert!(why.contains('3') && why.contains("Ribs"), "{why}");
        assert!(taken("Ribs,Pad.1 Length\n").is_err());
        assert!(taken("").is_err());
    }
}

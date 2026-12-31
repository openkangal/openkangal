// SPDX-License-Identifier: AGPL-3.0-or-later
//! The table of the versions of a product as it is shown and typed
//! (docs/design/product-versions.md): a line for each version, a column for
//! each thing one of them sets.

use crate::command::{Cell as Shown, Cx, Sheet, SheetRow};
use crate::doc::Document;
use crate::i18n::{tr, Lang};
use crate::params::value::{read_words, truth_word, Held};
use crate::params::ParamKind;
use crate::product_versions::{Cell, Column, Refusal, Version, VersionId, Versions};
use crate::variant::Which;

/// The columns before those of the cells.
const HEADS: [&str; 4] = [
    "f_ver_col_name",
    "f_ver_col_from",
    "f_ver_col_number",
    "f_ver_col_description",
];
pub(super) const FIXED: usize = HEADS.len();

/// What the column is headed with.
pub(super) fn label(doc: &Document, column: &Column, lang: Lang) -> String {
    let p = doc.product();
    let instance = |c: &u64| {
        let c = p.and_then(|p| p.component(*c));
        c.map_or_else(String::new, |c| c.instance.clone())
    };
    match column {
        Column::On(c) => instance(c),
        Column::Shows(c) => tr(lang, "ver_shows").replacen("{}", &instance(c), 1),
        Column::Holds(k) => p
            .and_then(|p| p.constraint(*k))
            .map_or_else(String::new, |k| k.name.clone()),
        Column::Value(r) => doc.param_label(r),
    }
}

/// What the document of component `c` offers.
pub(super) fn offered(cx: &Cx, c: u64) -> Vec<Which> {
    let p = cx.doc.product();
    let id = p.and_then(|p| p.component(c)).and_then(|c| c.document());
    let all = id.and_then(|id| cx.constraints.choices.get(id));
    all.map_or_else(Vec::new, |all| all.as_ref().clone())
}

/// The name a component's row or version has now, else had.
fn name_of(cx: &Cx, c: u64, which: &Which) -> String {
    let now = offered(cx, c).into_iter().find(|w| w.same(which));
    now.as_ref().unwrap_or(which).name().to_owned()
}

/// A cell in words, as it is typed.
fn words(cx: &Cx, cell: &Cell, lang: Lang) -> String {
    match cell {
        Cell::On { on, .. } | Cell::Holds { on, .. } => truth_word(*on).to_owned(),
        Cell::Shows { component, which } => match which {
            Some(which) => name_of(cx, *component, which),
            None => tr(lang, "ver_as_it_stands").to_owned(),
        },
        Cell::Value {
            parameter,
            value,
            text,
        } => {
            let kind = cx.doc.param_value(parameter).map(|v| v.1);
            match kind.unwrap_or(ParamKind::Real) {
                kind if kind.is_words() => text.clone(),
                ParamKind::Truth => truth_word(*value != 0.0).to_owned(),
                kind => cx.options.number_format().param_text(kind, *value),
            }
        }
    }
}

/// The table. A cell a version takes from the one it comes from stands in
/// brackets.
pub(super) fn sheet(cx: &Cx, versions: &Versions, lang: Lang) -> Sheet {
    let columns = versions.columns();
    let names = |but: VersionId| {
        let others = versions.list.iter().filter(move |v| v.id != but);
        others.map(|v| v.name.clone()).collect::<Vec<_>>()
    };
    let line = |(i, v): (usize, &Version)| {
        let from = v.parent.and_then(|p| versions.version(p));
        let from = from.map_or("", |p| p.name.as_str());
        let mut cells = vec![
            Shown::typed(&v.name, true),
            Shown::chosen(from, names(v.id), i > 0),
            Shown::typed(v.part_number.clone().unwrap_or_default(), true),
            Shown::typed(v.description.clone().unwrap_or_default(), true),
        ];
        for column in &columns {
            let own = v.cell(column).is_some();
            let cell = versions.cell(v.id, column);
            let text = cell.map_or_else(String::new, |c| words(cx, c, lang));
            let text = if own { text } else { format!("({text})") };
            cells.push(match column {
                Column::On(_) | Column::Holds(_) => {
                    Shown::chosen(text, [truth_word(true), truth_word(false)], true)
                }
                Column::Shows(c) => {
                    let all = offered(cx, *c);
                    let all = all.iter().map(|w| w.name().to_owned());
                    let stands = tr(lang, "ver_as_it_stands").to_owned();
                    Shown::chosen(text, std::iter::once(stands).chain(all), true)
                }
                Column::Value(_) => Shown::typed(text, true),
            });
        }
        SheetRow::of(cells)
    };
    let heads = HEADS.iter().map(|k| tr(lang, k).to_owned());
    let own = columns.iter().map(|c| label(&cx.doc, c, lang));
    Sheet {
        columns: heads.chain(own).collect(),
        rows: versions.list.iter().enumerate().map(line).collect(),
    }
}

/// What `text` typed under `column` means; none: as the version it comes
/// from.
pub(super) fn read(
    cx: &Cx,
    column: &Column,
    text: &str,
    lang: Lang,
) -> Result<Option<Cell>, &'static str> {
    let text = text.trim();
    let inherited = text.starts_with('(') && text.ends_with(')');
    if text.is_empty() || inherited {
        return Ok(None);
    }
    let truth = |text: &str| match read_words(text, ParamKind::Truth, &[]) {
        Ok(Held::Truth(yes)) => Ok(yes),
        _ => Err("err_version_yes_no"),
    };
    Ok(Some(match column {
        Column::On(c) => Cell::On {
            component: *c,
            on: truth(text)?,
        },
        Column::Holds(k) => Cell::Holds {
            constraint: *k,
            on: truth(text)?,
        },
        Column::Shows(c) if text == tr(lang, "ver_as_it_stands") => Cell::Shows {
            component: *c,
            which: None,
        },
        Column::Shows(c) => {
            let found = offered(cx, *c).into_iter().find(|w| w.name() == text);
            Cell::Shows {
                component: *c,
                which: Some(found.ok_or("err_version_no_size")?),
            }
        }
        Column::Value(r) => {
            let (_, kind) = cx.doc.param_value(r).ok_or("err_version_cell")?;
            let held = match kind.is_number() {
                true => {
                    let format = cx.options.number_format();
                    let value = format.parse(kind, text);
                    Held::Number(value.map_err(|_| "err_version_value")?)
                }
                false => {
                    read_words(text, kind, cx.doc.choices_of(r)).map_err(|_| "err_version_value")?
                }
            };
            Cell::Value {
                parameter: r.clone(),
                value: held.number(),
                text: held.words().to_owned(),
            }
        }
    }))
}

/// Writes `text` into cell `(row, column)` of the table.
pub(super) fn write(
    cx: &Cx,
    doc: &mut Document,
    (row, column): (usize, usize),
    text: &str,
    lang: Lang,
) -> Result<(), &'static str> {
    let versions = doc.versions().ok_or("err_version_gone")?;
    let v = versions.list.get(row).ok_or("err_version_gone")?.clone();
    let done = match column {
        0 => doc.rename_version(v.id, text),
        1 => {
            let parent = versions.list.iter().find(|p| p.name == text.trim());
            let parent = parent.map(|p| p.id).ok_or("err_version_gone")?;
            doc.set_version_parent(v.id, parent)
        }
        2 => doc.describe_version(v.id, text, v.description.as_deref().unwrap_or("")),
        3 => doc.describe_version(v.id, v.part_number.as_deref().unwrap_or(""), text),
        _ => {
            let columns = versions.columns();
            let column = columns.get(column - FIXED).ok_or("err_version_cell")?;
            match read(cx, column, text, lang)? {
                Some(cell) => doc.set_version_cell(v.id, cell),
                // The first version always says something.
                None if row == 0 => return Err("err_version_first_empty"),
                None => doc.clear_version_cell(v.id, column),
            }
        }
    };
    done.map_err(Refusal::key)
}

/// The column a head of a pasted table means: one there is, else a component
/// by its name (its size when it is headed so), a constraint or a parameter.
fn column_headed(cx: &Cx, doc: &Document, head: &str, lang: Lang) -> Option<Column> {
    let known = doc.versions().map(Versions::columns).unwrap_or_default();
    if let Some(c) = known.into_iter().find(|c| label(doc, c, lang) == head) {
        return Some(c);
    }
    let p = doc.product()?;
    for c in p.all() {
        if c.instance == head {
            return Some(Column::On(c.id));
        }
        let shows = Column::Shows(c.id);
        if label(doc, &shows, lang) == head && !offered(cx, c.id).is_empty() {
            return Some(shows);
        }
    }
    if let Some(r) = doc.resolve_param(head) {
        return Some(Column::Value(r));
    }
    let k = p.constraints.iter().find(|k| k.name == head)?;
    Some(Column::Holds(k.id))
}

/// Takes a whole table as text, its heads in the first line: lines are found
/// by the name of the version, columns by their heads. New versions and
/// columns are added; versions the text does not name stay.
pub(super) fn paste(
    cx: &Cx,
    doc: &mut Document,
    text: &str,
    lang: Lang,
) -> Result<(), &'static str> {
    let (heads, rows) = crate::params::table::read_text(text).map_err(|_| "err_version_table")?;
    let fixed = HEADS.map(|k| tr(lang, k));
    if heads[0].trim() != fixed[0] {
        return Err("err_version_head");
    }
    let mut places: Vec<usize> = Vec::new();
    for head in &heads {
        let head = head.trim();
        if let Some(k) = fixed.iter().position(|f| *f == head) {
            places.push(k);
            continue;
        }
        let column = column_headed(cx, doc, head, lang).ok_or("err_version_column")?;
        if doc.versions().is_none() {
            // Any table has a first line: the product as it stands.
            super::begin(doc)?;
        }
        super::add_column(doc, &column)?;
        let columns = doc.versions().map(Versions::columns).unwrap_or_default();
        let at = columns.iter().position(|c| *c == column);
        places.push(FIXED + at.ok_or("err_version_cell")?);
    }
    if doc.versions().is_none() {
        super::begin(doc)?;
    }
    let line = |doc: &Document, name: &str| {
        let list = doc
            .versions()
            .map(|v| v.list.as_slice())
            .unwrap_or_default();
        list.iter().position(|v| v.name == name)
    };
    // All lines first: a version may come from one further down.
    for row in &rows {
        if line(doc, row[0].trim()).is_none() {
            doc.add_version(&row[0]).map_err(Refusal::key)?;
        }
    }
    for row in &rows {
        let at = line(doc, row[0].trim()).ok_or("err_version_gone")?;
        for (text, place) in row.iter().zip(&places).skip(1) {
            let empty = text.trim().is_empty();
            // What the first line leaves empty stays as it is.
            let is_from = *place == 1;
            if (at == 0 && (is_from || (empty && *place >= FIXED))) || (is_from && empty) {
                continue;
            }
            write(cx, doc, (at, *place), text, lang)?;
        }
    }
    Ok(())
}

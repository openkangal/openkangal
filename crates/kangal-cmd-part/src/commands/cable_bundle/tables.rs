// SPDX-License-Identifier: AGPL-3.0-or-later
//! The three tables of the Cable Bundle dialog: points, runs and wires. The
//! last row of each is empty; what is typed there begins a new one.

use crate::cable_bundle::{BundleRun, BundleWire, CableBundle, RunForm, Worked};
use crate::command::{number_text, Cell, Sheet, SheetRow};

pub(in crate::commands) type Refused = Result<(), &'static str>;

/// A form typed as `slack` alone: longer by this part.
const SLACK: f64 = 0.01;

pub(in crate::commands) fn mm(v: f64) -> String {
    number_text(v, 3)
}

/// A number that is left empty when it says nothing.
pub(in crate::commands) fn unless_zero(v: f64) -> String {
    if v == 0.0 {
        String::new()
    } else {
        mm(v)
    }
}

pub(in crate::commands) fn sheet(columns: &[&str], rows: Vec<SheetRow>) -> Sheet {
    Sheet {
        columns: columns.iter().map(|c| (*c).to_owned()).collect(),
        rows,
    }
}

/// A number; an empty cell is 0.
pub(in crate::commands) fn number(text: &str) -> Result<f64, &'static str> {
    let text = text.trim();
    if text.is_empty() {
        return Ok(0.0);
    }
    let v = text.replace(',', ".").parse::<f64>();
    v.ok().filter(|v| v.is_finite()).ok_or("err_cable_number")
}

/// `x`, `-z` or three numbers; empty: none.
pub(in crate::commands) fn direction(text: &str) -> Result<Option<[f64; 3]>, &'static str> {
    let text = text.trim().to_lowercase();
    if text.is_empty() {
        return Ok(None);
    }
    let (sign, axis) = match text.strip_prefix('-') {
        Some(rest) => (-1.0, rest),
        None => (1.0, text.strip_prefix('+').unwrap_or(&text)),
    };
    if let Some(k) = ["x", "y", "z"].iter().position(|a| *a == axis) {
        let mut out = [0.0; 3];
        out[k] = sign;
        return Ok(Some(out));
    }
    let parts = text.split([';', ' ', '\t']).filter(|t| !t.is_empty());
    let numbers = parts.map(number).collect::<Result<Vec<_>, _>>()?;
    let three = <[f64; 3]>::try_from(numbers).map_err(|_| "err_cable_direction_text")?;
    let some = three.iter().any(|v| *v != 0.0);
    some.then_some(Some(three))
        .ok_or("err_cable_direction_text")
}

fn form(text: &str) -> Result<RunForm, &'static str> {
    let text = text.trim().to_lowercase();
    let positive = |v: f64| {
        if v >= 0.0 {
            Ok(v)
        } else {
            Err("err_cable_form")
        }
    };
    match text.as_str() {
        "" | "tight" => return Ok(RunForm::Tight),
        "slack" => return Ok(RunForm::Slack(SLACK)),
        _ => {}
    }
    let part = text.strip_prefix("slack").unwrap_or(&text).trim();
    if let Some(cent) = part.strip_suffix('%') {
        let v = number(cent).map_err(|_| "err_cable_form")?;
        return positive(v / 100.0).map(RunForm::Slack);
    }
    let v = number(text.trim_end_matches("mm")).map_err(|_| "err_cable_form")?;
    positive(v).map(RunForm::Length)
}

fn form_text(form: RunForm) -> String {
    match form {
        RunForm::Tight => "tight".into(),
        RunForm::Slack(part) => format!("{} %", number_text(100.0 * part, 3)),
        RunForm::Length(v) => format!("{} mm", mm(v)),
    }
}

fn groups(text: &str) -> Vec<String> {
    let names = text.split([',', ';']).map(str::trim);
    names.filter(|n| !n.is_empty()).map(String::from).collect()
}

pub(super) fn points(data: &CableBundle, worked: Option<&Worked>) -> Sheet {
    let typed = |t: String| Cell::typed(t, true);
    let mut rows = Vec::new();
    for (i, p) in data.points.iter().enumerate() {
        let mut cells = vec![typed(p.name.clone())];
        let found = worked.and_then(|w| w.points.get(i)).map(|w| w.0.to_array());
        cells.extend((0..3).map(|k| match (&p.place, found) {
            (None, _) => typed(mm(p.at[k])),
            (Some(_), Some(at)) => Cell::text(mm(at[k])),
            (Some(_), None) => Cell::text("picked"),
        }));
        cells.push(match (&p.direction, p.along) {
            (Some(_), _) => Cell::text("picked"),
            (None, Some(d)) => typed(d.map(mm).join("; ")),
            (None, None) => typed(String::new()),
        });
        cells.push(typed(unless_zero(p.straight)));
        rows.push(SheetRow::of(cells));
    }
    rows.push(SheetRow::of(vec![typed(String::new()); 6]));
    sheet(
        &[
            "Point",
            "x, mm",
            "y, mm",
            "z, mm",
            "Direction",
            "Straight on, mm",
        ],
        rows,
    )
}

pub(super) fn runs(data: &CableBundle, worked: Option<&Worked>) -> Sheet {
    let names: Vec<&str> = data.points.iter().map(|p| p.name.as_str()).collect();
    let end = |name: &str| Cell::chosen(name, names.iter().copied(), true);
    let typed = |t: String| Cell::typed(t, true);
    let mut rows = Vec::new();
    for i in 0..=data.runs.len() {
        let new = BundleRun::default();
        let is_new = i == data.runs.len();
        let r = data.runs.get(i).unwrap_or(&new);
        let own = |t: String| typed(if is_new { String::new() } else { t });
        let mut cells = vec![
            Cell::text((i + 1).to_string()),
            end(&r.from),
            end(&r.to),
            own(form_text(r.form)),
            typed(r.diameter.map_or_else(String::new, mm)),
            typed(unless_zero(r.sleeve)),
            typed(r.not.join(", ")),
        ];
        let found = worked.and_then(|w| w.runs.get(i));
        cells.extend(match found {
            Some(w) => [
                number_text(w.length, 1),
                number_text(w.diameter, 2),
                match w.least.0 {
                    radius if radius < 1e6 => number_text(radius, 1),
                    _ => "straight".into(),
                },
            ]
            .map(Cell::text),
            None => [""; 3].map(Cell::text),
        });
        rows.push(SheetRow::of(cells));
    }
    sheet(
        &[
            "Run",
            "From",
            "To",
            "Tight, slack % or mm",
            "Diameter, mm",
            "Sleeve wall, mm",
            "Not for groups",
            "Length, mm",
            "Thickness, mm",
            "Least radius, mm",
        ],
        rows,
    )
}

pub(super) fn wires(data: &CableBundle, worked: Option<&Worked>) -> Sheet {
    let names: Vec<&str> = data.points.iter().map(|p| p.name.as_str()).collect();
    let end = |name: &str| Cell::chosen(name, names.iter().copied(), true);
    let typed = |t: String| Cell::typed(t, true);
    let mut rows = Vec::new();
    for i in 0..=data.wires.len() {
        let new = BundleWire::default();
        let w = data.wires.get(i).unwrap_or(&new);
        let found = worked.and_then(|k| k.wires.get(i));
        let cut = found.map_or_else(String::new, |f| match f.way {
            Some(_) => number_text(f.cut, 1),
            None => "no way".into(),
        });
        rows.push(SheetRow::of(vec![
            typed(w.name.clone()),
            end(&w.from),
            end(&w.to),
            typed(unless_zero(w.diameter)),
            typed(unless_zero(w.mass)),
            typed(w.group.clone()),
            Cell::text(cut),
        ]));
    }
    sheet(
        &[
            "Wire",
            "From",
            "To",
            "Diameter, mm",
            "Mass, g/m",
            "Group",
            "Cut to, mm",
        ],
        rows,
    )
}

pub(super) fn set_point(
    data: &mut CableBundle,
    (row, column): (usize, usize),
    text: &str,
) -> Refused {
    let text = text.trim();
    // Read first: a refused text begins no row.
    let value = match column {
        1..=3 | 5 => number(text)?,
        _ => 0.0,
    };
    let along = match column {
        4 => direction(text)?,
        _ => None,
    };
    if column == 0 {
        let taken = |(i, p): (usize, &crate::cable_bundle::BundlePoint)| i != row && p.name == text;
        if text.is_empty() || data.points.iter().enumerate().any(taken) {
            return Err("err_cable_name");
        }
    }
    if row >= data.points.len() {
        let new = data.add_point();
        // Runs that name it already keep to it.
        if column == 0 {
            text.clone_into(&mut new.name);
            return Ok(());
        }
    }
    let row = row.min(data.points.len() - 1);
    if column == 0 {
        data.rename(row, text);
        return Ok(());
    }
    let p = &mut data.points[row];
    match column {
        1..=3 => p.at[column - 1] = value,
        4 => p.along = along,
        _ => p.straight = value,
    }
    Ok(())
}

pub(super) fn set_run(
    data: &mut CableBundle,
    (row, column): (usize, usize),
    text: &str,
) -> Refused {
    let text = text.trim();
    let mut run = data.runs.get(row).cloned().unwrap_or_default();
    match column {
        1 => run.from = text.into(),
        2 => run.to = text.into(),
        3 => run.form = form(text)?,
        4 => run.diameter = Some(number(text)?).filter(|d| *d != 0.0),
        5 => run.sleeve = number(text)?,
        6 => run.not = groups(text),
        _ => return Err("err_field_disabled"),
    }
    match data.runs.get_mut(row) {
        Some(old) => *old = run,
        None => {
            let id = data.add_run("", "").id;
            let last = data.runs.len() - 1;
            data.runs[last] = BundleRun { id, ..run };
        }
    }
    Ok(())
}

pub(super) fn set_wire(
    data: &mut CableBundle,
    (row, column): (usize, usize),
    text: &str,
) -> Refused {
    let text = text.trim();
    let mut wire = data.wires.get(row).cloned().unwrap_or_default();
    match column {
        0 => wire.name = text.into(),
        1 => wire.from = text.into(),
        2 => wire.to = text.into(),
        3 => wire.diameter = number(text)?,
        4 => wire.mass = number(text)?,
        5 => wire.group = text.into(),
        _ => return Err("err_field_disabled"),
    }
    match data.wires.get_mut(row) {
        Some(old) => *old = wire,
        None => data.wires.push(wire),
    }
    Ok(())
}

/// The cells of a pasted table, parted by tabs, else by `;`, else by commas.
/// A first line of titles is left out: it begins with one, or, where every line
/// holds `numbers`, it has none.
pub(in crate::commands) fn lines(text: &str, numbers: bool) -> Vec<Vec<&str>> {
    let part = ['\t', ';', ','].into_iter().find(|c| text.contains(*c));
    let filled = text.lines().filter(|l| !l.trim().is_empty());
    let mut out: Vec<Vec<&str>> = filled
        .map(|l| match part {
            Some(c) => l.split(c).map(str::trim).collect(),
            None => l.split_whitespace().collect(),
        })
        .collect();
    let has = |l: &Vec<&str>| l.iter().any(|c| !c.is_empty() && number(c).is_ok());
    let titled = |l: &Vec<&str>| {
        let first = l.first().map(|c| c.to_lowercase());
        first.is_some_and(|c| ["point", "name", "wire", "from"].contains(&c.as_str()))
    };
    let missing = |l: &[Vec<&str>]| l.len() > 1 && !has(&l[0]) && has(&l[1]);
    if out.first().is_some_and(titled) || (numbers && missing(&out)) {
        out.remove(0);
    }
    out
}

type SetCell = fn(&mut CableBundle, (usize, usize), &str) -> Refused;

fn fill(data: &mut CableBundle, text: &str, first: usize, set: SetCell) -> Refused {
    for (row, cells) in lines(text, first == 0).into_iter().enumerate() {
        for (k, cell) in cells.into_iter().enumerate() {
            set(data, (row, first + k), cell)?;
        }
    }
    Ok(())
}

/// Points pasted in the place of those there. One of a name that was there
/// keeps what was picked for it.
pub(super) fn paste_points(data: &mut CableBundle, text: &str) -> Refused {
    let mut new = CableBundle::default();
    fill(&mut new, text, 0, set_point)?;
    let most = data.points.iter().map(|p| p.id).max().unwrap_or(0);
    for p in &mut new.points {
        match data.points.iter().find(|old| old.name == p.name) {
            Some(old) => {
                p.id = old.id;
                p.place = old.place.clone();
                p.direction = old.direction.clone();
                p.reversed = old.reversed;
            }
            None => p.id += most,
        }
    }
    data.points = new.points;
    Ok(())
}

pub(super) fn paste_runs(data: &mut CableBundle, text: &str) -> Refused {
    let mut new = CableBundle::default();
    fill(&mut new, text, 1, set_run)?;
    data.runs = new.runs;
    Ok(())
}

pub(super) fn paste_wires(data: &mut CableBundle, text: &str) -> Refused {
    let mut new = CableBundle::default();
    fill(&mut new, text, 0, set_wire)?;
    data.wires = new.wires;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn forms_and_directions_as_people_type_them() {
        assert_eq!(form("tight"), Ok(RunForm::Tight));
        assert_eq!(form(" 2,5 %"), Ok(RunForm::Slack(0.025)));
        assert_eq!(form("slack 2 %"), Ok(RunForm::Slack(0.02)));
        assert_eq!(form("350 mm"), Ok(RunForm::Length(350.0)));
        assert_eq!(form("loose"), Err("err_cable_form"));
        assert_eq!(form("-3 %"), Err("err_cable_form"));
        assert_eq!(direction("-z"), Ok(Some([0.0, 0.0, -1.0])));
        assert_eq!(direction("1; 0; 2"), Ok(Some([1.0, 0.0, 2.0])));
        assert_eq!(direction(""), Ok(None));
        assert!(direction("0 0 0").is_err() && direction("up").is_err());
    }

    #[test]
    fn a_pasted_list_of_wires_replaces_the_old_one() {
        let mut data = CableBundle::default();
        let text = "Wire\tFrom\tTo\tDiameter\nw1\tA\tB\t1,5\nw2\tA\tC\t2\t12\tpower\n";
        paste_wires(&mut data, text).unwrap();
        assert_eq!(data.wires.len(), 2);
        assert_eq!(data.wires[0].diameter, 1.5);
        assert_eq!(data.wires[1].group, "power");
        assert!(paste_wires(&mut data, "w1;A;B;1\nw2;A;B;thick").is_err());
        assert_eq!(data.wires.len(), 2);
    }

    #[test]
    fn a_typed_row_begins_a_point_and_a_new_name_goes_everywhere() {
        let mut data = CableBundle::default();
        set_point(&mut data, (0, 1), "10").unwrap();
        set_point(&mut data, (1, 0), "Plug").unwrap();
        set_run(&mut data, (0, 1), "A").unwrap();
        set_run(&mut data, (0, 2), "Plug").unwrap();
        assert_eq!(data.points[0].at, [10.0, 0.0, 0.0]);
        assert_eq!(set_point(&mut data, (1, 0), "A"), Err("err_cable_name"));
        set_point(&mut data, (0, 0), "Motor").unwrap();
        assert_eq!(data.runs[0].from, "Motor");
        assert_eq!(runs(&data, None).rows.len(), 2);
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the script of a plugin shows beside its text (docs/design/
//! plugin-computations.md): `show_result`, `show_table` and `show_chart`.
//! Numbers are in the unit their quantity is held in; angles in degrees, as
//! everywhere in a script.

use kangal_core::computation::{
    Computed, Head, Shown, ShownAxis, ShownCell, ShownChart, ShownLine, ShownTable,
};
use kangal_core::units::Quantity;
use kangal_script::Value;

/// So much stays quick to draw and small in a file.
const RESULTS: usize = 100;
const TABLES: usize = 10;
const CHARTS: usize = 10;
const COLUMNS: usize = 20;
const ROWS: usize = 2_000;
const LINES: usize = 20;
/// Of all lines of a chart.
const POINTS: usize = 10_000;
const NAME: usize = 200;

/// Does `name` show something? Then `a` goes into `out`.
pub(crate) fn show(out: &mut Shown, name: &str, a: &[Value]) -> Result<(), String> {
    match name {
        "show_result" => result(out, a),
        "show_table" => table(out, a),
        _ => chart(out, a),
    }
    .map_err(|why| format!("{name}: {why}"))
}

fn result(out: &mut Shown, a: &[Value]) -> Result<(), String> {
    room(out.results.len(), RESULTS, "results")?;
    let head = Head {
        name: name(a.first())?,
        quantity: quantity(a.get(2))?,
    };
    if out.results.iter().any(|r| r.head.name == head.name) {
        return Err(format!("there is a result {} already", head.name));
    }
    let value = number(a.get(1), &head)?;
    out.results.push(Computed {
        head,
        value,
        parameter: None,
    });
    Ok(())
}

fn table(out: &mut Shown, a: &[Value]) -> Result<(), String> {
    room(out.tables.len(), TABLES, "tables")?;
    let heads: Vec<Head> = list(a.get(1), "the heads")?
        .iter()
        .map(|h| axis(h).map(|a| a.head))
        .collect::<Result<_, _>>()?;
    if heads.is_empty() {
        return Err("it has no columns".into());
    }
    at_most(heads.len(), COLUMNS, "columns")?;
    let given = list(a.get(2), "the rows")?;
    at_most(given.len(), ROWS, "rows")?;
    let mut rows = Vec::new();
    for (i, row) in given.iter().enumerate() {
        let cells = list(Some(row), "a row")?;
        if cells.len() != heads.len() {
            let (n, m) = (cells.len(), heads.len());
            return Err(format!("row {} has {n} cells for {m} columns", i + 1));
        }
        let cell = |(head, v): (&Head, &Value)| match v {
            Value::Text(t) => Ok(ShownCell::Text(t.to_string())),
            Value::Nil => Ok(ShownCell::Text(String::new())),
            v => number(Some(v), head).map(ShownCell::Number),
        };
        rows.push(
            heads
                .iter()
                .zip(cells)
                .map(cell)
                .collect::<Result<_, _>>()?,
        );
    }
    out.tables.push(ShownTable {
        name: name(a.first())?,
        heads,
        rows,
    });
    Ok(())
}

/// `show_chart(name, x, y, [["line", [[x, y], ...]], ...])`.
fn chart(out: &mut Shown, a: &[Value]) -> Result<(), String> {
    room(out.charts.len(), CHARTS, "charts")?;
    let (x, y) = (
        axis(a.get(1).unwrap_or(&Value::Nil))?,
        axis(a.get(2).unwrap_or(&Value::Nil))?,
    );
    let given = list(a.get(3), "the lines")?;
    at_most(given.len(), LINES, "lines")?;
    let mut lines = Vec::new();
    let mut all = 0;
    for line in given {
        let parts = list(Some(line), "a line")?;
        let points = list(parts.get(1), "the points of a line")?;
        all += points.len();
        at_most(all, POINTS, "points")?;
        let point = |p: &Value| match list(Some(p), "a point")? {
            [u, v] => Ok([number(Some(u), &x.head)?, number(Some(v), &y.head)?]),
            _ => Err("a point has two numbers".to_owned()),
        };
        lines.push(ShownLine {
            name: name(parts.first())?,
            points: points.iter().map(point).collect::<Result<_, _>>()?,
        });
    }
    for (axis, at) in [(&x, 0), (&y, 1)] {
        let mut numbers = lines.iter().flat_map(|l| &l.points).map(|p| p[at]);
        if axis.logarithmic && numbers.any(|v| v <= 0.0) {
            let own = &axis.head.name;
            return Err(format!("a logarithmic axis ({own}) has values over 0 only"));
        }
    }
    out.charts.push(ShownChart {
        name: name(a.first())?,
        x,
        y,
        lines,
    });
    Ok(())
}

/// A name, or `[name, quantity]`, or `[name, quantity, "log"]`.
fn axis(v: &Value) -> Result<ShownAxis, String> {
    let Value::List(parts) = v else {
        return Ok(ShownAxis {
            head: Head {
                name: name(Some(v))?,
                quantity: String::new(),
            },
            logarithmic: false,
        });
    };
    let parts = parts.items();
    let logarithmic = match parts.get(2) {
        None => false,
        Some(v) if v.as_text() == Some("log") => true,
        Some(_) => return Err("the third entry of an axis is \"log\"".into()),
    };
    Ok(ShownAxis {
        head: Head {
            name: name(parts.first())?,
            quantity: quantity(parts.get(1))?,
        },
        logarithmic,
    })
}

fn name(v: Option<&Value>) -> Result<String, String> {
    let text = v.and_then(Value::as_text).map(str::trim);
    let text = text.filter(|t| !t.is_empty()).ok_or("a name is missing")?;
    if text.chars().count() > NAME || text.contains(['\n', '\r', '\t']) {
        return Err("a name is one short line".into());
    }
    Ok(text.to_owned())
}

/// The name of a quantity; plain numbers have none.
fn quantity(v: Option<&Value>) -> Result<String, String> {
    let key = match v {
        None | Some(Value::Nil) => return Ok(String::new()),
        Some(v) => v.as_text().ok_or("a quantity is a text")?,
    };
    match Quantity::from_key(key) {
        Some(Quantity::Real) => Ok(String::new()),
        Some(_) => Ok(key.to_owned()),
        None if key.is_empty() => Ok(String::new()),
        None => {
            let all: Vec<&str> = Quantity::keys().collect();
            Err(format!(
                "there is no quantity {key}; there are {}",
                all.join(", ")
            ))
        }
    }
}

fn number(v: Option<&Value>, head: &Head) -> Result<f64, String> {
    let own = v.and_then(Value::as_number).filter(|v| v.is_finite());
    let own = own.ok_or_else(|| format!("{} is no number", head.name))?;
    Ok(match head.quantity() {
        Quantity::Angle => own.to_radians(),
        _ => own,
    })
}

fn list<'v>(v: Option<&'v Value>, what: &str) -> Result<&'v [Value], String> {
    v.and_then(Value::as_list)
        .ok_or_else(|| format!("{what}: a list is needed here"))
}

fn room(there: usize, most: usize, what: &str) -> Result<(), String> {
    at_most(there + 1, most, what)
}

fn at_most(n: usize, most: usize, what: &str) -> Result<(), String> {
    match n <= most {
        true => Ok(()),
        false => Err(format!("there are at most {most} {what}")),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn all(items: Vec<Value>) -> Value {
        Value::list(items).unwrap()
    }

    fn numbers(items: &[f64]) -> Value {
        all(items.iter().map(|v| Value::Number(*v)).collect())
    }

    #[test]
    fn a_result_is_held_in_the_unit_of_its_quantity() {
        let mut out = Shown::default();
        let turn = |name: &str| [name.into(), Value::Number(180.0), Value::from("angle")];
        show(&mut out, "show_result", &turn("Turn")).unwrap();
        assert_eq!(out.result("Turn"), Some(std::f64::consts::PI));
        // Twice the same name, an unknown quantity, no number.
        assert!(show(&mut out, "show_result", &turn("Turn")).is_err());
        let odd = ["a".into(), Value::Number(1.0), Value::from("furlong")];
        let why = show(&mut out, "show_result", &odd).unwrap_err();
        assert!(why.contains("pressure"), "{why}");
        let none = ["a".into(), Value::Number(f64::NAN)];
        assert!(show(&mut out, "show_result", &none).is_err());
        assert_eq!(out.results.len(), 1);
    }

    #[test]
    fn a_table_has_a_cell_for_every_column_and_a_chart_points_of_two_numbers() {
        let mut out = Shown::default();
        let heads = all(vec![
            "Wall".into(),
            all(vec!["Push".into(), "pressure".into()]),
        ]);
        let good = all(vec![all(vec!["left".into(), Value::Number(2.0)])]);
        let bad = all(vec![numbers(&[1.0])]);
        show(&mut out, "show_table", &["T".into(), heads.clone(), good]).unwrap();
        assert!(show(&mut out, "show_table", &["T".into(), heads, bad]).is_err());
        assert_eq!(out.tables[0].heads[1].quantity(), Quantity::Pressure);
        let log = all(vec!["x".into(), Value::Nil, "log".into()]);
        let line = |x| {
            let points = all(vec![numbers(&[x, 1.0]), numbers(&[2.0, 3.0])]);
            all(vec![all(vec!["a".into(), points])])
        };
        let chart = |x| ["C".into(), log.clone(), "y".into(), line(x)];
        show(&mut out, "show_chart", &chart(1.0)).unwrap();
        assert!(show(&mut out, "show_chart", &chart(0.0)).is_err());
        assert!(out.charts[0].x.logarithmic);
        assert_eq!(out.charts[0].lines[0].points[1], [2.0, 3.0]);
    }
}

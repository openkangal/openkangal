// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tables of the Pipe Run dialog: its points, the sizes of its class and
//! what stands in it. What is typed in the empty last row begins a new one.

use crate::command::{Cell, Sheet, SheetRow};
use crate::commands::cable_bundle::tables::{lines, mm, number, sheet, unless_zero, Refused};
use crate::pipe_run::{PipeItem, PipePoint, PipeRun, PipeSize, Worked};

/// How a size with a height is above.
const ABOVE: [&str; 2] = ["closed", "open"];
/// Between flanges, or welded in.
const JOINTS: [&str; 2] = ["flanges", "weld"];

fn typed(text: impl Into<String>) -> Cell {
    Cell::typed(text.into(), true)
}

fn joint(text: &str) -> Result<bool, &'static str> {
    match text.to_lowercase().as_str() {
        "" | "flanges" | "flange" | "yes" => Ok(true),
        "weld" | "welded" | "no" => Ok(false),
        _ => Err("err_pipe_joint"),
    }
}

fn above(text: &str) -> Result<bool, &'static str> {
    match text.to_lowercase().as_str() {
        "" | "closed" | "no" => Ok(false),
        "open" | "yes" => Ok(true),
        _ => Err("err_pipe_above"),
    }
}

pub(super) fn points(data: &PipeRun, worked: Option<&Worked>) -> Sheet {
    let mut rows = Vec::new();
    for (i, p) in data.points.iter().enumerate() {
        let mut cells = vec![Cell::text((i + 1).to_string())];
        cells.extend((0..3).map(|k| match p.place {
            None => typed(mm(p.at[k])),
            Some(_) => Cell::text("picked"),
        }));
        // Where it lies with its fall.
        let found = worked.and_then(|w| w.points.get(i)).map(|p| p.to_array());
        let found = found.map(|at| at.map(mm).join("; "));
        cells.push(Cell::text(found.unwrap_or_default()));
        rows.push(SheetRow::of(cells));
    }
    let mut last = vec![Cell::text((data.points.len() + 1).to_string())];
    last.extend((0..3).map(|_| typed("")));
    last.push(Cell::text(""));
    rows.push(SheetRow::of(last));
    sheet(&["Point", "x, mm", "y, mm", "z, mm", "Lies at"], rows)
}

pub(super) fn class(data: &PipeRun) -> Sheet {
    let mut rows = Vec::new();
    for s in &data.class {
        let mut cells = vec![typed(s.name.clone())];
        cells.extend(sizes(s).map(|v| typed(unless_zero(v))));
        cells.push(typed(s.bolts.clone()));
        cells.push(typed(s.material.clone()));
        cells.push(typed(unless_zero(s.pressure)));
        cells.push(typed(unless_zero(s.height)));
        let own = if s.is_flat() || s.open {
            ABOVE[usize::from(s.open)]
        } else {
            ""
        };
        cells.push(Cell::chosen(own, ABOVE.iter().copied(), true));
        rows.push(SheetRow::of(cells));
    }
    let mut last: Vec<Cell> = (0..15).map(|_| typed("")).collect();
    last.push(Cell::chosen("", ABOVE.iter().copied(), true));
    rows.push(SheetRow::of(last));
    sheet(
        &[
            "Size",
            "Outer or width, mm",
            "Wall, mm",
            "Long elbow, mm",
            "Short elbow, mm",
            "Flange length, mm",
            "Flange diameter, mm",
            "Flange thickness, mm",
            "Gasket, mm",
            "Weld gap, mm",
            "Longest piece, mm",
            "Bolts of a joint",
            "Material",
            "Pressure, MPa",
            "Height (duct, tray), mm",
            "Above",
        ],
        rows,
    )
}

/// The columns 1 to 10.
fn sizes(s: &PipeSize) -> [f64; 10] {
    [
        s.outer,
        s.wall,
        s.long,
        s.short,
        s.flange,
        s.flange_diameter,
        s.flange_thickness,
        s.gasket,
        s.gap,
        s.stock,
    ]
}

pub(super) fn items(data: &PipeRun) -> Sheet {
    let mut rows = Vec::new();
    for i in &data.items {
        let joint = JOINTS[usize::from(!i.flanged)];
        rows.push(SheetRow::of(vec![
            typed(i.name.clone()),
            typed(i.leg.to_string()),
            typed(mm(i.at)),
            typed(unless_zero(i.length)),
            Cell::chosen(joint, JOINTS.iter().copied(), true),
        ]));
    }
    let mut last: Vec<Cell> = (0..4).map(|_| typed("")).collect();
    last.push(Cell::chosen("", JOINTS.iter().copied(), true));
    rows.push(SheetRow::of(last));
    sheet(
        &[
            "What",
            "Leg",
            "From its first point, mm",
            "Length, mm",
            "Between",
        ],
        rows,
    )
}

/// The row to change; a new one behind the last.
fn row_of<T: Default>(rows: &mut Vec<T>, row: usize) -> &mut T {
    if row >= rows.len() {
        rows.push(T::default());
    }
    let row = row.min(rows.len() - 1);
    &mut rows[row]
}

pub(super) fn set_point(data: &mut PipeRun, (row, column): (usize, usize), text: &str) -> Refused {
    if !(1..=3).contains(&column) {
        return Err("err_field_disabled");
    }
    // Read first: a refused text begins no row.
    let value = number(text)?;
    let point: &mut PipePoint = row_of(&mut data.points, row);
    point.at[column - 1] = value;
    Ok(())
}

pub(super) fn set_class(data: &mut PipeRun, (row, column): (usize, usize), text: &str) -> Refused {
    let text = text.trim();
    let value = match column {
        1..=10 | 13 | 14 => number(text)?,
        0 | 11 | 12 | 15 => 0.0,
        _ => return Err("err_field_disabled"),
    };
    if value < 0.0 {
        return Err("err_pipe_value");
    }
    let open = column == 15 && above(text)?;
    let old = data.class.get(row).map(|s| s.name.clone());
    if column == 0 {
        let taken = |(i, s): (usize, &PipeSize)| i != row && s.name == text;
        if text.is_empty() || data.class.iter().enumerate().any(taken) {
            return Err("err_pipe_name");
        }
        // The run keeps to the size that is called by another name.
        if old.is_some_and(|n| n == data.size) && !data.size.is_empty() {
            text.clone_into(&mut data.size);
        }
    }
    let s = row_of(&mut data.class, row);
    match column {
        0 => text.clone_into(&mut s.name),
        1 => s.outer = value,
        2 => s.wall = value,
        3 => s.long = value,
        4 => s.short = value,
        5 => s.flange = value,
        6 => s.flange_diameter = value,
        7 => s.flange_thickness = value,
        8 => s.gasket = value,
        9 => s.gap = value,
        10 => s.stock = value,
        11 => text.clone_into(&mut s.bolts),
        12 => text.clone_into(&mut s.material),
        13 => s.pressure = value,
        14 => s.height = value,
        _ => s.open = open,
    }
    Ok(())
}

pub(super) fn set_item(data: &mut PipeRun, (row, column): (usize, usize), text: &str) -> Refused {
    let text = text.trim();
    let value = match column {
        1..=3 => number(text)?,
        _ => 0.0,
    };
    let whole = value.fract() == 0.0 && (1.0..=1e6).contains(&value);
    if value < 0.0 || (column == 1 && !whole) {
        return Err("err_pipe_item_value");
    }
    let flanged = match column {
        4 => joint(text)?,
        0..=3 => true,
        _ => return Err("err_field_disabled"),
    };
    let item: &mut PipeItem = row_of(&mut data.items, row);
    match column {
        0 => text.clone_into(&mut item.name),
        1 => item.leg = value as u32,
        2 => item.at = value,
        3 => item.length = value,
        _ => item.flanged = flanged,
    }
    Ok(())
}

type SetCell = fn(&mut PipeRun, (usize, usize), &str) -> Refused;

/// A table from a spreadsheet; its first cells go into column `first`.
fn filled(text: &str, first: usize, set: SetCell) -> Result<PipeRun, &'static str> {
    let mut new = PipeRun::default();
    for (row, cells) in lines(text, true).into_iter().enumerate() {
        for (k, cell) in cells.into_iter().enumerate() {
            set(&mut new, (row, first + k), cell)?;
        }
    }
    Ok(new)
}

pub(super) fn paste_points(data: &mut PipeRun, text: &str) -> Refused {
    data.points = filled(text, 1, set_point)?.points;
    Ok(())
}

pub(super) fn paste_class(data: &mut PipeRun, text: &str) -> Refused {
    data.class = filled(text, 0, set_class)?.class;
    Ok(())
}

pub(super) fn paste_items(data: &mut PipeRun, text: &str) -> Refused {
    data.items = filled(text, 0, set_item)?.items;
    Ok(())
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_class_comes_from_a_spreadsheet() {
        let mut data = PipeRun::default();
        let text = "Size\tOuter\tWall\tLong\n50\t60,3\t2,9\t76\n80\t88,9\t3,2\t114\n";
        paste_class(&mut data, text).unwrap();
        assert_eq!(data.class.len(), 2);
        assert_eq!((data.class[0].outer, data.class[1].long), (60.3, 114.0));
        // What is not in it has its usual value.
        assert_eq!(data.class[1].stock, 6000.0);
        data.size = "80".into();
        set_class(&mut data, (1, 0), "DN 80").unwrap();
        assert_eq!(data.size, "DN 80");
        assert_eq!(set_class(&mut data, (0, 0), "DN 80"), Err("err_pipe_name"));
        assert_eq!(class(&data).rows.len(), 3);
    }

    /// Behind the sizes of a pipe stand those of ducts and trays.
    #[test]
    fn a_tray_is_a_size_with_a_height() {
        let mut data = PipeRun::default();
        set_class(&mut data, (0, 1), "300").unwrap();
        set_class(&mut data, (0, 14), "60").unwrap();
        assert_eq!(data.class[0].word(), "Duct");
        set_class(&mut data, (0, 15), "open").unwrap();
        assert_eq!(data.class[0].word(), "Tray");
        assert_eq!(set_class(&mut data, (0, 15), "ajar"), Err("err_pipe_above"));
        let sheet = class(&data);
        assert!(sheet.rows.iter().all(|r| r.cells.len() == 16));
        assert_eq!(sheet.rows[0].cells[15].text, "open");
    }

    #[test]
    fn items_are_typed_in_words() {
        let mut data = PipeRun::default();
        paste_items(&mut data, "Valve;1;400;120;flanges\nTee;2;80;100;weld").unwrap();
        assert!(data.items[0].flanged && !data.items[1].flanged);
        assert_eq!(set_item(&mut data, (2, 1), "0"), Err("err_pipe_item_value"));
        assert_eq!(set_item(&mut data, (2, 4), "glue"), Err("err_pipe_joint"));
        assert_eq!(data.items.len(), 2);
    }
}

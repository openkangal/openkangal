// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows of a table as one surface (docs/design/ducts-and-edits.md §7):
//! rows apart by an empty line, or of so many points each.

use super::{NumberTable, Reading, TableCurve, TableWay};
use crate::body::{Body, Detail, Failure};
use crate::doc::FeatureId;
use glam::DVec3;
use kangal_kernel::gsd_surface::{through_rows, RowsError};
use serde::{Deserialize, Serialize};

/// A surface through the rows of a table.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct TableSheet {
    /// Points of a row; 0: an empty line parts two rows.
    #[serde(default)]
    pub per_row: u32,
    /// From the last row back to the first.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub closed: bool,
    /// Across the rows and along them.
    #[serde(default = "cubic")]
    pub degree: [u32; 2],
}

fn cubic() -> [u32; 2] {
    [3, 3]
}

impl Default for TableSheet {
    fn default() -> TableSheet {
        TableSheet {
            per_row: 0,
            closed: false,
            degree: cubic(),
        }
    }
}

/// `points`, those of `table`, row by row.
fn rows(
    text: &str,
    table: &NumberTable,
    points: &[DVec3],
    per_row: u32,
) -> Result<Vec<Vec<DVec3>>, Failure> {
    if per_row > 0 {
        let n = per_row as usize;
        if points.len() % n != 0 {
            let detail = Some(Detail::raw(format!("{} / {n}", points.len())));
            return Err(Failure {
                key: "err_tc_row_length",
                detail,
            });
        }
        return Ok(points.chunks(n).map(<[DVec3]>::to_vec).collect());
    }
    // How many empty lines stand above each line.
    let mut empty = 0;
    let above: Vec<usize> = (text.lines())
        .map(|l| {
            empty += usize::from(l.trim().is_empty());
            empty
        })
        .collect();
    let at = |line: usize| above.get(line - 1).copied().unwrap_or(0);
    let mut out: Vec<Vec<DVec3>> = Vec::new();
    let mut last = None;
    for (p, line) in points.iter().zip(&table.lines) {
        let here = at(*line);
        if last != Some(here) {
            out.push(Vec::new());
            last = Some(here);
        }
        if let Some(row) = out.last_mut() {
            row.push(*p);
        }
    }
    Ok(out)
}

/// The sheet over the placed `points`, named for `feature`.
pub(super) fn table_sheet(
    def: &TableCurve,
    sheet: &TableSheet,
    table: &NumberTable,
    points: &[DVec3],
    feature: FeatureId,
) -> Result<(Body, Reading), Failure> {
    let mut rows = rows(&def.text, table, points, sheet.per_row)?;
    let one = |a: DVec3, b: DVec3| a.distance(b) <= kangal_kernel::tol::LINEAR;
    // The first point, or the first row, told again at the end.
    if def.closed {
        for r in &mut rows {
            if r.len() > 1 && one(r[0], r[r.len() - 1]) {
                r.pop();
            }
        }
    }
    if sheet.closed && rows.len() > 1 {
        let (a, b) = (&rows[0], &rows[rows.len() - 1]);
        if a.len() == b.len() && a.iter().zip(b).all(|(a, b)| one(*a, *b)) {
            rows.pop();
        }
    }
    let most = kangal_kernel::bspline::MAX_DEGREE;
    let degree = match def.way {
        TableWay::Lines => [1, 1],
        _ => sheet.degree.map(|d| (d as usize).clamp(1, most)),
    };
    let tolerance = (def.way == TableWay::Smoothed).then_some(def.tolerance);
    let place = |k: usize| Some(Detail::raw((k + 1).to_string()));
    let failed = |key, detail| Failure { key, detail };
    let made =
        through_rows(&rows, [sheet.closed, def.closed], degree, tolerance).map_err(
            |e| match e {
                RowsError::FewRows => failed("err_tc_rows", None),
                RowsError::ShortRow(k) => failed("err_tc_short_row", place(k)),
                RowsError::Twice(k) => failed("err_tc_twice", place(k)),
                RowsError::Tolerance => failed("err_tc_uneven", None),
                RowsError::Surface(e) => crate::gsd_surface::failure(e),
            },
        )?;
    let reading = Reading {
        points: points.len(),
        heads: table.heads,
        deviation: made.deviation,
        edges: 1,
        rows: rows.len(),
    };
    Ok((crate::gsd_surface::named(feature, made.sheet), reading))
}

#[cfg(test)]
mod tests {
    use super::*;

    const GRID: &str = "x y z\n0 0 0\n10 0 1\n20 0 0\n\n0 9 1\n10 9 2\n20 9 1\n";

    fn table(text: &str, sheet: TableSheet) -> TableCurve {
        let mut def = TableCurve {
            sheet: Some(sheet),
            ..Default::default()
        };
        def.take_text(text, None);
        def
    }

    fn made(def: &TableCurve) -> Result<(Body, Reading), Failure> {
        let t = def.points().unwrap();
        table_sheet(def, &def.sheet.unwrap(), &t, &t.points, FeatureId(1))
    }

    #[test]
    fn empty_lines_or_a_number_part_the_rows() {
        let (body, r) = made(&table(GRID, TableSheet::default())).unwrap();
        assert_eq!((r.rows, r.points, body.solid.faces.len()), (2, 6, 1));
        assert!(r.deviation < 1e-6);
        let run = GRID.replace("\n\n", "\n");
        let per_row = |n| TableSheet {
            per_row: n,
            ..Default::default()
        };
        assert_eq!(made(&table(&run, per_row(3))).unwrap().1.rows, 2);
        let wrong = made(&table(&run, per_row(4))).map(|_| ()).unwrap_err();
        assert_eq!(wrong.key, "err_tc_row_length");
        let one = made(&table(&run, per_row(0))).map(|_| ()).unwrap_err();
        assert_eq!(one.key, "err_tc_rows");
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Matrices as open text files, the coordinate form of Matrix Market
//! (<https://math.nist.gov/MatrixMarket/formats.html>): of a symmetric matrix
//! the lower triangle, rows and columns counted from 1, every number with all
//! its digits. A table of a state form goes as an array, column by column.

use crate::part::dot;
use crate::{swings, CondenseError, Full};
use std::fmt::Write;

/// Matrices whose mirror images differ by more than this part are refused.
const EVEN: f64 = 1e-9;
/// A force above this part of the largest is one.
const FORCE: f64 = 1e-6;

/// `m`, which is symmetric, with `notes` as comments at its head.
pub fn matrix_text(m: &Full, notes: &[String]) -> String {
    let entries: Vec<(usize, usize, f64)> = (0..m.size)
        .flat_map(|c| (c..m.size).map(move |r| (r, c)))
        .map(|(r, c)| (r, c, m.at(r, c)))
        .filter(|e| e.2 != 0.0)
        .collect();
    let mut out = head("coordinate real symmetric", notes);
    let _ = writeln!(out, "{0} {0} {1}", m.size, entries.len());
    for (r, c, v) in entries {
        let _ = writeln!(out, "{} {} {v:.16e}", r + 1, c + 1);
    }
    out
}

/// `rows` of `columns` numbers each, of any shape.
pub fn table_text(rows: &[Vec<f64>], columns: usize, notes: &[String]) -> String {
    let mut out = head("array real general", notes);
    let _ = writeln!(out, "{} {columns}", rows.len());
    for c in 0..columns {
        for row in rows {
            let _ = writeln!(out, "{:.16e}", row[c]);
        }
    }
    out
}

/// The rows of a table written by [`table_text`].
pub fn read_table(text: &str) -> Result<Vec<Vec<f64>>, CondenseError> {
    /// More numbers than a condensed part needs.
    const MOST: usize = 4_000_000;
    let mut lines = text.lines();
    let first = lines.next().unwrap_or_default().to_ascii_lowercase();
    if !first.starts_with("%%matrixmarket matrix array real general") {
        return Err(unreadable("the first line is not that of a table"));
    }
    let mut lines = lines.filter(|l| !l.starts_with('%') && !l.trim().is_empty());
    let sizes = lines.next().unwrap_or_default().split_whitespace();
    let sizes: Option<Vec<usize>> = sizes.map(|w| w.parse().ok()).collect();
    let (rows, columns) = match sizes.as_deref() {
        Some(&[r, c]) if r.checked_mul(c).is_some_and(|n| n <= MOST) => (r, c),
        _ => return Err(unreadable("a table without its sizes")),
    };
    let numbers = lines.map(|l| l.trim().parse().ok().filter(|v: &f64| v.is_finite()));
    let numbers: Option<Vec<f64>> = numbers.collect();
    let numbers = numbers.filter(|n| n.len() == rows * columns);
    let numbers = numbers.ok_or_else(|| unreadable("a table with other numbers than it says"))?;
    let row = |r: usize| (0..columns).map(|c| numbers[c * rows + r]).collect();
    Ok((0..rows).map(row).collect())
}

fn head(kind: &str, notes: &[String]) -> String {
    let mut out = format!("%%MatrixMarket matrix {kind}\n");
    for line in notes.iter().flat_map(|n| n.lines()) {
        let _ = writeln!(out, "% {line}");
    }
    out
}

fn unreadable(why: impl Into<String>) -> CondenseError {
    CondenseError::Unreadable(why.into())
}

/// The square matrix of a file.
pub fn read_matrix(text: &str) -> Result<Full, CondenseError> {
    /// More unknowns than a condensed part has.
    const MOST: usize = 5000;
    let mut lines = (1..).zip(text.lines());
    let first = lines.next().map_or("", |l| l.1).to_ascii_lowercase();
    let words: Vec<&str> = first.split_whitespace().collect();
    let mirrored = match words[..] {
        ["%%matrixmarket", "matrix", "coordinate", "real" | "integer", how] => match how {
            "symmetric" => true,
            "general" => false,
            _ => return Err(unreadable("the matrix is neither symmetric nor general")),
        },
        _ => {
            return Err(unreadable(
                "the first line does not say: %%MatrixMarket matrix coordinate real symmetric",
            ))
        }
    };
    let mut lines = lines.filter(|(_, l)| !l.starts_with('%') && !l.trim().is_empty());
    let whole = |line: usize, word: Option<&str>| -> Result<usize, CondenseError> {
        let read = word.and_then(|w| w.parse().ok());
        read.ok_or_else(|| unreadable(format!("line {line}: a whole number is missing")))
    };
    let (at, sizes) = lines.next().ok_or_else(|| unreadable("it has no sizes"))?;
    let mut words = sizes.split_whitespace();
    let mut next = || whole(at, words.next());
    let (rows, columns, count) = (next()?, next()?, next()?);
    if rows != columns || !(1..=MOST).contains(&rows) {
        return Err(unreadable(format!(
            "a square matrix with up to {MOST} rows is needed, this one has {rows} rows and \
             {columns} columns"
        )));
    }
    let mut out = Full::zero(rows);
    let mut read = 0;
    for (at, line) in lines {
        let mut words = line.split_whitespace();
        let (r, c) = (whole(at, words.next())?, whole(at, words.next())?);
        let value: Option<f64> = words.next().and_then(|w| w.parse().ok());
        let value = value.filter(|v| v.is_finite());
        let value = value.ok_or_else(|| unreadable(format!("line {at}: no number")))?;
        let inside = |k: usize| (1..=rows).contains(&k);
        if !(inside(r) && inside(c)) || (mirrored && c > r) {
            return Err(unreadable(format!("line {at}: no such place")));
        }
        out.add(r - 1, c - 1, value);
        if mirrored && r != c {
            out.add(c - 1, r - 1, value);
        }
        read += 1;
    }
    if read != count {
        return Err(unreadable(format!(
            "it says {count} entries and has {read}"
        )));
    }
    Ok(out)
}

/// Stiffness and mass of a part from two files. `rigid`: its motions as a
/// whole over the unknowns, which must give no force; none: it is not looked
/// at.
pub fn read_pair(
    stiffness: &str,
    mass: &str,
    rigid: &[Vec<f64>],
) -> Result<[Full; 2], CondenseError> {
    let [k, m] = [read_matrix(stiffness)?, read_matrix(mass)?];
    if k.size != m.size {
        return Err(unreadable("the two matrices have different sizes"));
    }
    for (what, a) in [("stiffness", &k), ("mass", &m)] {
        if !(a.unevenness() <= EVEN) {
            return Err(unreadable(format!("the {what} is not symmetric")));
        }
    }
    swings(&k, &m).map_err(|e| unreadable(e.to_string()))?;
    for r in rigid {
        if r.len() != k.size {
            return Err(CondenseError::BadInput("the motions as a whole"));
        }
        let force = k.times(r);
        let own = (0..k.size)
            .map(|i| (k.at(i, i) * r[i]).powi(2))
            .sum::<f64>();
        if !(dot(&force, &force) <= FORCE * FORCE * own) {
            return Err(unreadable(
                "the stiffness gives a force when the part moves as a whole",
            ));
        }
    }
    Ok([k, m])
}

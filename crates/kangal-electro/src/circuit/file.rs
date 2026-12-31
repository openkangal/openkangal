// SPDX-License-Identifier: AGPL-3.0-or-later
//! Joined conductors as the text of a circuit: lines with a resistance (R), a
//! coil (L), a capacitor (C) or how far two coils share their flux (K), as
//! the programs that came from Berkeley read them.

use super::ladder::Ladder;
use super::square::{is_positive, Matrix};
use std::fmt::Write;

/// The currents: a ladder for each circuit and the H between them.
pub struct Currents<'a> {
    pub names: &'a [String],
    pub ladders: &'a [Ladder],
    /// By rows; of the diagonal the last coils of the ladders are taken.
    pub mutual: &'a [Vec<f64>],
}

/// The voltages: F, the matrix of Maxwell.
pub struct Voltages<'a> {
    pub names: &'a [String],
    pub capacitance: &'a Matrix,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum FileError {
    /// The coils would give out energy.
    NotPassive,
    /// This circuit has no inductance to couple to.
    NoCoil(usize),
}

impl std::fmt::Display for FileError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            FileError::NotPassive => write!(
                f,
                "the inductances could give out energy as they are: make the elements finer, or \
                 close the circuits"
            ),
            FileError::NoCoil(i) => write!(f, "circuit {} has no inductance of its own", i + 1),
        }
    }
}

impl std::error::Error for FileError {}

/// Smaller than this part of its row a capacitance is what the solution
/// leaves over.
const NOTHING: f64 = 1e-9;

/// A comment takes one line.
fn one_line(text: &str) -> String {
    text.replace(['\r', '\n'], " ")
}

fn currents(c: &Currents, out: &mut String) -> Result<(), FileError> {
    let n = c.ladders.len();
    let own: Vec<f64> = c.ladders.iter().map(|l| l.inductance).collect();
    if n > 1 {
        if let Some(i) = own.iter().position(|l| !(*l > 0.0)) {
            return Err(FileError::NoCoil(i));
        }
    }
    // With the digits that are written.
    let share = |i: usize, j: usize| {
        let k = c.mutual[i][j] / (own[i] * own[j]).sqrt();
        (1e9 * k).round() / 1e9
    };
    let shares: Vec<Vec<f64>> = (0..n)
        .map(|i| {
            let one = |j| if i == j { 1.0 } else { share(i, j) };
            (0..n).map(one).collect()
        })
        .collect();
    if n > 1 && !is_positive(&shares) {
        return Err(FileError::NotPassive);
    }
    let pins: Vec<String> = (1..=n).map(|i| format!("in{i} out{i}")).collect();
    let _ = writeln!(out, ".subckt currents {}", pins.join(" "));
    for (i, (name, l)) in c.names.iter().zip(c.ladders).enumerate() {
        let k = i + 1;
        let _ = writeln!(out, "* in{k} to out{k}: {}", one_line(name));
        // The current goes into the first node of every coil.
        let mut at = format!("in{k}");
        let mut last = 0;
        let mut next = |at: &mut String| {
            last += 1;
            std::mem::replace(at, format!("n{k}_{last}"))
        };
        if l.inductance > 0.0 {
            let from = next(&mut at);
            let _ = writeln!(out, "L{k} {from} {at} {:.9e}", l.inductance);
        }
        for (s, step) in l.steps.iter().enumerate() {
            let from = next(&mut at);
            let s = s + 1;
            let _ = writeln!(out, "R{k}_{s} {from} {at} {:.9e}", step.resistance);
            let _ = writeln!(out, "L{k}_{s} {from} {at} {:.9e}", step.inductance);
        }
        let _ = writeln!(out, "R{k} {at} out{k} {:.9e}", l.resistance);
    }
    for (i, row) in shares.iter().enumerate() {
        for (j, k) in row.iter().enumerate().skip(i + 1) {
            let (a, b) = (i + 1, j + 1);
            let _ = writeln!(out, "K{a}_{b} L{a} L{b} {k:.9}");
        }
    }
    out.push_str(".ends currents\n");
    Ok(())
}

fn voltages(v: &Voltages, out: &mut String) {
    let c = v.capacitance;
    let n = c.len();
    let pins: Vec<String> = (1..=n).map(|i| format!("p{i}")).collect();
    let _ = writeln!(out, ".subckt voltages {} ground", pins.join(" "));
    for (i, name) in v.names.iter().enumerate() {
        let _ = writeln!(out, "* p{}: {}", i + 1, one_line(name));
    }
    for i in 0..n {
        let least = NOTHING * c[i][i].re;
        for j in i + 1..n {
            let between = -c[i][j].re;
            if between > least {
                let (a, b) = (i + 1, j + 1);
                let _ = writeln!(out, "C{a}_{b} p{a} p{b} {between:.9e}");
            }
        }
        let around: f64 = c[i].iter().map(|v| v.re).sum();
        if around > least {
            let _ = writeln!(out, "C{0} p{0} ground {around:.9e}", i + 1);
        }
    }
    out.push_str(".ends voltages\n");
}

/// The text of the file; `said`: what its reader has to know.
pub fn circuit_text(
    title: &str,
    said: &[String],
    of_currents: Option<&Currents>,
    of_voltages: Option<&Voltages>,
) -> Result<String, FileError> {
    let mut out = format!("* {}\n", one_line(title));
    for line in said {
        let _ = writeln!(out, "* {}", one_line(line));
    }
    if let Some(c) = of_currents {
        currents(c, &mut out)?;
    }
    if let Some(v) = of_voltages {
        voltages(v, &mut out);
    }
    Ok(out)
}

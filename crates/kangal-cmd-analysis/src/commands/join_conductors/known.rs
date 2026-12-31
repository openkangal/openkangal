// SPDX-License-Identifier: AGPL-3.0-or-later
//! The matrices of a computed study, read back from its tables: those of a
//! Conductor Matrix, or of an Alternating Field at its frequencies.

use crate::analysis::{FormCell, FormValues, ALTERNATING, CONDUCTORS};
use kangal_analysis::electro::circuit::{c64, Matrix};
use std::f64::consts::TAU;

/// H in a mH and F in a pF.
const MILLI: f64 = 1e-3;
const PICO: f64 = 1e-12;

/// The impedances at one frequency.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct At {
    /// Hz.
    pub(super) frequency: f64,
    /// Ω; the real part of the diagonal is no number where the resistance is
    /// not known.
    pub(super) z: Matrix,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) enum Impedances {
    /// Ω and H at rest: known at every frequency at which the current still
    /// fills the sections.
    Steady(Vec<f64>, Vec<Vec<f64>>),
    /// The one of the study first.
    AtSome(Vec<At>),
}

/// What carries currents.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Wires {
    pub(super) names: Vec<String>,
    pub(super) of: Impedances,
}

/// What has voltages.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct Bodies {
    pub(super) names: Vec<String>,
    /// F, the matrix of Maxwell.
    pub(super) capacitance: Matrix,
}

#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Known {
    pub(super) wires: Option<Wires>,
    pub(super) bodies: Option<Bodies>,
}

fn number(cell: Option<&FormCell>) -> f64 {
    match cell {
        Some(FormCell::Number(v)) => *v,
        _ => f64::NAN,
    }
}

fn name(cell: Option<&FormCell>) -> String {
    match cell {
        Some(FormCell::Text(t)) => t.clone(),
        _ => String::new(),
    }
}

/// A table with a row for each pair once, the first with all, then the
/// second with those after it: the names, and the numbers `of` a row in full.
fn pairs<T: Clone>(
    rows: &[Vec<FormCell>],
    first: usize,
    of: impl Fn(&[FormCell]) -> T,
) -> Option<(Vec<String>, Vec<Vec<T>>)> {
    let count = (1..=rows.len()).find(|n| n * (n + 1) / 2 >= rows.len())?;
    if count * (count + 1) / 2 != rows.len() {
        return None;
    }
    let place = |i: usize, j: usize| {
        let (i, j) = (i.min(j), i.max(j));
        i * count - i * (i + 1) / 2 + j
    };
    let names = (0..count).map(|i| name(rows[place(i, i)].get(first)));
    let row = |i| (0..count).map(|j| of(&rows[place(i, j)])).collect();
    Some((names.collect(), (0..count).map(row).collect()))
}

fn impedance(row: &[FormCell], first: usize) -> c64 {
    c64::new(number(row.get(first + 2)), number(row.get(first + 3)))
}

/// The tables of the frequencies a curve went through.
fn over(rows: &[Vec<FormCell>]) -> Vec<At> {
    let mut out = Vec::new();
    let mut from = 0;
    while let Some(first) = rows.get(from) {
        let frequency = number(first.first());
        let same = |r: &&Vec<FormCell>| number(r.first()) == frequency;
        let to = from + rows[from..].iter().take_while(same).count().max(1);
        if let Some((_, z)) = pairs(&rows[from..to], 1, |r| impedance(r, 1)) {
            out.push(At { frequency, z });
        }
        from = to;
    }
    out
}

fn of_currents(v: &FormValues, frequency: f64) -> Option<Wires> {
    if v.form == ALTERNATING.id {
        let (names, z) = pairs(v.tables.get("impedances")?, 0, |r| impedance(r, 0))?;
        let mut all = vec![At { frequency, z }];
        let more = v.tables.get("impedances_over").map(|t| over(t));
        let count = names.len();
        all.extend(
            more.unwrap_or_default()
                .into_iter()
                .filter(|a| a.z.len() == count),
        );
        return Some(Wires {
            names,
            of: Impedances::AtSome(all),
        });
    }
    let rows = v.tables.get("conductor_inductances")?;
    let (names, l) = pairs(rows, 0, |r| MILLI * number(r.get(2)))?;
    let own = v.tables.get("conductor_resistances")?;
    let r = (0..names.len()).map(|i| number(own.get(i).and_then(|r| r.get(1))));
    Some(Wires {
        of: Impedances::Steady(r.collect(), l),
        names,
    })
}

fn of_voltages(v: &FormValues) -> Option<Bodies> {
    if v.form != CONDUCTORS.id {
        return None;
    }
    let rows = v.tables.get("conductor_capacitances")?;
    let of = |r: &[FormCell]| c64::new(PICO * number(r.get(3)), 0.0);
    let (names, capacitance) = pairs(rows, 0, of)?;
    Some(Bodies { names, capacitance })
}

impl Known {
    /// `frequency`: that of a study of an alternating field.
    pub(super) fn of(v: &FormValues, frequency: f64) -> Known {
        Known {
            wires: of_currents(v, frequency),
            bodies: of_voltages(v),
        }
    }
}

impl Impedances {
    /// Those at `frequency`: of a study of an alternating field at its own.
    pub(super) fn at(&self, frequency: f64) -> At {
        match self {
            Impedances::AtSome(all) => all[0].clone(),
            Impedances::Steady(r, l) => {
                let one = |i: usize, j: usize| {
                    let own = if i == j { r[i] } else { 0.0 };
                    c64::new(own, TAU * frequency * l[i][j])
                };
                let n = r.len();
                At {
                    frequency,
                    z: (0..n)
                        .map(|i| (0..n).map(|j| one(i, j)).collect())
                        .collect(),
                }
            }
        }
    }

    /// Those at all frequencies there are: three in each power of ten over
    /// three of them on both sides of `frequency` for steady ones.
    pub(super) fn over(&self, frequency: f64) -> Vec<At> {
        match self {
            Impedances::AtSome(all) => {
                let mut all = all.clone();
                all.sort_by(|a, b| a.frequency.total_cmp(&b.frequency));
                all.dedup_by(|a, b| a.frequency == b.frequency);
                all
            }
            Impedances::Steady(..) => (-9..=9)
                .map(|i| self.at(frequency * 10f64.powf(f64::from(i) / 3.0)))
                .collect(),
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn row(cells: &[f64]) -> Vec<FormCell> {
        let names = ["A", "B"].map(|n| FormCell::Text(n.into()));
        let first = [&names[cells[0] as usize], &names[cells[1] as usize]];
        let more = cells[2..].iter().map(|v| FormCell::Number(*v));
        first.into_iter().cloned().chain(more).collect()
    }

    #[test]
    fn the_matrices_come_back_from_the_tables() {
        let pairs = |a: [f64; 2], b: [f64; 2], c: [f64; 2]| {
            vec![
                row(&[0.0, 0.0, a[0], a[1]]),
                row(&[0.0, 1.0, b[0], b[1]]),
                row(&[1.0, 1.0, c[0], c[1]]),
            ]
        };
        let of = |n: &str, v: f64| vec![FormCell::Text(n.into()), FormCell::Number(v)];
        let v = FormValues::of(&CONDUCTORS)
            .table(
                "conductor_inductances",
                pairs([4e-5, 0.0], [3e-5, 0.5], [9e-5, 0.0]),
            )
            .table("conductor_resistances", vec![of("A", 0.1), of("B", 0.2)])
            .table(
                "conductor_capacitances",
                pairs([3.0, 5.0], [2.0, -2.0], [0.0, 2.0]),
            );
        let known = Known::of(&v, 0.0);
        let wires = known.wires.unwrap();
        assert_eq!(wires.names, ["A", "B"]);
        let at = wires.of.at(1.0 / TAU);
        assert_eq!(at.z[1][1].re, 0.2);
        assert!((at.z[0][1].im - 3e-8).abs() < 1e-20 && at.z[1][0] == at.z[0][1]);
        assert_eq!(wires.of.over(50.0).len(), 19);
        let bodies = known.bodies.unwrap();
        assert!((bodies.capacitance[0][1].re + 2e-12).abs() < 1e-24);

        let first = pairs([1.0, 2.0], [0.0, 1.0], [1.0, 3.0]);
        let mut all = Vec::new();
        for f in [100.0, 10.0] {
            let with = |r: &Vec<FormCell>| {
                let own = std::iter::once(FormCell::Number(f));
                own.chain(r.iter().cloned()).collect::<Vec<_>>()
            };
            all.extend(first.iter().map(with));
        }
        let v = FormValues::of(&ALTERNATING)
            .table("impedances", first)
            .table("impedances_over", all);
        let wires = Known::of(&v, 50.0).wires.unwrap();
        let over: Vec<f64> = (wires.of.over(1.0).iter()).map(|a| a.frequency).collect();
        assert_eq!(over, [10.0, 50.0, 100.0]);
        assert_eq!(wires.of.at(1.0).frequency, 50.0);
    }
}

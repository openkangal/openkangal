// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the joined conductors are: small matrices, and a circuit file
//! (docs/design/electro.md, "Conductors joined").

use super::known::{Known, Wires};
use kangal_analysis::electro::circuit::{
    circuit_text, join_currents, join_voltages, Carries, Currents, Holds, JoinError, Joined,
    Ladder, Voltages,
};
use std::f64::consts::TAU;

/// Resistances shared by two circuits are told from this part of theirs on.
const SHARED: f64 = 0.01;
/// So far a ladder may be from the impedances.
const NEAR: f64 = 0.02;

/// Of the currents.
#[derive(Clone, Debug, PartialEq)]
pub(super) struct OfCurrents {
    pub(super) names: Vec<String>,
    /// Hz.
    pub(super) frequency: f64,
    /// Ω at that frequency.
    pub(super) joined: Joined,
    pub(super) ladders: Vec<Ladder>,
    /// H between the circuits at the highest frequency.
    mutual: Vec<Vec<f64>>,
}

#[derive(Clone, Debug, PartialEq)]
pub(super) struct OfVoltages {
    pub(super) names: Vec<String>,
    pub(super) joined: Joined,
}

/// Both, or why there is no answer.
#[derive(Clone, Debug, Default, PartialEq)]
pub(super) struct Found {
    pub(super) currents: Option<Result<OfCurrents, String>>,
    pub(super) voltages: Option<Result<OfVoltages, String>>,
}

/// The names of those that go into each number: `Bus.1, back through Bus.2`.
fn wired(names: &[String], how: &[Carries], number: u32) -> String {
    let mut out: Vec<String> = Vec::new();
    for (name, h) in names.iter().zip(how) {
        match h {
            Carries::In { circuit, back, .. } if *circuit == number => out.push(match back {
                true => format!("back through {name}"),
                false => name.clone(),
            }),
            _ => {}
        }
    }
    out.join(", ")
}

fn held(names: &[String], how: &[Holds], number: u32) -> String {
    let own = names.iter().zip(how);
    let own = own.filter(|(_, h)| **h == Holds::Joined(number));
    own.map(|(n, _)| n.as_str()).collect::<Vec<_>>().join(", ")
}

fn currents(wires: &Wires, how: &[Carries], frequency: f64) -> Result<OfCurrents, String> {
    let at = wires.of.at(frequency);
    let counts = |i: &usize| how[*i] != Carries::Open;
    let unknown = (0..how.len())
        .filter(counts)
        .find(|i| !at.z[*i][*i].re.is_finite());
    if let Some(i) = unknown {
        return Err(format!(
            "The resistance of {} is not known: its material needs a resistivity.",
            wires.names[i]
        ));
    }
    let said = |e: &dyn std::fmt::Display| format!("There is no answer: {e}.");
    let joined = join_currents(&at.z, how).map_err(|e| said(&e))?;
    let over = wires.of.over(frequency);
    let all: Vec<(f64, Joined)> = (over.iter())
        .map(|at| Ok((at.frequency, join_currents(&at.z, how)?)))
        .collect::<Result<_, _>>()
        .map_err(|e: JoinError| said(&e))?;
    let count = joined.numbers.len();
    let own = |i: usize| {
        let z: Vec<_> = all.iter().map(|(f, j)| (*f, j.matrix[i][i])).collect();
        let one = joined.matrix[i][i];
        // At one frequency: what it is there.
        Ladder::fit(&z).unwrap_or(Ladder {
            resistance: one.re,
            inductance: one.im / (TAU * at.frequency),
            ..Ladder::default()
        })
    };
    let ladders = (0..count).map(own).collect();
    let last = all.last().map_or((at.frequency, &joined), |l| (l.0, &l.1));
    let mutual = (last.1.matrix.iter())
        .map(|row| row.iter().map(|z| z.im / (TAU * last.0)).collect())
        .collect();
    Ok(OfCurrents {
        names: (joined.numbers.iter())
            .map(|n| wired(&wires.names, how, *n))
            .collect(),
        frequency: at.frequency,
        joined,
        ladders,
        mutual,
    })
}

impl Found {
    pub(super) fn of(known: &Known, carries: &[Carries], holds: &[Holds], frequency: f64) -> Found {
        Found {
            currents: (known.wires.as_ref()).map(|w| currents(w, carries, frequency)),
            voltages: known.bodies.as_ref().map(|b| {
                let joined = join_voltages(&b.capacitance, holds)
                    .map_err(|e| format!("There is no answer: {e}."))?;
                let names = joined.numbers.iter().map(|n| held(&b.names, holds, *n));
                Ok(OfVoltages {
                    names: names.collect(),
                    joined,
                })
            }),
        }
    }

    fn known(&self) -> (Option<&OfCurrents>, Option<&OfVoltages>) {
        let currents = self.currents.as_ref().and_then(|c| c.as_ref().ok());
        let voltages = self.voltages.as_ref().and_then(|v| v.as_ref().ok());
        (currents, voltages)
    }

    pub(super) fn has_file(&self) -> bool {
        self.known() != (None, None)
    }

    /// What to know of the numbers, a sentence each.
    pub(super) fn said(&self) -> Vec<String> {
        let mut out = Vec::new();
        out.extend(
            self.currents
                .iter()
                .filter_map(|c| c.as_ref().err())
                .cloned(),
        );
        out.extend(
            self.voltages
                .iter()
                .filter_map(|v| v.as_ref().err())
                .cloned(),
        );
        let Some(c) = self.known().0 else { return out };
        for ((name, number), closes) in c.names.iter().zip(&c.joined.numbers).zip(&c.joined.closes)
        {
            if !closes {
                out.push(format!(
                    "The current of circuit {number} ({name}) does not come back through these \
                     conductors: its inductance is a part of one only, and makes sense in a sum \
                     over a closed way."
                ));
            }
        }
        let z = &c.joined.matrix;
        for (i, row) in z.iter().enumerate() {
            for (j, v) in row.iter().enumerate().skip(i + 1) {
                let both = (z[i][i].re * z[j][j].re).abs().sqrt();
                if v.re.abs() > SHARED * both {
                    out.push(format!(
                        "Circuits {} and {} share a resistance of {:.3e} ohm at {:.4e} Hz. A \
                         circuit file has no word for it: it is left out there.",
                        c.joined.numbers[i], c.joined.numbers[j], v.re, c.frequency
                    ));
                }
            }
        }
        for (number, l) in c.joined.numbers.iter().zip(&c.ladders) {
            if l.off > NEAR {
                out.push(format!(
                    "In the file circuit {number} is up to {:.0} % off its impedance over the \
                     frequency.",
                    100.0 * l.off
                ));
            }
        }
        out
    }

    /// The text of the file, or why there is none.
    pub(super) fn file(&self, title: &str) -> Result<String, String> {
        let (currents, voltages) = self.known();
        let mut said = self.said();
        if currents.is_some() && voltages.is_some() {
            said.push(
                "Join the pins of both parts yourself: half of a capacitance at each end of its \
                 conductor is a good beginning."
                    .into(),
            );
        }
        let currents = currents.map(|c| Currents {
            names: &c.names,
            ladders: &c.ladders,
            mutual: &c.mutual,
        });
        let voltages = voltages.map(|v| Voltages {
            names: &v.names,
            capacitance: &v.joined.matrix,
        });
        circuit_text(title, &said, currents.as_ref(), voltages.as_ref())
            .map_err(|e| format!("There is no file: {e}."))
    }
}

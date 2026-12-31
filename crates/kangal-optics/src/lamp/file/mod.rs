// SPDX-License-Identifier: AGPL-3.0-or-later
//! Files in which makers of lamps say how strong they shine in each
//! direction: the American text file (LM-63, `.ies`) and the European one
//! (EULUMDAT, `.ldt`).

mod american;
mod european;

/// What a file says.
#[derive(Clone, Debug, PartialEq)]
pub struct LampFile {
    /// As [`super::Measured::of`] takes them.
    pub rows: Vec<[f64; 3]>,
    /// lm that come out by the file's own words; `None`: it only has the
    /// strengths.
    pub lumens: Option<f64>,
    /// W; 0: it does not say.
    pub watts: f64,
}

/// Why a file is not read.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NoLamp {
    /// It is none of the two.
    Other,
    /// A number is missing or is no number.
    Broken,
    /// Its angles are counted another way (types A and B).
    Angles,
    /// The strengths change with the tilt of the lamp, which stands in
    /// another file.
    Tilt,
}

/// Is `text` such a file, and not a table of numbers?
pub fn is_one(text: &str) -> bool {
    american::is_one(text) || european::is_one(text)
}

pub fn read(text: &str) -> Result<LampFile, NoLamp> {
    if american::is_one(text) {
        american::read(text)
    } else if european::is_one(text) {
        european::read(text)
    } else {
        Err(NoLamp::Other)
    }
}

/// The rows of planes and angles with the strength at each.
fn rows(planes: &[f64], angles: &[f64], candela: &[f64]) -> Vec<[f64; 3]> {
    let at = |(p, turn): (usize, &f64)| {
        let own = &candela[p * angles.len()..(p + 1) * angles.len()];
        let turn = *turn;
        let row = move |(a, v): (&f64, &f64)| [turn, *a, *v];
        angles.iter().zip(own).map(row).collect::<Vec<_>>()
    };
    planes.iter().enumerate().flat_map(at).collect()
}

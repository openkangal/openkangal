// SPDX-License-Identifier: AGPL-3.0-or-later
//! Conductors joined at their ends, worked out from the matrices of the
//! single ones without a new field (docs/design/electro.md, "Conductors
//! joined").
//!
//! In a row `Z' = N^T Z N`, side by side `Z' = (M^T Z^-1 M)^-1`, shorted at
//! both ends `Z' = Z_kk - Z_kg Z_gg^-1 Z_gk`; charges the same way with the
//! capacitances: joined `M^T C M`, floating `C_kk - C_kg C_gg^-1 C_gk`.

use super::square::{around, inverse, without, Matrix};

/// What the current of a conductor does.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Carries {
    /// It goes through circuit `circuit`, from the start of the conductor to
    /// its end or `back`. Those of a circuit with the same `beside`, not 0,
    /// share it side by side.
    In {
        circuit: u32,
        back: bool,
        beside: u32,
    },
    /// It carries none.
    Open,
    /// Its two ends are joined: a shield, a ground wire.
    Shorted,
}

/// What the voltage of a conductor is.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Holds {
    /// That of all with the same number.
    Joined(u32),
    Grounded,
    /// It has no charge and takes its own.
    Floating,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum JoinError {
    /// Nothing is left that carries a current or has a voltage.
    Nothing,
    /// Two of these side by side go through different circuits, or against
    /// each other.
    NotBeside(usize, usize),
    /// The matrix has no inverse.
    Singular,
}

impl std::fmt::Display for JoinError {
    fn fmt(&self, f: &mut std::fmt::Formatter) -> std::fmt::Result {
        match self {
            JoinError::Nothing => write!(f, "nothing is left that a circuit could see"),
            JoinError::NotBeside(i, j) => write!(
                f,
                "conductors {} and {} are side by side, so they have to go through the same \
                 circuit the same way",
                i + 1,
                j + 1
            ),
            JoinError::Singular => write!(f, "two of the conductors cannot be told apart"),
        }
    }
}

impl std::error::Error for JoinError {}

/// A matrix for fewer things, each made of some of the first ones.
#[derive(Clone, Debug, PartialEq)]
pub struct Joined {
    pub matrix: Matrix,
    /// The number the caller gave each.
    pub numbers: Vec<u32>,
    /// Of each: does its current come back through the conductors? Of
    /// voltages always.
    pub closes: Vec<bool>,
}

/// The impedances (or inductances) `z` of conductors, joined as `how` says.
/// Joining side by side is right only with the impedances at the frequency.
pub fn join_currents(z: &Matrix, how: &[Carries]) -> Result<Joined, JoinError> {
    let mut kept = Vec::new();
    let mut shorted = Vec::new();
    for (i, c) in how.iter().enumerate() {
        match c {
            Carries::In { .. } => kept.push(i),
            Carries::Shorted => shorted.push(i),
            Carries::Open => {}
        }
    }
    if kept.is_empty() {
        return Err(JoinError::Nothing);
    }
    let left = without(z, &kept, &shorted).ok_or(JoinError::Singular)?;
    // Side by side: of each group the circuit, the way, and its first one.
    let mut groups: Vec<(u32, u32, bool, usize)> = Vec::new();
    let mut of: Vec<usize> = Vec::new();
    for i in &kept {
        let Carries::In {
            circuit,
            back,
            beside,
        } = how[*i]
        else {
            continue;
        };
        let own = groups.iter().position(|g| beside != 0 && g.0 == beside);
        of.push(match own {
            Some(g) if (groups[g].1, groups[g].2) != (circuit, back) => {
                return Err(JoinError::NotBeside(groups[g].3, *i));
            }
            Some(g) => g,
            None => {
                groups.push((beside, circuit, back, *i));
                groups.len() - 1
            }
        });
    }
    let beside = if groups.len() == kept.len() {
        left
    } else {
        let count = groups.len();
        let row = |g: usize| (0..count).map(move |k| f64::from(u8::from(k == g)));
        let m: Vec<Vec<f64>> = of.iter().map(|g| row(*g).collect()).collect();
        let flows = inverse(&left).ok_or(JoinError::Singular)?;
        inverse(&around(&m, &flows)).ok_or(JoinError::Singular)?
    };
    let mut numbers: Vec<u32> = groups.iter().map(|g| g.1).collect();
    numbers.sort_unstable();
    numbers.dedup();
    let way = |g: &(u32, u32, bool, usize), number: u32| match (g.1 == number, g.2) {
        (false, _) => 0.0,
        (true, false) => 1.0,
        (true, true) => -1.0,
    };
    let n: Vec<Vec<f64>> = (groups.iter())
        .map(|g| numbers.iter().map(|c| way(g, *c)).collect())
        .collect();
    let closes = (0..numbers.len())
        .map(|c| n.iter().map(|row| row[c]).sum::<f64>() == 0.0)
        .collect();
    Ok(Joined {
        matrix: around(&n, &beside),
        numbers,
        closes,
    })
}

/// The capacitances `c` (the matrix of Maxwell), joined as `how` says.
pub fn join_voltages(c: &Matrix, how: &[Holds]) -> Result<Joined, JoinError> {
    let mut kept = Vec::new();
    let mut floating = Vec::new();
    for (i, h) in how.iter().enumerate() {
        match h {
            Holds::Joined(_) => kept.push(i),
            Holds::Floating => floating.push(i),
            Holds::Grounded => {}
        }
    }
    if kept.is_empty() {
        return Err(JoinError::Nothing);
    }
    let left = without(c, &kept, &floating).ok_or(JoinError::Singular)?;
    let number = |i: &usize| match how[*i] {
        Holds::Joined(n) => n,
        _ => 0,
    };
    let mut numbers: Vec<u32> = kept.iter().map(number).collect();
    numbers.sort_unstable();
    numbers.dedup();
    let m: Vec<Vec<f64>> = (kept.iter())
        .map(|i| {
            let own = number(i);
            (numbers.iter())
                .map(|n| f64::from(u8::from(*n == own)))
                .collect()
        })
        .collect();
    Ok(Joined {
        matrix: around(&m, &left),
        closes: vec![true; numbers.len()],
        numbers,
    })
}

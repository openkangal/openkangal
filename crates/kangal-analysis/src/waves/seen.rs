// SPDX-License-Identifier: AGPL-3.0-or-later
//! The same ports seen another way, after the fields are known: from a plane
//! further in, and two of them as one pair.

use super::{wave_error, WaveCase};
use crate::AnalysisError;
use kangal_waves::{c64, in_pairs, Matrix, PortMode, Scattering, SweepPoint, J};

/// References of a pair may differ by this part: those of a mirrored pair of
/// lines differ by their meshes.
const EQUAL: f64 = 1e-2;

/// How the ports of a case are looked at.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Seen {
    /// Of each port the way from its face into the bodies to the plane its
    /// parameters are given at, mm; empty: at the faces.
    pub moved: Vec<f64>,
    /// Two ports each that are driven as one.
    pub pairs: Vec<[usize; 2]>,
}

/// Scattering parameters with pairs driven against each other and together.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct InPairs {
    pub names: Vec<String>,
    /// At the frequency of the pictures; `None` below a cut-off.
    pub shown: Option<Matrix>,
    /// By wave number, where all ports let a wave through.
    pub points: Vec<(f64, Matrix)>,
}

fn refuse<T>(why: String) -> Result<T, AnalysisError> {
    Err(AnalysisError::Condition(why))
}

impl Seen {
    /// Of ports of `case`; `of_mode`: the port of each mode.
    pub(super) fn check(&self, case: &WaveCase, of_mode: &[usize]) -> Result<(), AnalysisError> {
        let n = case.ports.len();
        if !(self.moved.is_empty() || self.moved.len() == n)
            || self.moved.iter().any(|l| !l.is_finite())
        {
            return Err(AnalysisError::BadInput("the planes of the ports"));
        }
        let mut used = vec![false; n];
        for port in self.pairs.iter().flatten() {
            if *port >= n || std::mem::replace(&mut used[*port], true) {
                return Err(AnalysisError::BadInput("the pairs of ports"));
            }
            if of_mode.iter().filter(|p| *p == port).count() != 1 {
                let name = &case.ports[*port].name;
                return refuse(format!("{name} is one of a pair, so it must have one mode"));
            }
        }
        Ok(())
    }

    /// `scattering` at the planes asked for. Modes no wave goes through stay
    /// as they are.
    pub(super) fn moved(
        &self,
        scattering: Scattering,
        modes: &[Option<PortMode>],
    ) -> Result<Scattering, AnalysisError> {
        if self.moved.iter().all(|l| *l == 0.0) {
            return Ok(scattering);
        }
        let turn = |(m, there): (&Option<PortMode>, &bool)| {
            let own = m.as_ref().filter(|_| *there);
            let beta = own.and_then(|m| Some((m.port, m.propagation?)));
            beta.map_or(c64::new(1.0, 0.0), |(port, beta)| {
                (J * beta * self.moved[port]).exp()
            })
        };
        let turns: Vec<c64> = modes.iter().zip(&scattering.there).map(turn).collect();
        scattering.moved(&turns).map_err(wave_error)
    }

    /// The pairs of `points` and of what holds at the frequency of the
    /// pictures; `None` without a pair.
    pub(super) fn in_pairs(
        &self,
        names: &[String],
        of_mode: &[usize],
        shown: &Scattering,
        points: &[SweepPoint],
    ) -> Result<Option<InPairs>, AnalysisError> {
        if self.pairs.is_empty() {
            return Ok(None);
        }
        let mode = |port: &usize| of_mode.iter().position(|p| p == port).unwrap_or(0);
        let pairs: Vec<[usize; 2]> = self
            .pairs
            .iter()
            .map(|p| [mode(&p[0]), mode(&p[1])])
            .collect();
        for [a, b] in &pairs {
            let (one, other) = (shown.refer[*a], shown.refer[*b]);
            if (one - other).norm() > EQUAL * one.norm() {
                return refuse(format!(
                    "{} and {} refer to different resistances: a pair needs the same one for both",
                    names[*a], names[*b]
                ));
            }
        }
        let mut called = names.to_vec();
        for [a, b] in &pairs {
            called[*a] = format!("{} against {}", names[*a], names[*b]);
            called[*b] = format!("{} with {}", names[*a], names[*b]);
        }
        let of = |s: &Scattering| (s.there.iter().all(|t| *t)).then(|| in_pairs(&s.s, &pairs));
        let points = points.iter();
        Ok(Some(InPairs {
            names: called,
            shown: of(shown),
            points: points
                .filter_map(|p| Some((p.wave_number, of(&p.scattering)?)))
                .collect(),
        }))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn even(refer: [f64; 2]) -> Scattering {
        Scattering {
            s: Matrix::of(2, |i, j| c64::new(if i == j { 0.5 } else { 0.1 }, 0.0)),
            admittance: Matrix::one(2),
            refer: refer.map(|r| c64::new(r, 0.0)).to_vec(),
            there: vec![true; 2],
        }
    }

    #[test]
    fn two_equal_ports_as_a_pair() {
        let seen = Seen {
            pairs: vec![[1, 0]],
            ..Seen::default()
        };
        let names = ["A".to_owned(), "B".to_owned()];
        let found = seen.in_pairs(&names, &[0, 1], &even([0.02; 2]), &[]);
        let found = found.unwrap().unwrap();
        assert_eq!(found.names, ["B with A", "B against A"]);
        let s = found.shown.unwrap();
        assert!((s.at(1, 1).re - 0.4).abs() < 1e-12 && (s.at(0, 0).re - 0.6).abs() < 1e-12);
        assert!(s.at(0, 1).norm() < 1e-12);
        let unlike = seen.in_pairs(&names, &[0, 1], &even([0.02, 0.01]), &[]);
        assert!(unlike.is_err());
    }
}

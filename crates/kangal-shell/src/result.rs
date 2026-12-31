// SPDX-License-Identifier: AGPL-3.0-or-later
//! The state of a shell element: strains at its stations and corners, forces
//! per length, and the stress of each layer.

use crate::element::Frame;
use crate::model::{Model, ShellError};
use crate::parts::Parts;
use kangal_fe::von_mises;

/// The eight strains (`e11, e22, g12, k11, k22, k12, g13, g23`) of one place
/// in the axes there.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct CornerStrains {
    pub frame: Frame,
    pub strains: [f64; 8],
}

#[derive(Clone, Debug, PartialEq)]
pub struct ShellState {
    pub(crate) stations: Vec<CornerStrains>,
    /// The area each station stands for.
    pub(crate) weights: Vec<f64>,
}

impl Model {
    /// The states of all shell elements for values of the whole model.
    pub(crate) fn states(
        &self,
        layers: &Parts,
        values: &[f64],
    ) -> Result<Vec<ShellState>, ShellError> {
        (0..self.shells.len())
            .map(|n| ShellState::of(self, layers, n, values))
            .collect()
    }
}

impl ShellState {
    pub(crate) fn of(
        model: &Model,
        layers: &Parts,
        n: usize,
        values: &[f64],
    ) -> Result<ShellState, ShellError> {
        let element = model.element(n, layers)?;
        let corners = model.shells[n].corners();
        let at = |a: usize| values[6 * corners[a / 6] as usize + a % 6];
        let stations = element
            .stations
            .iter()
            .map(|s| CornerStrains {
                frame: s.frame,
                strains: s.strains.map(|row| {
                    let own = row[..element.unknowns()].iter().enumerate();
                    own.map(|(a, r)| r * at(a)).sum()
                }),
            })
            .collect();
        Ok(ShellState {
            stations,
            weights: element.stations.iter().map(|s| s.weight).collect(),
        })
    }

    /// Three or four, as many as it has stations.
    pub(crate) fn corners(&self) -> usize {
        self.stations.len()
    }

    pub fn area(&self) -> f64 {
        self.weights.iter().sum()
    }

    /// In the middle of the element.
    pub fn middle(&self) -> CornerStrains {
        self.mixed(&vec![1.0 / self.stations.len() as f64; self.stations.len()])
    }

    /// At corner `a`, carried on from inside.
    pub fn corner(&self, a: usize) -> CornerStrains {
        let count = self.stations.len();
        let shares = corner_shares(count, a);
        let mut out = self.mixed(&shares);
        if count == 4 {
            out.frame = self.stations[a].frame;
        }
        out
    }

    fn mixed(&self, shares: &[f64]) -> CornerStrains {
        let mut strains = [0.0; 8];
        for (s, w) in self.stations.iter().zip(shares) {
            for (o, v) in strains.iter_mut().zip(s.strains) {
                *o += w * v;
            }
        }
        CornerStrains {
            frame: self.stations[0].frame,
            strains,
        }
    }
}

/// What each of `count` stations counts at corner `a`, carried on from inside.
pub(crate) fn corner_shares(count: usize, a: usize) -> Vec<f64> {
    if count == 3 {
        // Station `k` lies between the corners `k` and `k + 1`.
        return (0..3)
            .map(|k| if (a + 1) % 3 == k { -1.0 } else { 1.0 })
            .collect();
    }
    let far = 3f64.sqrt();
    let (near, side, over) = (1.0 + 0.5 * far, -0.5, 1.0 - 0.5 * far);
    (0..4)
        .map(|k| [near, side, over, side][(k + 4 - a) % 4])
        .collect()
}

/// A stress `11, 22, 12` in a frame as `xx yy zz yz xz xy`.
pub(crate) fn spatial(frame: &Frame, [s1, s2, s12]: [f64; 3]) -> [f64; 6] {
    let [a, b, _] = frame;
    let of = |i: usize, j: usize| {
        s1 * a[i] * a[j] + s2 * b[i] * b[j] + s12 * (a[i] * b[j] + b[i] * a[j])
    };
    [of(0, 0), of(1, 1), of(2, 2), of(1, 2), of(0, 2), of(0, 1)]
}

/// The equivalent stress of a stress `11, 22, 12`.
pub fn equivalent([s1, s2, s12]: [f64; 3]) -> f64 {
    von_mises(&[s1, s2, 0.0, 0.0, 0.0, s12])
}

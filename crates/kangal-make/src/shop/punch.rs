// SPDX-License-Identifier: AGPL-3.0-or-later
//! A punch of the press brake by its outline: how far it reaches to the front
//! and to the back at each height over its tip.

use super::{Limit, Shop};
use glam::DVec2;
use serde::{Deserialize, Serialize};

/// The flanks of the usual straight punch leave its tip at this angle from the
/// upright, degrees.
const FLANK: f64 = 30.0;

#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Punch {
    pub id: String,
    /// `[height, reach]` from the tip up, mm; a reach below zero lies behind
    /// the line of the tip, as in a swan-neck.
    pub front: Vec<[f64; 2]>,
    /// The same towards the back.
    pub back: Vec<[f64; 2]>,
    /// The shortest piece it is parted into, mm; 0: it is one bar.
    #[serde(default)]
    pub piece: f64,
}

/// The reach at `height`.
fn at(side: &[[f64; 2]], height: f64) -> f64 {
    let above = side.iter().position(|p| p[0] >= height);
    match above {
        Some(0) => side[0][1],
        None => side.last().map_or(0.0, |p| p[1]),
        Some(n) => {
            let ([a, x], [b, y]) = (side[n - 1], side[n]);
            x + (y - x) * (height - a) / (b - a)
        }
    }
}

impl Punch {
    /// A straight one.
    pub fn straight(thick: f64, height: f64, piece: f64) -> Punch {
        let half = 0.5 * thick;
        let flank = (half / FLANK.to_radians().tan()).min(height);
        let side = vec![[0.0, 0.0], [flank, half], [height, half]];
        Punch {
            id: String::new(),
            front: side.clone(),
            back: side,
            piece,
        }
    }

    /// From the tip to the beam that holds it.
    pub fn height(&self) -> f64 {
        let top = |side: &[[f64; 2]]| side.last().map_or(0.0, |p| p[0]);
        f64::max(top(&self.front), top(&self.back))
    }

    pub fn is_sound(&self) -> bool {
        let finite = |p: &[f64; 2]| p.iter().all(|v| v.is_finite());
        let side = |s: &[[f64; 2]]| {
            s.len() >= 2
                && s[0][0] == 0.0
                && s.iter().all(finite)
                && s.windows(2).all(|w| w[1][0] > w[0][0])
        };
        // It has a body at every height.
        let thick = |h: f64| at(&self.front, h) + at(&self.back, h) >= 0.0;
        self.piece.is_finite()
            && self.piece >= 0.0
            && side(&self.front)
            && side(&self.back)
            && self.front.iter().chain(&self.back).all(|p| thick(p[0]))
    }

    /// Its outline, the front to the right, or turned about.
    pub fn outline(&self, turned: bool) -> Vec<DVec2> {
        let (right, left) = match turned {
            false => (&self.front, &self.back),
            true => (&self.back, &self.front),
        };
        let top = self.height();
        let mut out: Vec<DVec2> = right.iter().map(|p| DVec2::new(p[1], p[0])).collect();
        out.push(DVec2::new(at(right, top), top));
        out.push(DVec2::new(-at(left, top), top));
        out.extend(left.iter().rev().map(|p| DVec2::new(-p[1], p[0])));
        out.dedup_by(|a, b| a.distance(*b) < 1e-9);
        if out.first() == out.last() {
            out.pop();
        }
        out
    }
}

impl Shop {
    /// The punches of the table in its order, or the straight one of the single
    /// values while there is none.
    pub fn punches(&self) -> Vec<Punch> {
        match self.tables.press_punches.is_empty() {
            true => vec![Punch::straight(
                self.get(Limit::PunchThick),
                self.get(Limit::PunchHeight),
                self.get(Limit::PunchPiece),
            )],
            false => self.tables.press_punches.clone(),
        }
    }
}

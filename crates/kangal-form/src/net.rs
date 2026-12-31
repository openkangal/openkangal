// SPDX-License-Identifier: AGPL-3.0-or-later
//! A mesh of triangles whose shape is to be found.

use crate::forces::Forces;
use glam::DVec3;
use std::collections::BTreeMap;
use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub struct Net {
    /// Row by row.
    pub points: Vec<DVec3>,
    pub triangles: Vec<[u32; 3]>,
    /// Points that stay where they are.
    pub fixed: Vec<bool>,
    /// The number of rows and of points in each.
    pub rows: [usize; 2],
    /// Whether each row is closed: its last point is followed by its first.
    pub round: bool,
}

/// A net in equilibrium.
#[derive(Clone, Debug, PartialEq)]
pub struct Found {
    pub net: Net,
    pub area: f64,
    /// The forces in every triangle, per length.
    pub forces: Vec<Forces>,
    pub rounds: usize,
}

/// Why no shape was found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum NetError {
    /// A number out of range; which.
    Value(&'static str),
    /// A curve with too few points.
    ShortCurve,
    /// Opposite curves have different numbers of points.
    Unequal,
    /// The ends of neighbouring curves do not meet.
    Open,
    /// No point is fixed, or all are.
    Fixed,
    /// The film draws together to nothing: the curves are too far apart.
    Collapses,
    /// No equilibrium was found: the load is too large for the tension.
    NotSettled,
    Stopped,
}

impl fmt::Display for NetError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            NetError::Value(what) => return write!(f, "{what} is out of range"),
            NetError::ShortCurve => "a boundary curve has too few points",
            NetError::Unequal => "opposite curves need the same number of points",
            NetError::Open => "the boundary curves do not meet at their ends",
            NetError::Fixed => "some points must be held and some free",
            NetError::Collapses => {
                "the film draws together to nothing; bring the curves nearer to each other"
            }
            NetError::NotSettled => "no equilibrium; the load is too large for the tension",
            NetError::Stopped => "stopped",
        })
    }
}

impl std::error::Error for NetError {}

impl Net {
    pub fn corners(&self, t: usize) -> [DVec3; 3] {
        self.triangles[t].map(|n| self.points[n as usize])
    }

    /// Half the cross product of two sides: the normal times the area.
    pub(crate) fn turned_area(&self, t: usize) -> DVec3 {
        let [a, b, c] = self.corners(t);
        0.5 * (b - a).cross(c - a)
    }

    pub fn area(&self) -> f64 {
        (0..self.triangles.len())
            .map(|t| self.turned_area(t).length())
            .sum()
    }

    /// The lines between neighbouring points, each once, and whether only one
    /// triangle has it.
    pub(crate) fn lines(&self) -> Vec<([u32; 2], bool)> {
        let mut seen = BTreeMap::new();
        for t in &self.triangles {
            for c in 0..3 {
                let (a, b) = (t[c], t[(c + 1) % 3]);
                *seen.entry([a.min(b), a.max(b)]).or_insert(0) += 1;
            }
        }
        seen.into_iter().map(|(l, n)| (l, n == 1)).collect()
    }

    /// Whether some points are held and some free.
    pub(crate) fn check_fixed(&self) -> Result<(), NetError> {
        let held = self.fixed.iter().filter(|f| **f).count();
        if held == 0 || held == self.fixed.len() {
            return Err(NetError::Fixed);
        }
        Ok(())
    }

    /// The point in a row and column.
    pub fn at(&self, row: usize, column: usize) -> DVec3 {
        self.points[row * self.rows[1] + column]
    }

    /// The largest size of the net.
    pub(crate) fn size(&self) -> f64 {
        let low = self
            .points
            .iter()
            .copied()
            .fold(DVec3::INFINITY, DVec3::min);
        let high = self
            .points
            .iter()
            .copied()
            .fold(DVec3::NEG_INFINITY, DVec3::max);
        (high - low).length()
    }
}

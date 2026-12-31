// SPDX-License-Identifier: AGPL-3.0-or-later
//! What an impact did to the bodies that should hold what flies, and what is
//! left of the balance of the body it came from
//! (docs/design/impact-cases.md, "Shields").

use serde::{Deserialize, Serialize};

/// How a shield came out of it.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, PartialOrd, Ord, Serialize, Deserialize)]
pub enum ShieldVerdict {
    /// It has its old shape again.
    #[default]
    Held,
    /// It keeps a dent, but is whole.
    Bulged,
    /// Some of it broke; what flew stayed on its side.
    Torn,
    /// What flew is on the other side.
    Through,
}

impl ShieldVerdict {
    /// The text key of what it says.
    pub fn key(self) -> &'static str {
        match self {
            ShieldVerdict::Held => "ana_shield_held",
            ShieldVerdict::Bulged => "ana_shield_bulged",
            ShieldVerdict::Torn => "ana_shield_torn",
            ShieldVerdict::Through => "ana_shield_through",
        }
    }
}

/// The largest opening through a shield.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ShieldHole {
    /// Along the wall, mm².
    pub area: f64,
    /// Its longest way across, along the wall, mm.
    pub width: f64,
}

/// One body that was reached.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct ShieldValues {
    /// Of the body.
    pub name: String,
    pub verdict: ShieldVerdict,
    /// How far its places moved until the end, the largest, mm.
    pub bulge: f64,
    /// Its largest plastic strain.
    pub strain: f64,
    /// The part of its elements that broke.
    pub broken: f64,
    /// The largest part of a body that flew which is on its other side.
    pub passed: f64,
    /// Absent while it is closed.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub hole: Option<ShieldHole>,
    /// The energy its lasting strain took, J.
    #[serde(default)]
    pub taken: f64,
}

/// All that were reached.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Shielding {
    /// Never empty.
    pub each: Vec<ShieldValues>,
    /// The speed of the fastest body that flew at the end, m/s.
    pub left: f64,
    /// Hardly anything was taken for good any more at the end: following it
    /// longer would not change the verdict.
    pub over: bool,
}

impl Shielding {
    /// Of all together. What went through one may still be held by the next;
    /// so it is through when it is through all of them, else as the worst of
    /// those that held it.
    pub fn verdict(&self) -> ShieldVerdict {
        let all = self.each.iter().map(|s| s.verdict);
        let held = all.filter(|v| *v != ShieldVerdict::Through);
        held.max().unwrap_or(ShieldVerdict::Through)
    }

    pub fn bulge(&self) -> f64 {
        self.each.iter().map(|s| s.bulge).fold(0.0, f64::max)
    }

    /// The largest plastic strain of any.
    pub fn strain(&self) -> f64 {
        self.each.iter().map(|s| s.strain).fold(0.0, f64::max)
    }

    /// The energy the lasting strain of all took, J.
    pub fn taken(&self) -> f64 {
        self.each.iter().map(|s| s.taken).sum()
    }

    /// The largest hole in any.
    pub fn hole(&self) -> Option<ShieldHole> {
        let all = self.each.iter().filter_map(|s| s.hole);
        all.max_by(|a, b| a.area.total_cmp(&b.area))
    }
}

/// What a body that was in balance is without the pieces it let go.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct LeftUnbalance {
    /// Of all pieces, kg.
    pub mass: f64,
    /// The middle of their mass, mm.
    pub at: [f64; 3],
    /// From the axis to there, mm.
    pub offset: f64,
    /// 1/min, when they were let go.
    pub turns: f64,
}

impl LeftUnbalance {
    /// Mass times distance, g·mm, as an unbalance is given.
    pub fn amount(&self) -> f64 {
        1e3 * self.mass * self.offset
    }

    /// The force that turns with the body at that speed, N.
    pub fn force(&self) -> f64 {
        let w = self.turns * std::f64::consts::PI / 30.0;
        self.mass * 1e-3 * self.offset * w * w
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_piece_leaves_its_moment_and_its_force() {
        let left = LeftUnbalance {
            mass: 0.002,
            offset: 30.0,
            turns: 60_000.0,
            ..LeftUnbalance::default()
        };
        assert!((left.amount() - 60.0).abs() < 1e-9);
        // 2 g on 30 mm at 1000 turns a second.
        let want = 0.002 * 0.03 * (2000.0 * std::f64::consts::PI).powi(2);
        assert!((left.force() / want - 1.0).abs() < 1e-12);
    }

    #[test]
    fn what_goes_through_the_liner_may_be_held_by_the_casing() {
        use ShieldVerdict::*;
        let of = |all: &[ShieldVerdict]| {
            let each = all.iter().map(|v| ShieldValues {
                verdict: *v,
                ..ShieldValues::default()
            });
            let all = Shielding {
                each: each.collect(),
                ..Shielding::default()
            };
            all.verdict()
        };
        assert_eq!(of(&[Through, Bulged]), Bulged);
        assert_eq!(of(&[Torn, Held]), Torn);
        assert_eq!(of(&[Through, Through]), Through);
        assert_eq!(of(&[Held]), Held);
    }
}

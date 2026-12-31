// SPDX-License-Identifier: AGPL-3.0-or-later
//! The balance of the moments about the axis in rows of blades: what the walls of a row do to the
//! fluid is what its swirl carries out more than in, and what a row lets go the next one gets
//! (docs/design/blade-passage.md).

use super::builder::Medium;
use super::Passage;
use kangal_field::larger;
use kangal_flow::Place;

/// Moments below this part of that of a flow which goes round as fast as it goes on are none:
/// where nothing turns, what is left is rounding.
const NONE: f64 = 0.01;

/// Of the whole wheel, not of one passage, by the right hand about the axis, N m.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Moments {
    /// What the swirl carries in and out.
    pub comes: f64,
    pub leaves: f64,
    /// What all walls do to the fluid, those that stand still too.
    pub walls: f64,
    /// What it would carry if it went round as fast as it goes on.
    pub most: f64,
}

/// Two moments that should be the same.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Balance {
    /// 0 is the first row.
    pub row: usize,
    pub between: BalanceOf,
    /// N m.
    pub wanted: f64,
    pub found: f64,
    /// By how much they differ, over the largest moment of all rows.
    pub off: f64,
}

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum BalanceOf {
    /// The walls of the row (found) and the change of the swirl through it (wanted).
    WallsAndSwirl,
    /// What the row gets (found) and what the one before it lets go (wanted).
    Rows,
}

/// All balances of rows in the order the fluid meets them; none where nothing turns.
pub fn balances(rows: &[Moments]) -> Vec<Balance> {
    let of = |pick: fn(&Moments) -> f64| rows.iter().map(pick).fold(0.0, larger);
    let scale = of(|m| m.walls.abs().max(m.comes.abs()).max(m.leaves.abs()));
    if scale.is_nan() || scale <= NONE * of(|m| m.most) {
        return Vec::new();
    }
    let one = |row, between, wanted: f64, found: f64| Balance {
        row,
        between,
        wanted,
        found,
        off: (found - wanted).abs() / scale,
    };
    let mut out = Vec::new();
    for (row, m) in rows.iter().enumerate() {
        if row > 0 {
            out.push(one(row, BalanceOf::Rows, rows[row - 1].leaves, m.comes));
        }
        let change = m.leaves - m.comes;
        out.push(one(row, BalanceOf::WallsAndSwirl, change, m.walls));
    }
    out
}

impl Passage<'_> {
    /// What the swirl carries out through `place`, N m in one passage, and what it would carry
    /// there if it went round as fast as it goes through.
    fn swirl_through(&self, medium: &Medium, place: Place) -> [f64; 2] {
        let mesh = &self.region.mesh;
        let axis = self.case.axis.normalize_or_zero();
        let mut out = [0.0; 2];
        for b in mesh.bounds.iter().filter(|b| b.place == place) {
            let u = medium.velocity(b.cell as usize);
            let from = mesh.bound_centre(b) - self.way.through;
            let passes = medium.state(b.cell as usize)[0] * u.dot(b.area);
            let through = u.dot(b.area.normalize_or_zero());
            let radius = (from - axis * from.dot(axis)).length();
            out[0] += passes * axis.dot(from.cross(u));
            out[1] += (passes * through * radius).abs();
        }
        out
    }

    /// `walls`: what they do to the fluid of one passage, N m.
    pub(super) fn moments(&self, medium: &Medium, walls: f64) -> Moments {
        let blades = f64::from(self.case.blades);
        let [into, _] = self.swirl_through(medium, super::FRONT);
        let [leaves, most] = self.swirl_through(medium, self.exit());
        Moments {
            comes: -blades * into,
            leaves: blades * leaves,
            walls: blades * walls,
            most: blades * most,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// A wheel gives 0.083 N m. Vanes that get all of it and let nothing go take 0.083; when
    /// only 0.060 comes to them, it is the gap that loses it, and not their walls.
    #[test]
    fn a_loss_is_found_where_it_is() {
        let of = |comes, leaves, walls| Moments {
            comes,
            leaves,
            walls,
            most: 0.2,
        };
        let wheel = of(0.0, 0.083, 0.083);
        let off = |rows: &[Moments]| -> Vec<f64> { balances(rows).iter().map(|b| b.off).collect() };
        assert!(off(&[wheel, of(0.083, 0.0, -0.083)])
            .iter()
            .all(|o| *o < 1e-12));
        let all = balances(&[wheel, of(0.060, 0.0, -0.060)]);
        assert_eq!(all.len(), 3);
        assert!((all[1].off - 0.277).abs() < 1e-3 && all[1].between == BalanceOf::Rows);
        assert_eq!((all[1].row, all[1].wanted, all[1].found), (1, 0.083, 0.060));
        assert!(all[0].off < 1e-12 && all[2].off < 1e-12);
        // Straight vanes in a flow that does not turn.
        assert!(balances(&[of(0.0, 1e-5, 3e-5); 2]).is_empty());
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! A part cut from a side at any angle: how the table has to stand, and where a
//! place of the part is then (docs/design/tool-paths-forms.md, "Sides"). The part
//! stands on a plate that turns about Z (C); the plate lies on a cradle that tilts
//! about X (A). Angles in radians, places in mm, those of the machine with its
//! straight axes at 0.

use glam::{DMat3, DVec3};
use std::f64::consts::{PI, TAU};

/// How the table stands: the tilt A and the turn C.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Stand {
    pub tilt: f64,
    pub turn: f64,
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Table {
    /// A place on the axis the plate turns about.
    pub turns_at: DVec3,
    /// A place on the axis the cradle tilts about.
    pub tilts_at: DVec3,
    /// How far it tilts, from and to.
    pub travel: [f64; 2],
}

/// The turn to the same place that is nearest to `last`.
fn nearest(turn: f64, last: f64) -> f64 {
    last + (turn - last + PI).rem_euclid(TAU) - PI
}

impl Stand {
    /// What the table does to a direction of the part.
    pub fn matrix(&self) -> DMat3 {
        DMat3::from_rotation_x(self.tilt) * DMat3::from_rotation_z(self.turn)
    }

    /// The two ways in which the side `w` of the part looks at the tool. When it
    /// does so already the plate stays as it is in `last`.
    pub fn both(w: DVec3, last: f64) -> Option<[Stand; 2]> {
        let w = w.try_normalize()?;
        let flat = w.x.hypot(w.y);
        let tilt = flat.atan2(w.z);
        if flat < 1e-9 {
            return Some([Stand { tilt, turn: last }; 2]);
        }
        let turn = w.x.atan2(w.y);
        let of = |tilt: f64, turn: f64| Stand {
            tilt,
            turn: nearest(turn, last),
        };
        Some([of(tilt, turn), of(-tilt, turn + PI)])
    }
}

impl Table {
    pub fn reaches(&self, s: &Stand) -> bool {
        let [from, to] = self.travel;
        (from - 1e-9..=to + 1e-9).contains(&s.tilt)
    }

    /// The way in which `w` looks at the tool that needs the shorter turn from
    /// `last`; with `other` the other one. `None`: the table does not tilt so far.
    pub fn stand(&self, w: DVec3, last: f64, other: bool) -> Option<Stand> {
        let both = Stand::both(w, last)?;
        let mut can: Vec<Stand> = both.into_iter().filter(|s| self.reaches(s)).collect();
        can.sort_by(|a, b| (a.turn - last).abs().total_cmp(&(b.turn - last).abs()));
        match other {
            true => can.get(1).copied(),
            false => can.first().copied(),
        }
    }

    /// Where the place `p` is when the table stands like `s`.
    pub fn place(&self, p: DVec3, s: &Stand) -> DVec3 {
        let on_plate = DMat3::from_rotation_z(s.turn) * (p - self.turns_at) + self.turns_at;
        DMat3::from_rotation_x(s.tilt) * (on_plate - self.tilts_at) + self.tilts_at
    }

    /// How far `places` come from the axis the cradle tilts about, whichever way
    /// the plate is turned: so much room they need when the table moves.
    pub fn room(&self, places: &[DVec3]) -> f64 {
        let one = |p: &DVec3| {
            let d = *p - self.turns_at;
            let off = (self.turns_at.y - self.tilts_at.y).abs() + d.x.hypot(d.y);
            off.hypot(p.z - self.tilts_at.z)
        };
        places.iter().map(one).fold(0.0, f64::max)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    const TABLE: Table = Table {
        turns_at: DVec3::new(200.0, 150.0, 0.0),
        tilts_at: DVec3::new(0.0, 150.0, -60.0),
        travel: [-2.0, 2.0],
    };

    #[test]
    fn a_side_has_two_ways_to_look_up() {
        let w = DVec3::new(0.3, -0.4, 0.8);
        let both = Stand::both(w, 0.0).unwrap();
        let degrees = both.map(|s| [s.tilt.to_degrees(), s.turn.to_degrees()]);
        let want = [[32.005_383, 143.130_102], [-32.005_383, -36.869_898]];
        for (s, w) in degrees.iter().flatten().zip(want.iter().flatten()) {
            assert!((s - w).abs() < 1e-6, "{degrees:?}");
        }
        for s in &both {
            assert!((s.matrix() * w.normalize() - DVec3::Z).length() < 1e-14);
        }
        // The shorter turn, and what the travel allows.
        assert_eq!(TABLE.stand(w, 0.0, false), Some(both[1]));
        assert_eq!(TABLE.stand(w, 0.0, true), Some(both[0]));
        let one = Table {
            travel: [-0.1, 2.0],
            ..TABLE
        };
        assert_eq!(one.stand(w, 0.0, false), Some(both[0]));
        assert_eq!(one.stand(w, 0.0, true), None);
        let short = Table {
            travel: [-0.1, 0.1],
            ..TABLE
        };
        assert_eq!(short.stand(w, 0.0, false), None);
        assert_eq!(TABLE.stand(DVec3::Z, 0.7, false).unwrap().turn, 0.7);
    }

    /// A block 100 x 80 x 50 with its corner at 150, 110, 0 on the plate.
    #[test]
    fn five_sides_of_a_block() {
        let corner = DVec3::new(150.0, 110.0, 0.0);
        for (w, middle, stand, want) in [
            (
                DVec3::Z,
                [50.0, 40.0, 50.0],
                [0.0, 0.0],
                [200.0, 150.0, 50.0],
            ),
            (
                DVec3::X,
                [100.0, 40.0, 25.0],
                [90.0, 90.0],
                [200.0, 65.0, -10.0],
            ),
            (
                -DVec3::X,
                [0.0, 40.0, 25.0],
                [90.0, -90.0],
                [200.0, 65.0, -10.0],
            ),
            (
                DVec3::Y,
                [50.0, 80.0, 25.0],
                [90.0, 0.0],
                [200.0, 65.0, -20.0],
            ),
            (
                -DVec3::Y,
                [50.0, 0.0, 25.0],
                [90.0, 180.0],
                [200.0, 65.0, -20.0],
            ),
        ] {
            let s = Stand::both(w, 0.0).unwrap()[0];
            assert!((s.tilt.to_degrees() - stand[0]).abs() < 1e-9);
            // 180 and -180 are one place.
            let off = (s.turn.to_degrees() - stand[1]).rem_euclid(360.0);
            assert!(off.min(360.0 - off) < 1e-9, "{w}: {s:?}");
            let at = TABLE.place(corner + DVec3::from(middle), &s);
            assert!(at.distance(DVec3::from(want)) < 1e-9, "{w}: {at}");
        }
        // The far corners of the block: 64.03 from the turning axis, 110 up.
        let all = [corner, corner + DVec3::new(100.0, 80.0, 50.0)];
        let by_hand = (50f64.hypot(40.0)).hypot(110.0);
        assert!((TABLE.room(&all) - by_hand).abs() < 1e-9);
    }
}

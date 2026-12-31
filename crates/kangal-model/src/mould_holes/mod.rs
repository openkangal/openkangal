// SPDX-License-Identifier: AGPL-3.0-or-later
//! Mould Holes (docs/design/mould-details.md): the drilled lines a mould is
//! cooled through, the holes of its ejector pins, and the pins themselves with
//! heads cut to the face they push. The walls that are left are measured on the
//! exact faces and told where they are thinner than asked.

mod making;
mod room;
mod ways;

use crate::doc::{FeatureId, Reference};
use crate::links::{LinkVisitor, Links};
use serde::{Deserialize, Serialize};

pub use making::{made, Made};
pub use room::{Close, Room};
pub use ways::{Bore, Turned};

/// What the feature makes.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum HolesFor {
    /// Holes along straight lines, taken out of the body.
    #[default]
    Water,
    /// Holes through the body at points, along the way the pins push.
    Pins,
    /// The pins for the holes of another Mould Holes, added to the body.
    PinBodies,
}

impl HolesFor {
    pub const ALL: [HolesFor; 3] = [HolesFor::Water, HolesFor::Pins, HolesFor::PinBodies];
}

/// Which ends of a line are carried on to the outside, where the drill comes
/// from.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum DrilledFrom {
    #[default]
    Start,
    End,
    Both,
    /// The lines are as long as they are drawn.
    Drawn,
}

impl DrilledFrom {
    pub const ALL: [DrilledFrom; 4] = [
        DrilledFrom::Start,
        DrilledFrom::End,
        DrilledFrom::Both,
        DrilledFrom::Drawn,
    ];
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MouldHoles {
    #[serde(default)]
    pub makes: HolesFor,
    /// Water: sketches, lines or edges, all straight. Pins: points or sketches
    /// of points.
    #[serde(default)]
    pub places: Vec<Reference>,
    /// The way the pins push; none: z.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pull: Option<Reference>,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub reversed: bool,
    /// Of the hole for water, or of the pin, mm.
    pub diameter: f64,
    #[serde(default)]
    pub from: DrilledFrom,
    /// The least wall to the faces of the body.
    pub wall: f64,
    /// The least wall to other holes, and beside a pin to everything.
    pub apart: f64,
    /// The hole of a pin beyond the pin, on the diameter.
    #[serde(default)]
    pub play: f64,
    /// How far behind the face the hole fits the pin; 0: all through.
    #[serde(default)]
    pub guided: f64,
    /// How much wider it is behind that, on the diameter.
    #[serde(default)]
    pub relief: f64,
    /// The holes the pins are for.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub of: Option<FeatureId>,
    /// How far the pins stand out at the back.
    #[serde(default)]
    pub behind: f64,
    /// The foot of a pin; a height of 0: no foot.
    #[serde(default)]
    pub foot_diameter: f64,
    #[serde(default)]
    pub foot_height: f64,
    /// The foot has a flat side, so that a leaning head cannot turn.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub flat: bool,
}

impl Default for MouldHoles {
    fn default() -> MouldHoles {
        let mut x = MouldHoles {
            makes: HolesFor::Water,
            places: Vec::new(),
            pull: None,
            reversed: false,
            diameter: 8.0,
            from: DrilledFrom::Start,
            wall: 0.0,
            apart: 0.0,
            play: 0.02,
            guided: 20.0,
            relief: 0.5,
            of: None,
            behind: 40.0,
            foot_diameter: 10.0,
            foot_height: 4.0,
            flat: false,
        };
        x.usual_walls();
        x
    }
}

impl MouldHoles {
    /// The walls proposed for the diameter: one and a half of it to the part,
    /// half of it to other holes.
    pub fn usual_walls(&mut self) {
        self.wall = 1.5 * self.diameter;
        self.apart = 0.5 * self.diameter;
    }

    pub fn adds(&self) -> bool {
        self.makes == HolesFor::PinBodies
    }

    /// Features it is made from.
    pub fn references(&self) -> impl Iterator<Item = FeatureId> + '_ {
        let refs = self.places.iter().chain(&self.pull);
        self.of.into_iter().chain(refs.flat_map(|r| r.features()))
    }
}

impl Links for Box<MouldHoles> {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        if let Some(of) = &mut self.of {
            v.feature(of);
        }
        for r in self.places.iter_mut().chain(&mut self.pull) {
            v.reference(r);
        }
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is known about one standard part: designation, dimensions,
//! strength, holes, matching parts.

use crate::family::Choice;
use crate::iso286;
use crate::material::Material;
use crate::strength::PropertyClass;
use crate::thread::ThreadSize;
use crate::tightening::Tightening;

/// A dimension of the part.
#[derive(Clone, Debug, PartialEq)]
pub struct Dimension {
    /// The letter used for it ("k").
    pub symbol: &'static str,
    pub name: &'static str,
    /// mm, or in `unit`.
    pub value: f64,
    /// Of a value that is no length; `-`: a plain number.
    pub unit: &'static str,
    /// Largest and smallest deviation, where a fit depends on it.
    pub limits: Option<[f64; 2]>,
}

impl Dimension {
    pub fn new(symbol: &'static str, name: &'static str, value: f64) -> Dimension {
        Dimension {
            symbol,
            name,
            value,
            unit: "",
            limits: None,
        }
    }

    /// A value that is no length: a rate, a number of teeth.
    pub fn other(
        symbol: &'static str,
        name: &'static str,
        value: f64,
        unit: &'static str,
    ) -> Dimension {
        Dimension {
            unit,
            ..Dimension::new(symbol, name, value)
        }
    }

    /// The unit the value is in.
    pub fn unit_text(&self) -> &'static str {
        match self.unit {
            "" => "mm",
            "-" => "",
            unit => unit,
        }
    }

    /// With the limits of a tolerance class ("m6").
    pub fn toleranced(self, class: &str) -> Dimension {
        let limits = iso286::deviations(class, self.value).ok();
        Dimension {
            limits: limits.map(|(up, low)| [up, low]),
            ..self
        }
    }

    /// With deviations of its own.
    pub fn within(self, up: f64, low: f64) -> Dimension {
        Dimension {
            limits: Some([up, low]),
            ..self
        }
    }
}

/// The holes for a thread and its tightening.
#[derive(Clone, Debug, PartialEq)]
pub struct ThreadData {
    pub size: ThreadSize,
    /// Through holes: fine, medium, coarse.
    pub clearance: Option<[f64; 3]>,
    /// The medium and coarse ones are still to be checked.
    pub clearance_to_check: bool,
    pub tap_drill: f64,
    /// mm².
    pub stress_area: f64,
}

/// A part that goes with this one.
#[derive(Clone, Debug, PartialEq)]
pub enum Matching {
    Washer(Choice),
    Nut(Choice),
}

/// How the part sits: its axis is Z and it presses on, or starts at, z = 0.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Seat {
    /// The diameter of the shaft or hole the part belongs to.
    pub diameter: f64,
    /// It goes with diameters up to this one (a key), usually the same.
    pub up_to: f64,
    /// It goes around a shaft, not into a hole.
    pub around: bool,
}

impl Seat {
    /// Around a shaft.
    pub fn on(diameter: f64) -> Seat {
        Seat {
            diameter,
            up_to: diameter,
            around: true,
        }
    }

    /// Into a hole.
    pub fn into(diameter: f64) -> Seat {
        Seat {
            around: false,
            ..Seat::on(diameter)
        }
    }
}

/// What its place says about the part's length or thickness.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Reach {
    /// Nothing by itself: a screw's length depends on its nut.
    #[default]
    Free,
    /// It fills the gap between two parts and is as long as that.
    Gap,
    /// At this length it holds sheets of this thickness together, mm.
    Grip([f64; 2]),
    /// It is in one hole and no longer than that is deep.
    Hole,
    /// The free value of this key is the thickness of the panel it is in.
    Panel(&'static str),
}

/// A groove or keyway the part needs in its neighbours.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Groove {
    /// Turned: diameter of its floor, width, distance to the shaft's end.
    Round { floor: f64, width: f64, to_end: f64 },
    /// Milled: width, depth in the shaft, depth in the hub.
    Keyway { width: f64, shaft: f64, hub: f64 },
}

/// Forces a part carries.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Rating {
    pub name: &'static str,
    /// N.
    pub force: f64,
    /// Computed from the drawn part, not published by a maker.
    pub estimated: bool,
}

/// The row of balls or rollers in a bearing, by proportions common to its
/// kind: makers do not publish them.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct RollingRow {
    /// Diameter of a ball or roller and of the circle of their middles, mm.
    pub element: f64,
    pub circle: f64,
    pub count: usize,
    /// Contact angle, radians.
    pub angle: f64,
    /// Of rollers, how long they are.
    pub length: Option<f64>,
}

/// Everything known about a chosen part but its solid.
#[derive(Clone, Debug, PartialEq)]
pub struct Data {
    /// As written on an order.
    pub designation: String,
    pub dimensions: Vec<Dimension>,
    pub material: Material,
    pub class: Option<PropertyClass>,
    pub thread: Option<ThreadData>,
    pub tightening: Option<Tightening>,
    pub seat: Seat,
    /// The hole to make for it, mm, where that follows neither from its
    /// thread nor from its seat.
    pub hole: Option<f64>,
    pub reach: Reach,
    pub grooves: Vec<Groove>,
    pub ratings: Vec<Rating>,
    pub matching: Vec<Matching>,
    /// What a user has to know about it, in words.
    pub notes: Vec<&'static str>,
}

impl Data {
    pub fn new(designation: String, material: Material, seat: Seat) -> Data {
        Data {
            designation,
            dimensions: Vec::new(),
            material,
            class: None,
            thread: None,
            tightening: None,
            seat,
            hole: None,
            reach: Reach::Free,
            grooves: Vec::new(),
            ratings: Vec::new(),
            matching: Vec::new(),
            notes: Vec::new(),
        }
    }

    /// The hole a part is made to fit with: its own, the medium clearance
    /// hole of its thread, else the diameter it sits in. `None`: it goes
    /// around a shaft.
    pub fn hole_to_make(&self) -> Option<f64> {
        let clearance = self.thread.as_ref().and_then(|t| t.clearance);
        let sits_in = (!self.seat.around).then_some(self.seat.diameter);
        self.hole.or(clearance.map(|c| c[1])).or(sits_in)
    }

    pub fn dimension(&self, symbol: &str) -> Option<f64> {
        let found = self.dimensions.iter().find(|d| d.symbol == symbol);
        found.map(|d| d.value)
    }
}

/// Where a thread runs on the solid, along the axis Z.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct ThreadRun {
    pub size: ThreadSize,
    /// In a hole, not on a shank.
    pub internal: bool,
    /// From the end the mate enters to the last full turn.
    pub from: f64,
    pub to: f64,
}

impl ThreadRun {
    pub fn length(&self) -> f64 {
        (self.to - self.from).abs()
    }
}

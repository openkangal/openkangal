// SPDX-License-Identifier: AGPL-3.0-or-later
//! Volutes (scrolls): the room around a radial wheel or its diffuser that
//! collects the flow and leads it into one pipe (docs/design/volute.md).
//!
//! Lengths in mm, angles in rad. The axis is Z; the slit the flow comes from
//! lies between `floor` and `floor + width`, as that of a wheel of
//! [`crate::spec`] with its back on z = 0. The tongue stands at the angle 0,
//! and the outlet runs off there along the tangent.

mod casing;
mod scroll;
pub mod section;
mod shell;
mod spout;
#[cfg(test)]
mod tests;

use crate::spec::{WheelKind, WheelSpec};
use crate::wheel::WheelError;
use glam::DVec2;
use kangal_kernel::brep::Solid;
use scroll::Scroll;
use section::{Form, Frame, Section};
use serde::{Deserialize, Serialize};
use shell::Place;
use spout::Spout;
use std::f64::consts::{FRAC_PI_2, PI, TAU};
use std::sync::Arc;

/// How the area grows with the angle.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Growth {
    /// The swirl of the flow falls with the radius (constant angular
    /// momentum).
    #[default]
    Swirl,
    /// The same mean speed in every section.
    MeanSpeed,
}

#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Hash, Serialize, Deserialize)]
pub enum Shape {
    #[default]
    Round,
    Trapezium,
    /// All the room lies on one side of the slit.
    OneSided,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct VoluteSpec {
    /// Diameter where the flow enters.
    pub inlet: f64,
    /// Width of the slit and the height of its back wall.
    pub width: f64,
    pub floor: f64,
    /// Angle of the entering flow from the radial direction.
    pub flow_angle: f64,
    /// The flow turns clockwise seen from the front.
    pub clockwise: bool,
    /// Diameter where the slit opens into the room, over the inlet's.
    pub base: f64,
    pub growth: Growth,
    /// Mean speed in the sections over the swirl at the inlet, for
    /// [`Growth::MeanSpeed`].
    pub speed: f64,
    pub shape: Shape,
    /// Angle of the sides of a trapezium from the radial direction.
    pub flank: f64,
    /// The room of a one-sided volute lies at the back.
    pub to_back: bool,
    /// Thickness of the tongue at its edge.
    pub tongue: f64,
    /// The outlet: its inner diameter and its length from the tongue on.
    pub outlet: f64,
    pub outlet_length: f64,
}

impl Default for VoluteSpec {
    /// The volute of the compressor wheel of [`WheelSpec::preset`].
    fn default() -> VoluteSpec {
        VoluteSpec {
            inlet: 100.0,
            width: 5.0,
            floor: 2.5,
            flow_angle: 65f64.to_radians(),
            clockwise: false,
            base: 1.08,
            growth: Growth::Swirl,
            speed: 0.85,
            shape: Shape::Round,
            flank: 25f64.to_radians(),
            to_back: false,
            tongue: 2.0,
            outlet: 34.0,
            outlet_length: 80.0,
        }
    }
}

/// What a volute comes to.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Sizes {
    /// Area of the section that leads into the outlet, mm², the slit left
    /// out.
    pub throat: f64,
    /// Area of the outlet over it.
    pub widening: f64,
    /// Half the angle of a straight cone between the two, rad.
    pub cone: f64,
    /// Largest distance from the axis inside, mm.
    pub outside: f64,
}

/// A solid with a number for each of its faces that stays when the sizes
/// change. The numbers are listed at [`face`].
#[derive(Clone, Debug)]
pub struct Shaped {
    pub solid: Solid,
    pub faces: Vec<u32>,
}

/// The numbers of the faces. Those that go round are four, one a quarter.
pub mod face {
    /// The cylinder the flow enters through.
    pub const INLET: u32 = 1;
    pub const BACK: u32 = 11;
    pub const FRONT: u32 = 21;
    /// The flanks at the back and at the front.
    pub const FLANKS: [u32; 2] = [31, 41];
    pub const BELT: u32 = 51;
    /// The edge of the tongue; without an outlet, the end of the room.
    pub const TONGUE: u32 = 60;
    /// The outlet: flank, belt, flank, the side of the tongue; then its end.
    pub const SPOUT: u32 = 71;
    pub const OUTLET: u32 = 80;
    /// The start of a spout that is a body of its own.
    pub const SPOUT_START: u32 = 81;
    /// Added for the faces of a wall's outside, and once more for those of
    /// its outlet.
    pub const OUTER: u32 = 100;
    /// Added for every further piece a face was cut into.
    pub const PIECE: u32 = 1000;
}

fn range(name: &'static str, value: f64, least: f64, most: f64) -> Result<(), WheelError> {
    match value.is_finite() && (least..=most).contains(&value) {
        true => Ok(()),
        false => Err(WheelError::BadValue(name)),
    }
}

impl VoluteSpec {
    fn check(&self) -> Result<(), WheelError> {
        range("inlet", self.inlet, 1.0, 1e5)?;
        range("slit", self.width, 0.01, 0.5 * self.inlet)?;
        range("slit", self.floor, -1e5, 1e5)?;
        range("flow_angle", self.flow_angle, 0.1, 1.5)?;
        range("base", self.base, 1.005, 2.0)?;
        range("mean_speed", self.speed, 0.1, 2.0)?;
        range("flank", self.flank, 0.0, 1.2)?;
        range("tongue", self.tongue, 1e-3, self.inlet)?;
        range("outlet", self.outlet, 0.1, 1e5)?;
        range("outlet", self.outlet_length, 0.1, 1e5)
    }

    /// Takes over where the flow of `wheel` ends: place, width, sense of
    /// rotation, and behind vanes the angle they give it. A wheel is left a
    /// gap; its flow angle is known from its sizing only.
    pub fn follow(&mut self, wheel: &WheelSpec) -> Result<(), WheelError> {
        self.inlet = match wheel.kind {
            WheelKind::Diffuser => wheel.back_hub,
            WheelKind::RadialCompressor | WheelKind::Pump => {
                wheel.back_tip + 2.0 * wheel.clearance.max(0.005 * wheel.back_tip)
            }
            _ => return Err(WheelError::BadValue("wheel")),
        };
        self.width = wheel.width;
        self.floor = wheel.disc;
        self.clockwise = wheel.clockwise;
        if wheel.kind == WheelKind::Diffuser {
            // The swirl falls with the radius behind the vanes as the flow
            // through the plates does: the angle stays.
            self.flow_angle = wheel.back_angles[1];
        }
        Ok(())
    }

    /// Everything the inlet does not give, grown to suit it: the outlet a
    /// third larger than the last section, and long enough that it widens by
    /// less than 4 degrees on either side.
    pub fn suit(&mut self) -> Result<(), WheelError> {
        self.tongue = (0.02 * self.inlet).max(0.4);
        (self.outlet, self.outlet_length) = (self.inlet, self.inlet);
        let throat = self.sizes()?.throat;
        let round = 2.0 * (throat / PI).sqrt();
        self.outlet = 1.15 * round;
        self.outlet_length = (1.5 * round).max(0.6 * self.inlet);
        Ok(())
    }

    fn frame(&self) -> Frame {
        Frame {
            base: 0.5 * self.inlet * self.base,
            walls: [self.floor, self.floor + self.width],
            form: match self.shape {
                Shape::Round => Form::Round,
                Shape::Trapezium => Form::Trapezium { flank: self.flank },
                Shape::OneSided => Form::OneSided,
            },
        }
    }

    /// What counts of a section: it grows evenly with the angle.
    fn measure(&self, s: &Section) -> f64 {
        match self.growth {
            Growth::Swirl => s.by_swirl(),
            Growth::MeanSpeed => s.area(),
        }
    }

    /// How much of it one radian adds. The flow through the slit is
    /// `inlet radius * width * radial speed` a radian, and the swirl there
    /// is `tan(flow angle)` times the radial speed.
    fn growing(&self) -> f64 {
        let swirl = self.width / self.flow_angle.tan();
        match self.growth {
            Growth::Swirl => swirl,
            Growth::MeanSpeed => 0.5 * self.inlet * swirl / self.speed,
        }
    }

    /// The size of the room at `angle` from the tongue.
    fn size_at(&self, frame: &Frame, angle: f64) -> Result<f64, WheelError> {
        let first = self.measure(&frame.section(frame.smallest()));
        frame
            .size_for(first + self.growing() * angle, |s| self.measure(s))
            .ok_or(WheelError::BadValue("flow_angle"))
    }

    /// The room at `angle` from the tongue, 0 to a whole turn.
    pub fn section(&self, angle: f64) -> Result<Section, WheelError> {
        self.check()?;
        let frame = self.frame();
        Ok(frame.section(self.size_at(&frame, angle)?))
    }

    pub fn sizes(&self) -> Result<Sizes, WheelError> {
        let last = self.section(TAU)?;
        let throat = last.area();
        let radius = |area: f64| (area / PI).sqrt();
        Ok(Sizes {
            throat,
            widening: PI * 0.25 * self.outlet * self.outlet / throat,
            cone: ((0.5 * self.outlet - radius(throat)) / self.outlet_length).atan(),
            outside: last.outside(),
        })
    }

    /// The tongue: the size of the room whose outer wall stands one
    /// thickness outside the first one.
    fn tongue_size(&self, frame: &Frame, last: f64) -> Result<f64, WheelError> {
        let first = frame.section(frame.smallest()).outside();
        let size = frame
            .size_for(first + self.tongue, Section::outside)
            .ok_or(WheelError::BadValue("tongue"))?;
        if size > 0.4 * last + 0.6 * frame.smallest() {
            return Err(WheelError::BadValue("tongue"));
        }
        Ok(size)
    }

    /// The outlet, straight on from the last section if it can: it stands
    /// farther out as far as the metal between it and the beginning of the
    /// room would get thinner than half the tongue.
    fn spout(&self, frame: &Frame, on: f64) -> Result<Spout, WheelError> {
        let last = self.size_at(frame, TAU)?;
        let near = frame.section(self.tongue_size(frame, last)?).outside();
        let eye = frame.section(last).eye();
        let mut far = eye.x - 0.5 * self.outlet;
        for k in 1..=60 {
            let angle = FRAC_PI_2 * f64::from(k) / 60.0;
            let wall = frame.section(self.size_at(frame, angle)?).outside();
            let along = wall * angle.sin() / self.outlet_length;
            if along <= 1.0 {
                let least = wall * angle.cos() + 0.5 * self.tongue;
                far = far.max(near + (least - near) / along);
            }
        }
        Ok(Spout {
            eye,
            center: DVec2::new(far + 0.5 * self.outlet, eye.y),
            radius: 0.5 * self.outlet,
            length: self.outlet_length,
            on,
        })
    }

    fn place(&self) -> Place {
        Place {
            sense: if self.clockwise { -1.0 } else { 1.0 },
            turned_over: (self.shape == Shape::OneSided && self.to_back)
                .then_some(2.0 * self.floor + self.width),
        }
    }

    /// The fluid, reaching `inwards` past the inlet and `on` past the outlet.
    fn fluid(&self, inwards: f64, on: f64) -> Result<Shaped, WheelError> {
        self.check()?;
        let frame = self.frame();
        let last = self.size_at(&frame, TAU)?;
        let tongue = self.tongue_size(&frame, last)?;
        let inner = 0.5 * self.inlet - inwards;
        if inner <= 0.0 {
            return Err(WheelError::BadValue("inlet"));
        }
        Scroll {
            frame: &frame,
            place: self.place(),
            inner,
            size: &|angle| self.size_at(&frame, angle),
        }
        .solid(Some((tongue, self.spout(&frame, on)?)))
    }
}

fn kept(
    name: &'static str,
    values: &dyn std::fmt::Debug,
    make: impl FnOnce() -> Result<Shaped, WheelError>,
) -> Result<Arc<Shaped>, WheelError> {
    kangal_kernel::recent::run(name, &[], values, || make().map(Arc::new))
}

/// The room of the fluid. The last ones are kept.
pub fn fluid(spec: &VoluteSpec) -> Result<Arc<Shaped>, WheelError> {
    kept("volute_fluid", spec, || spec.fluid(0.0, 0.0))
}

/// The housing, its wall `wall` thick, open at the inlet and at the outlet.
pub fn housing(spec: &VoluteSpec, wall: f64) -> Result<Arc<Shaped>, WheelError> {
    kept("volute_housing", &(spec, wall), || {
        casing::housing(spec, wall)
    })
}

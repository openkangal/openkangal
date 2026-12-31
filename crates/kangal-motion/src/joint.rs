// SPDX-License-Identifier: AGPL-3.0-or-later
//! The joints between two bodies and what they hold.

use crate::equation::{Measure, On};
use crate::friction::Friction;
use crate::play::Play;
use crate::MotionError;
use glam::DVec3;

/// What a joint lets its bodies do.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum JointKind {
    /// They turn about the axis.
    Revolute,
    /// They slide along the axis.
    Prismatic,
    /// Both.
    Cylindrical,
    /// They move as one.
    Rigid,
    /// They turn about the point.
    Spherical,
    /// They slide across the axis and turn about it.
    Planar,
    /// They turn about the axis of the first and the direction across of the
    /// second body, which stay square to each other.
    Universal,
    /// They turn about the axis and move along it by `pitch` a turn.
    Screw { pitch: f64 },
}

/// The two motions a joint may have a value for.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Along {
    /// The angle of the second body about the axis, right-handed.
    Turn,
    /// Its way along the axis.
    Slide,
}

/// A joint, told in the position of the model, where it must hold.
#[derive(Clone, Debug)]
pub struct Joint {
    pub name: String,
    pub kind: JointKind,
    /// Values are of the second body relative to the first.
    pub bodies: [usize; 2],
    pub at: DVec3,
    pub axis: DVec3,
    /// A direction across the axis; for [`JointKind::Universal`] the second
    /// axis. Forces and moments are told along it, square to both, and along
    /// the axis. Left as it is when it is zero: any direction then.
    pub across: DVec3,
    /// The angle and the way in the position of the model.
    pub values: [f64; 2],
    pub friction: Option<Friction>,
    /// The pin is smaller than its hole. Then the joint holds what is left:
    /// the wall pushes, with a friction of its own.
    pub play: Option<Play>,
}

impl Joint {
    pub fn new(
        name: impl Into<String>,
        kind: JointKind,
        bodies: [usize; 2],
        at: DVec3,
        axis: DVec3,
    ) -> Joint {
        Joint {
            name: name.into(),
            kind,
            bodies,
            at,
            axis,
            across: DVec3::ZERO,
            values: [0.0; 2],
            friction: None,
            play: None,
        }
    }

    /// Has it a value for this motion?
    pub fn has(&self, along: Along) -> bool {
        match self.kind {
            JointKind::Revolute => along == Along::Turn,
            JointKind::Prismatic => along == Along::Slide,
            JointKind::Cylindrical | JointKind::Screw { .. } => true,
            _ => false,
        }
    }

    /// The directions its forces are told in, in the position of the model.
    pub(crate) fn frame(&self) -> Result<[DVec3; 3], MotionError> {
        let bad = || MotionError::BadValue(format!("the axis of {}", self.name));
        let z = self.axis.try_normalize().ok_or_else(bad)?;
        let flat = self.across - z * self.across.dot(z);
        let x = match flat.try_normalize() {
            Some(x) if flat.length() > 1e-6 * self.across.length() => x,
            _ if self.across == DVec3::ZERO && self.kind != JointKind::Universal => {
                z.any_orthonormal_vector()
            }
            _ => return Err(bad()),
        };
        Ok([x, z.cross(x), z])
    }
}

/// The ratio of two motions: `first + ratio * second` stays the same. A gear,
/// a rack or a cable. It passes a pure turning moment or a pull along the
/// axis; what the teeth push on the bearings across comes with [`crate::Teeth`].
#[derive(Clone, Debug)]
pub struct Coupling {
    pub name: String,
    pub first: (usize, Along),
    pub second: (usize, Along),
    pub ratio: f64,
}

/// A joint as the equations take it.
#[derive(Clone, Debug)]
pub(crate) struct Fitted {
    pub bodies: [usize; 2],
    /// Its point in each body, seen from the centre of mass.
    pub points: [DVec3; 2],
    /// Its directions, in the first body.
    pub frame: [DVec3; 3],
    /// The first direction, in the second body.
    pub across: DVec3,
    /// Which of the counted angles is its own.
    pub counter: usize,
}

impl Fitted {
    pub fn turn(&self) -> Measure {
        Measure::Turn {
            bodies: self.bodies,
            axis: self.frame[2],
            zero: [self.frame[0], self.across],
            counter: self.counter,
        }
    }

    fn along(&self, i: usize) -> Measure {
        let on = |k: usize| On {
            body: self.bodies[k],
            point: self.points[k],
        };
        Measure::Along {
            from: on(0),
            to: on(1),
            axis: self.frame[i],
        }
    }

    pub fn slide(&self) -> Measure {
        self.along(2)
    }

    pub fn measure(&self, along: Along) -> Measure {
        match along {
            Along::Turn => self.turn(),
            Along::Slide => self.slide(),
        }
    }

    /// What a joint of `kind` keeps at 0, each a sum of measures. In the
    /// position of the model the bodies are turned alike, so directions are
    /// the same in both.
    /// With `play` the pin is not held in the middle of its hole.
    pub fn held(&self, kind: JointKind, play: bool) -> Vec<Vec<(f64, Measure)>> {
        let [x, y, z] = self.frame;
        let square = |a: DVec3, b: DVec3| Measure::Square {
            bodies: self.bodies,
            directions: [a, b],
        };
        let point = [self.along(0), self.along(1), self.along(2)];
        let level = [square(x, z), square(y, z)];
        let all = match kind {
            JointKind::Revolute if play => [&point[2..], &level[..]].concat(),
            JointKind::Cylindrical if play => level.to_vec(),
            JointKind::Spherical if play => Vec::new(),
            JointKind::Revolute => [&point[..], &level[..]].concat(),
            JointKind::Prismatic => [&point[..2], &level[..], &[square(x, y)]].concat(),
            JointKind::Cylindrical | JointKind::Screw { .. } => [&point[..2], &level[..]].concat(),
            JointKind::Rigid => [&point[..], &level[..], &[square(x, y)]].concat(),
            JointKind::Spherical => point.to_vec(),
            JointKind::Planar => [&point[2..], &level[..]].concat(),
            JointKind::Universal => [&point[..], &[square(z, x)]].concat(),
        };
        let mut out: Vec<Vec<(f64, Measure)>> = all.into_iter().map(|m| vec![(1.0, m)]).collect();
        if let JointKind::Screw { pitch } = kind {
            let a_radian = pitch / std::f64::consts::TAU;
            out.push(vec![(1.0, self.slide()), (-a_radian, self.turn())]);
        }
        out
    }
}

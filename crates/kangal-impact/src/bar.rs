// SPDX-License-Identifier: AGPL-3.0-or-later
//! A long thin body as the line through its sections. Design:
//! `docs/design/walls-in-a-blow.md`, "Bars and ropes".

use crate::study::NodeRef;
use crate::vec3::{cross, length, sub, V3};
use crate::wall::metal_of;
use crate::ImpactError;
use kangal_fe::nonlinear::Law;
use kangal_sheet::Metal;

/// What the section of a bar is, in its two principal axes from its middle.
#[derive(Clone, Debug, PartialEq)]
pub struct BarSection {
    /// It in small parts: where each is along both axes, and its area.
    pub parts: Vec<[f64; 3]>,
    /// The area that carries a force along each axis.
    pub shear: [f64; 2],
    /// The torque is the shear modulus times this and the twist by length.
    pub twist: f64,
    /// The largest shear stress of a torque is the torque over this.
    pub twist_modulus: f64,
    /// For what it touches it is as round as this.
    pub radius: f64,
}

/// A bar, or a rope, which only pulls.
#[derive(Clone, Debug)]
pub struct Bar {
    pub name: String,
    /// Its line in straight pieces.
    pub points: Vec<V3>,
    /// The first principal axis of the section in each piece.
    pub up: Vec<V3>,
    pub section: BarSection,
    /// Elastic, or metal that yields by a curve.
    pub law: Law,
    pub density: f64,
    /// It takes neither pressure nor bending.
    pub rope: bool,
    /// Points that cannot turn about an axis. Their places are held as those of
    /// other bodies.
    pub still: Vec<(u32, V3)>,
    pub velocity: V3,
    /// The speed and the turning each point has beside that at the start; empty:
    /// none.
    pub started: Vec<[V3; 2]>,
}

/// Two points of bars that are one stiff piece: a corner of a frame. A point of a
/// rope only goes along.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Meet {
    pub node: NodeRef,
    /// The one that leads; it does not follow another point of a bar itself.
    pub with: NodeRef,
}

impl Bar {
    /// At rest.
    pub fn new(
        name: &str,
        (points, up): (Vec<V3>, V3),
        section: BarSection,
        law: Law,
        density: f64,
    ) -> Bar {
        Bar {
            name: name.into(),
            up: vec![up; points.len().saturating_sub(1)],
            points,
            section,
            law,
            density,
            rope: false,
            still: Vec::new(),
            velocity: [0.0; 3],
            started: Vec::new(),
        }
    }

    pub(crate) fn check(&self) -> Result<(), ImpactError> {
        let refuse = |what| Err(ImpactError::Input(what));
        let positive = |v: f64| v > 0.0 && v.is_finite();
        let finite = |v: &V3| v.iter().all(|x| x.is_finite());
        if self.points.len() < 2 || !self.points.iter().all(finite) {
            return refuse("a bar needs two points at least");
        }
        if self.up.len() + 1 != self.points.len() {
            return refuse("a bar needs the direction of its section for every piece");
        }
        for (ends, up) in self.points.windows(2).zip(&self.up) {
            let along = sub(ends[1], ends[0]);
            let aside = length(cross(along, *up));
            if !(aside > 1e-6 * length(along) * length(*up) && aside.is_finite()) {
                return refuse("a piece of a bar has no length, or its section lies along it");
            }
        }
        let own = &self.section;
        let sound = !own.parts.is_empty()
            && (own.parts.iter()).all(|p| positive(p[2]) && p[0].is_finite() && p[1].is_finite());
        let stiff = positive(own.shear[0])
            && positive(own.shear[1])
            && positive(own.twist)
            && positive(own.twist_modulus);
        if !sound || !positive(own.radius) || !(self.rope || stiff) {
            return refuse("the section of a bar is not usable");
        }
        if !positive(self.density) {
            return refuse("every bar needs a density above zero");
        }
        let there = |s: &(u32, V3)| (s.0 as usize) < self.points.len() && length(s.1) > 0.0;
        if !self.still.iter().all(there) {
            return refuse("a point of a bar that cannot turn is not there or has no axis");
        }
        let starts = self.started.iter().flatten().all(finite);
        if !(self.started.is_empty() || self.started.len() == self.points.len()) || !starts {
            return refuse(
                "a bar that starts with a speed at each point needs one for every point",
            );
        }
        Ok(())
    }

    /// See [`crate::Wall::metal`].
    pub(crate) fn metal(&self) -> Result<(Metal, Option<f64>), ImpactError> {
        metal_of(&self.law, self.density)
    }
}

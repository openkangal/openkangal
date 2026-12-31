// SPDX-License-Identifier: AGPL-3.0-or-later
//! A mechanism as it is given: bodies, joints and what acts on them, all told
//! in one position in one frame.

use crate::bending::Bending;
use crate::force::{JointSpring, Push, Spring, Stop};
use crate::{Along, Belt, Cam, Contact, Coupling, Flanks, Joint, JointKind};
use crate::{Law, MotionError, OnCam, Play, Teeth};
use glam::{DMat3, DVec3};
use std::fmt;
use std::sync::Arc;

/// A part.
#[derive(Clone, Debug)]
pub struct Body {
    pub name: String,
    pub mass: f64,
    /// The centre of mass.
    pub centre: DVec3,
    /// About the centre of mass; the products of inertia are negative sums.
    pub inertia: DMat3,
    /// It stands still.
    pub fixed: bool,
    /// How it moves at the start, before the joints have their say.
    pub speed: DVec3,
    pub turning: DVec3,
    /// How it bends; none: it does not. Then `inertia` is that of the body
    /// unbent, and joints and loads stand on bodies that ride on it.
    pub bends: Option<Arc<Bending>>,
    /// It is a place of a body that bends, without a mass of its own: the
    /// number of that body and of its [`crate::BendNode`].
    pub rides: Option<[usize; 2]>,
}

impl Body {
    pub fn new(name: impl Into<String>, mass: f64, centre: DVec3, inertia: DMat3) -> Body {
        Body {
            name: name.into(),
            mass,
            centre,
            inertia,
            fixed: false,
            speed: DVec3::ZERO,
            turning: DVec3::ZERO,
            bends: None,
            rides: None,
        }
    }

    /// One that stands still: its mass does not count.
    pub fn ground(name: impl Into<String>) -> Body {
        Body {
            fixed: true,
            ..Body::new(name, 0.0, DVec3::ZERO, DMat3::ZERO)
        }
    }

    /// Place `node` of the bending body `on`, whose centre of mass is at
    /// `centre`.
    pub fn riding(
        name: impl Into<String>,
        [on, node]: [usize; 2],
        centre: DVec3,
        bends: &Bending,
    ) -> Body {
        let at = bends.nodes.get(node).map_or(DVec3::NAN, |n| n.at);
        Body {
            rides: Some([on, node]),
            ..Body::new(name, 0.0, centre + at, DMat3::ZERO)
        }
    }

    /// Does it move with a mass of its own?
    pub(crate) fn is_free(&self) -> bool {
        !self.fixed && self.rides.is_none()
    }
}

/// Where a driven motion is now.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Now {
    pub time: f64,
    pub value: f64,
    pub speed: f64,
}

type Of = dyn Fn(Now) -> f64 + Send + Sync;

/// A force or torque that depends on the time, the place and the speed, such
/// as that of a motor.
#[derive(Clone)]
pub struct Effort(Arc<Of>);

impl Effort {
    pub fn new(of: impl Fn(Now) -> f64 + Send + Sync + 'static) -> Effort {
        Effort(Arc::new(of))
    }

    pub fn even(value: f64) -> Effort {
        Effort::new(move |_| value)
    }

    pub fn at(&self, now: Now) -> f64 {
        (self.0)(now)
    }
}

impl fmt::Debug for Effort {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "Effort(from {})", self.at(Now::default()))
    }
}

/// How a drive drives.
#[derive(Clone, Debug)]
pub enum How {
    /// The joint has this value over time, whatever it takes.
    Follows(Law),
    /// It pushes this much, and the joint goes where it goes.
    Pushes(Effort),
}

/// What moves a joint.
#[derive(Clone, Debug)]
pub struct Drive {
    pub name: String,
    pub joint: usize,
    pub along: Along,
    pub how: How,
}

/// Where or how fast a joint starts.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct StartAt {
    pub joint: usize,
    pub along: Along,
    pub value: Option<f64>,
    pub speed: Option<f64>,
}

/// A mechanism and what acts on it.
#[derive(Clone, Debug)]
pub struct Model {
    pub bodies: Vec<Body>,
    pub joints: Vec<Joint>,
    pub couplings: Vec<Coupling>,
    pub drives: Vec<Drive>,
    pub gravity: DVec3,
    pub pushes: Vec<Push>,
    pub springs: Vec<Spring>,
    pub joint_springs: Vec<JointSpring>,
    pub stops: Vec<Stop>,
    pub contacts: Vec<Contact>,
    pub teeth: Vec<Teeth>,
    pub belts: Vec<Belt>,
    pub cams: Vec<Cam>,
    pub start: Vec<StartAt>,
    /// Speeds well below this count as standing still. Friction grows to its
    /// full size around it, so what sticks creeps by less than that.
    pub slow: f64,
}

impl Default for Model {
    fn default() -> Self {
        Model {
            bodies: Vec::new(),
            joints: Vec::new(),
            couplings: Vec::new(),
            drives: Vec::new(),
            gravity: DVec3::ZERO,
            pushes: Vec::new(),
            springs: Vec::new(),
            joint_springs: Vec::new(),
            stops: Vec::new(),
            contacts: Vec::new(),
            teeth: Vec::new(),
            belts: Vec::new(),
            cams: Vec::new(),
            start: Vec::new(),
            slow: 1.0,
        }
    }
}

fn finite(v: DVec3) -> bool {
    v.is_finite()
}

/// Is `v` a number and not below 0?
fn sound(v: f64) -> bool {
    v.is_finite() && v >= 0.0
}

impl Model {
    /// The name of what is wrong with it, if something is.
    pub(crate) fn check(&self) -> Result<(), MotionError> {
        let bad = |what: String| Err(MotionError::BadValue(what));
        if self.bodies.iter().all(|b| b.fixed) {
            return Err(MotionError::NothingMoves);
        }
        for b in &self.bodies {
            let moving = [b.centre, b.speed, b.turning];
            if !moving.into_iter().all(finite) || !b.inertia.is_finite() {
                return bad(format!("a value of {}", b.name));
            }
            if b.bends.is_some() && !b.is_free() {
                return bad(format!("a value of {}", b.name));
            }
            if let Some(ride) = b.rides {
                if !self.rides_well(b, ride) {
                    return bad(format!("the place {} rides on", b.name));
                }
                continue;
            }
            if b.fixed {
                continue;
            }
            if b.bends.as_ref().is_some_and(|k| !k.is_usable()) {
                return bad(format!("how {} bends", b.name));
            }
            // Sylvester: positive in every direction.
            let i = &b.inertia;
            let flat = i.x_axis.x * i.y_axis.y - i.x_axis.y * i.y_axis.x;
            let solid = i.x_axis.x > 0.0 && flat > 0.0 && i.determinant() > 0.0;
            if !(b.mass > 0.0 && b.mass.is_finite() && solid) {
                return Err(MotionError::NoMass(b.name.clone()));
            }
        }
        if !finite(self.gravity) {
            return bad("the weight".into());
        }
        if !(self.slow > 0.0 && self.slow.is_finite()) {
            return bad("the speed that counts as standing still".into());
        }
        // On a body that bends a joint or a load stands on one of its places.
        let body = |i: usize| self.bodies.get(i).is_some_and(|b| b.bends.is_none());
        for j in &self.joints {
            let pitch =
                !matches!(j.kind, JointKind::Screw { pitch } if !pitch.is_finite() || pitch == 0.0);
            let ends = j.bodies.iter().all(|b| body(*b)) && j.bodies[0] != j.bodies[1];
            let values = j.values.iter().all(|v| v.is_finite()) && finite(j.at);
            // The wall of a hole with play rubs in its own way.
            let play = j
                .play
                .is_none_or(|p| p.is_usable() && Play::fits(j.kind) && j.friction.is_none());
            let friction = play && j.friction.is_none_or(|f| f.is_usable());
            if !(ends && pitch && values && friction) {
                return bad(format!("a value of {}", j.name));
            }
            j.frame()?;
        }
        let has = |joint: usize, along| self.joints.get(joint).is_some_and(|j| j.has(along));
        for c in &self.couplings {
            let sound = c.ratio.is_finite() && c.ratio != 0.0;
            if !(sound && has(c.first.0, c.first.1) && has(c.second.0, c.second.1)) {
                return bad(c.name.clone());
            }
        }
        if let Some(d) = self.drives.iter().find(|d| !has(d.joint, d.along)) {
            return bad(format!("the motion {} drives", d.name));
        }
        let start = |s: &StartAt| {
            let told = s.value.into_iter().chain(s.speed);
            has(s.joint, s.along) && told.into_iter().all(f64::is_finite)
        };
        if !self.start.iter().all(start) {
            return bad("a value at the start".into());
        }
        for p in &self.pushes {
            let goes_by = p.by.is_none_or(|(j, along)| has(j, along));
            if !goes_by || !body(p.body) || ![p.at, p.force, p.moment].into_iter().all(finite) {
                return bad(p.name.clone());
            }
        }
        for s in &self.springs {
            let ends = s.bodies.iter().all(|b| body(*b)) && s.points.into_iter().all(finite);
            if !(ends && sound(s.stiffness) && sound(s.damping) && sound(s.length)) {
                return bad(s.name.clone());
            }
        }
        for s in &self.joint_springs {
            let sound = sound(s.stiffness) && sound(s.damping) && s.free_at.is_finite();
            if !(sound && has(s.joint, s.along)) {
                return bad(s.name.clone());
            }
        }
        for s in &self.stops {
            let sound = s.stiffness > 0.0 && s.stiffness.is_finite() && s.lower < s.upper;
            let bounce = (0.0..=1.0).contains(&s.bounce);
            if !(sound && bounce && has(s.joint, s.along)) {
                return bad(s.name.clone());
            }
        }
        for c in &self.contacts {
            let ends = c.bodies.iter().all(|b| body(*b)) && c.bodies[0] != c.bodies[1];
            if !(ends && c.is_usable()) {
                return bad(c.name.clone());
            }
        }
        // Wheels are not told how the places they stand on give way.
        let rides = |j: usize| {
            let own = self.joints.get(j);
            own.is_some_and(|j| j.bodies.iter().any(|b| self.bodies[*b].rides.is_some()))
        };
        let on_bent = |t: &Teeth| t.joints.iter().any(|j| rides(*j));
        if let Some(t) = self.teeth.iter().find(|t| on_bent(t) || !t.check(self)) {
            return bad(t.name.clone());
        }
        if let Some(b) = self.belts.iter().find(|b| !b.check(self)) {
            return bad(b.name.clone());
        }
        for c in &self.cams {
            let ends = c.bodies.iter().all(|b| body(*b)) && c.bodies[0] != c.bodies[1];
            if !(ends && c.is_usable()) {
                return bad(c.name.clone());
            }
        }
        Ok(())
    }

    /// Does `b` stand where its place `node` of body `on` is?
    fn rides_well(&self, b: &Body, [on, node]: [usize; 2]) -> bool {
        let under = self.bodies.get(on).filter(|u| u.is_free());
        let place = under.and_then(|u| Some(u.centre + u.bends.as_ref()?.nodes.get(node)?.at));
        place.is_some_and(|at| !b.fixed && at == b.centre)
    }

    /// Does something in it bend?
    pub(crate) fn has_bending(&self) -> bool {
        self.bodies.iter().any(|b| b.bends.is_some())
    }

    /// Does something in it go to and fro without any force? Then small
    /// motions say nothing of where it rests.
    pub(crate) fn is_loose(&self) -> bool {
        let teeth = |t: &Teeth| matches!(t.flanks, Flanks::Give { play, .. } if play > 0.0);
        !self.belts.is_empty()
            || self.teeth.iter().any(teeth)
            || self.joints.iter().any(|j| j.play.is_some())
            || self.cams.iter().any(|c| c.held != OnCam::Both)
    }

    /// How large it is: the longest way between its places, at least 1e-3.
    pub(crate) fn size(&self) -> f64 {
        let moving = self.bodies.iter().filter(|b| !b.fixed).map(|b| b.centre);
        let places = moving.chain(self.joints.iter().map(|j| j.at));
        let first = places.clone().next().unwrap_or_default();
        let (lo, hi) = places.fold((first, first), |(lo, hi), p| (lo.min(p), hi.max(p)));
        // A single body: the radius its mass turns at.
        let own = |b: &Body| (b.inertia.x_axis.x / b.mass).sqrt();
        let bodies = self.bodies.iter().filter(|b| b.is_free()).map(own);
        bodies.fold((hi - lo).length().max(1e-3), f64::max)
    }
}

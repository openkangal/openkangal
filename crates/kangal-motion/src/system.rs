// SPDX-License-Identifier: AGPL-3.0-or-later
//! The equations of a model and the forces that keep them
//! (docs/design/motion.md, "Equations").

use crate::belt::FittedBelt;
use crate::cam::{OnCam, Rim};
use crate::equation::{Equation, Measure, Owner, Slope};
use crate::joint::Fitted;
use crate::linalg::{shortest, Factor};
use crate::model::How;
use crate::riding::{Change, Reach, Weight};
use crate::state::{Place, Speed, State};
use crate::teeth::FittedTeeth;
use crate::{Along, JointKind, Model, MotionError};
use glam::{DMat3, DQuat, DVec3};
use std::sync::Arc;

/// A model with its equations.
pub(crate) struct System<'m> {
    pub model: &'m Model,
    /// The centres of mass in the position of the model.
    pub centres: Vec<DVec3>,
    pub fitted: Vec<Fitted>,
    pub teeth: Vec<FittedTeeth>,
    pub belts: Vec<FittedBelt>,
    pub rims: Vec<Arc<Rim>>,
    /// Of the joints, the couplings, the cams, then the drives that are followed.
    pub equations: Vec<Equation>,
    /// So many of them are not of drives.
    pub lasting: usize,
    /// The length that angles are compared with.
    pub size: f64,
    /// The inverse of the mass and of the inertia of each body; 0 for one
    /// that stands still or rides on another.
    pub inverse: Vec<(f64, DMat3)>,
    /// The place of the first shape of each body in the row of all.
    pub first: Vec<usize>,
}

impl<'m> System<'m> {
    pub fn new(model: &'m Model) -> Result<System<'m>, MotionError> {
        model.check()?;
        let centres: Vec<DVec3> = model.bodies.iter().map(|b| b.centre).collect();
        let mut fitted = Vec::new();
        let mut equations = Vec::new();
        for (i, j) in model.joints.iter().enumerate() {
            let frame = j.frame()?;
            let f = Fitted {
                bodies: j.bodies,
                points: j.bodies.map(|b| j.at - centres[b]),
                frame,
                across: frame[0],
                counter: i,
            };
            let held = f.held(j.kind, j.play.is_some()).into_iter();
            equations.extend(held.map(|terms| Equation {
                owner: Owner::Joint(i),
                terms,
            }));
            fitted.push(f);
        }
        for (i, c) in model.couplings.iter().enumerate() {
            let measure = |(j, along): (usize, Along)| fitted[j].measure(along);
            equations.push(Equation {
                owner: Owner::Coupling(i),
                terms: vec![(1.0, measure(c.first)), (c.ratio, measure(c.second))],
            });
        }
        let mut rims = Vec::new();
        for (i, c) in model.cams.iter().enumerate() {
            let rim = Arc::new(c.rim(&centres)?);
            if c.held == OnCam::Both {
                equations.push(Equation {
                    owner: Owner::Cam(i),
                    terms: vec![(1.0, Measure::Rim(rim.clone()))],
                });
            }
            rims.push(rim);
        }
        let lasting = equations.len();
        for (i, d) in model.drives.iter().enumerate() {
            if matches!(d.how, How::Follows(_)) {
                equations.push(Equation {
                    owner: Owner::Drive(i),
                    terms: vec![(1.0, fitted[d.joint].measure(d.along))],
                });
            }
        }
        let inverse = |b: &crate::Body| match b.is_free() {
            false => (0.0, DMat3::ZERO),
            true => (1.0 / b.mass, b.inertia.inverse()),
        };
        let mut shapes = 0;
        let first = model.bodies.iter().map(|b| {
            let own = shapes;
            shapes += b.bends.as_ref().map_or(0, |k| k.count());
            own
        });
        let first = first.collect();
        let inverse = model.bodies.iter().map(inverse).collect();
        let mut out = System {
            model,
            centres,
            fitted,
            teeth: Vec::new(),
            belts: Vec::new(),
            rims,
            equations,
            lasting,
            size: model.size(),
            inverse,
            first,
        };
        for t in &model.teeth {
            let own = t.fit(model)?;
            out.teeth.push(own);
        }
        let mut spans = 0;
        for b in &model.belts {
            let own = b.fit(&out, spans)?;
            spans += b.wheels.len();
            out.belts.push(own);
        }
        Ok(out)
    }

    /// The position of the model, with the speeds the bodies are given.
    /// Nothing is bent.
    pub fn as_told(&self) -> State {
        let bodies = &self.model.bodies;
        let place = |at: &DVec3| Place {
            at: *at,
            turn: DQuat::IDENTITY,
        };
        let speed = |b: &crate::Body| match b.fixed {
            true => Speed::default(),
            false => Speed {
                along: b.speed,
                turning: b.turning,
            },
        };
        let m = self.model;
        let meetings = m.stops.len() + m.contacts.len() + m.teeth.len() + m.joints.len();
        let shapes = self.shapes();
        let mut out = State {
            places: self.centres.iter().map(place).collect(),
            speeds: bodies.iter().map(speed).collect(),
            turned: vec![0.0; self.fitted.len()],
            met: vec![0.0; meetings + m.cams.len()],
            ropes: Vec::new(),
            bent: vec![0.0; shapes],
            bending: vec![0.0; shapes],
            stiff: true,
        };
        self.carry(&mut out);
        out
    }

    /// The unstretched lengths in the spans of all belts where the motion
    /// starts.
    pub fn ropes(&self, s: &State) -> Vec<f64> {
        let all = self.model.belts.iter().zip(&self.belts);
        all.flat_map(|(b, f)| b.lengths(f, self, s)).collect()
    }

    /// What a value of joint `j` is when its measure is 0.
    pub fn zero(&self, j: usize, along: Along) -> f64 {
        let [turn, slide] = self.model.joints[j].values;
        match along {
            Along::Turn => turn,
            Along::Slide => slide,
        }
    }

    /// The value and the speed of a joint, as its values are told.
    pub fn now(&self, s: &State, j: usize, along: Along) -> [f64; 2] {
        let m = self.fitted[j].measure(along);
        [m.value(s) + self.zero(j, along), m.rate(s)]
    }

    /// What equation `e` follows at `t`: value, speed and acceleration.
    pub fn wanted(&self, e: &Equation, t: f64) -> [f64; 3] {
        let Owner::Drive(i) = e.owner else {
            return [0.0; 3];
        };
        let d = &self.model.drives[i];
        match &d.how {
            How::Follows(law) => {
                let [v, s, a] = law.at(t);
                [v - self.zero(d.joint, d.along), s, a]
            }
            How::Pushes(_) => [0.0; 3],
        }
    }

    /// The largest of the values `b` of `equations`, lengths as a part of the
    /// size.
    pub fn largest(&self, equations: &[Equation], b: &[f64]) -> f64 {
        let size = |e: &Equation| if e.is_length() { self.size } else { 1.0 };
        let all = equations.iter().zip(b).map(|(e, b)| b.abs() / size(e));
        all.fold(0.0, kangal_field::larger)
    }

    /// Counts the turns of the joints from where they are.
    pub fn count_turns(&self, s: &mut State) {
        let turns = |k: JointKind| {
            matches!(
                k,
                JointKind::Revolute | JointKind::Cylindrical | JointKind::Screw { .. }
            )
        };
        for (f, j) in self.fitted.iter().zip(&self.model.joints) {
            if turns(j.kind) {
                s.turned[f.counter] = f.turn().value(s);
            }
        }
    }

    /// The degrees of freedom of the bodies without any joint, bending left
    /// out.
    pub fn motions(&self) -> usize {
        6 * self.model.bodies.iter().filter(|b| b.is_free()).count()
    }

    /// How `equations` hold the bodies where they are.
    pub fn hold(&self, s: &State, equations: &[Equation]) -> Held {
        let slopes: Vec<Vec<Slope>> = equations.iter().map(|e| e.slopes(&s.places)).collect();
        let weights = self.weights(s);
        let reach: Vec<Reach> = slopes.iter().map(|row| self.reach(s, row)).collect();
        // What each equation does to the bodies it is about.
        let moved = reach.iter().map(|r| self.moved_by(s, &weights, r));
        let moved: Vec<Reach> = moved.collect();
        let n = slopes.len();
        let mut a = vec![0.0; n * n];
        for (i, row) in reach.iter().enumerate() {
            for (j, other) in moved.iter().enumerate().take(i + 1) {
                let sum = row.times(other);
                a[i * n + j] = sum;
                a[j * n + i] = sum;
            }
        }
        // Lengths and angles become alike.
        let one = |d: f64| if d > 0.0 { d.sqrt() } else { 1.0 };
        let scale: Vec<f64> = (0..n).map(|i| one(a[i * n + i])).collect();
        for (k, v) in a.iter_mut().enumerate() {
            *v /= scale[k / n] * scale[k % n];
        }
        let factor = Factor::new(a, n);
        Held {
            nothing: factor.nothing(),
            factor,
            slopes,
            moved,
            scale,
            weights,
            bodies: s.places.len(),
            shapes: self.shapes(),
        }
    }
}

/// An equation is part of a combination when its part in it is larger.
const REPEATED: f64 = 1e-6;

/// Equations at one position, ready to be solved for the forces that keep
/// them.
pub(crate) struct Held {
    /// On the bodies the equations are about, also those that ride.
    pub slopes: Vec<Vec<Slope>>,
    moved: Vec<Reach>,
    pub weights: Vec<Weight>,
    scale: Vec<f64>,
    factor: Factor,
    /// Combinations of (scaled) forces that do nothing.
    nothing: Vec<Vec<f64>>,
    bodies: usize,
    shapes: usize,
}

impl Held {
    pub fn rank(&self) -> usize {
        self.factor.rank
    }

    /// The forces that change the left sides by `b`, as far as these do not
    /// contradict each other. Of forces that are not determined, the smallest.
    pub fn forces(&self, b: &[f64]) -> Vec<f64> {
        let scaled: Vec<f64> = b.iter().zip(&self.scale).map(|(b, s)| b / s).collect();
        let (mut x, _) = self.factor.solve(&scaled);
        shortest(&mut x, &self.nothing);
        for (x, s) in x.iter_mut().zip(&self.scale) {
            *x /= s;
        }
        x
    }

    /// The change of motion that `forces` make.
    pub fn motion(&self, forces: &[f64]) -> Change {
        let mut out = Change {
            bodies: vec![Speed::default(); self.bodies],
            bent: vec![0.0; self.shapes],
        };
        for (row, f) in self.moved.iter().zip(forces) {
            for g in &row.slopes {
                out.bodies[g.body].along += *f * g.along;
                out.bodies[g.body].turning += *f * g.turning;
            }
            for (o, z) in out.bent.iter_mut().zip(&row.bent) {
                *o += f * z;
            }
        }
        out
    }

    /// The speeds of the left sides when the bodies move with `speeds`.
    pub fn times(&self, speeds: &[Speed]) -> Vec<f64> {
        let of = |row: &Vec<Slope>| -> f64 {
            let parts = row.iter().map(|g| g.times(&speeds[g.body]));
            parts.sum()
        };
        self.slopes.iter().map(of).collect()
    }

    /// Does one of the equations from number `first` on say what others say
    /// too? Only then can it contradict them.
    pub fn repeats(&self, first: usize) -> bool {
        self.nothing.iter().any(|x| {
            let largest = kangal_field::largest(x.iter().map(|v| v.abs()));
            x[first..].iter().any(|v| v.abs() > REPEATED * largest)
        })
    }

    /// Sets of forces that together do nothing, one for each equation too
    /// many.
    pub fn undecided(&self) -> impl Iterator<Item = Vec<f64>> + '_ {
        let told = move |x: &Vec<f64>| -> Vec<f64> {
            x.iter().zip(&self.scale).map(|(x, s)| x / s).collect()
        };
        self.nothing.iter().map(told)
    }
}

/// What `forces` of the equations of `owner` do to `body`: a force and a
/// moment about its centre.
pub(crate) fn wrench(
    equations: &[Equation],
    slopes: &[Vec<Slope>],
    forces: &[f64],
    owner: Owner,
    body: usize,
) -> [DVec3; 2] {
    let mut out = [DVec3::ZERO; 2];
    for ((e, row), f) in equations.iter().zip(slopes).zip(forces) {
        if e.owner != owner {
            continue;
        }
        for g in row.iter().filter(|g| g.body == body) {
            out[0] += *f * g.along;
            out[1] += *f * g.turning;
        }
    }
    out
}

/// The measure of a drive's equation.
pub(crate) fn driven(e: &Equation) -> Option<&Measure> {
    e.terms.first().map(|(_, m)| m)
}

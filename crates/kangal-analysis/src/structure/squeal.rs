// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bodies that slide steadily on others that turn: the pressure between them with
//! the friction that draws at them, and whether that friction feeds one of their
//! motions, so that it grows and is heard (docs/design/response-by-modes.md,
//! "Squeal").

use super::check::{check, check_loads, refuse};
use super::damper::damper_pulls;
use super::floating::freedom_of;
use super::joints::coupling_error;
use super::linear::{loaded_error, options, Shape};
use super::response::densities;
use super::statics::Joined;
use super::{masses, Damper, FaceJoint, Joint, JointKind, Load, Structure, DIRECT_NODES};
use crate::compute::{start, vectors};
use crate::{AnalysisError, Meshed, Stage, Watch};
use glam::DVec3;
use kangal_fe::coupling::{Model, ModelOptions, ModelSolution};
use kangal_fe::loaded::{squeals, Drag, LoadedError, Rubs, Squeal, SquealRequest};
use kangal_fe::Load as Nodal;
use std::f64::consts::TAU;

/// The pressure has settled when it changes by less than this part of the largest.
const SETTLED: f64 = 2e-3;
/// Friction that draws at the pressure so much that it takes longer jams.
const MOST_ROUNDS: usize = 40;

/// What turns, and what is asked.
pub struct SquealCase<'a> {
    pub loads: &'a [Load],
    /// The bodies that turn about the line through `point`; `speed` in rad/s.
    pub turning: Vec<usize>,
    pub point: DVec3,
    pub direction: DVec3,
    pub speed: f64,
    /// Rising.
    pub frictions: Vec<f64>,
    /// By how much the friction falls for each mm/s of sliding, s/mm.
    pub falls: f64,
    /// How often the friction between the last quiet and the first that squeals is
    /// halved.
    pub narrowed: usize,
    /// The share of the critical damping of all materials.
    pub damping: f64,
    pub dampers: &'a [Damper],
    /// Hz.
    pub highest: f64,
    /// Motions kept for each friction.
    pub most: usize,
}

/// A small motion about the steady sliding.
#[derive(Clone, Debug)]
pub struct SquealMotion {
    /// Hz.
    pub frequency: f64,
    /// 1/s: `exp(growth t)`; below zero it dies out.
    pub growth: f64,
    /// More than rounding.
    pub grows: bool,
    /// The motion of all nodes at the start and a quarter of a swing earlier, for one
    /// that grows and for the first of a friction at which none does.
    pub shape: Option<[Vec<DVec3>; 2]>,
}

impl SquealMotion {
    /// The share of the critical damping; below zero it grows.
    pub fn ratio(&self) -> f64 {
        -self.growth / self.growth.hypot(TAU * self.frequency)
    }
}

/// What there is at one friction.
#[derive(Clone, Debug)]
pub struct AtFriction {
    pub friction: f64,
    /// What grows first.
    pub motions: Vec<SquealMotion>,
    /// `false`: there may be more.
    pub complete: bool,
    pub pressed: PressedState,
}

impl AtFriction {
    pub fn squeals(&self) -> bool {
        self.motions.iter().any(|m| m.grows)
    }
}

/// The steady sliding.
#[derive(Clone, Debug)]
pub struct PressedState {
    pub displacement: Vec<DVec3>,
    /// MPa at every node.
    pub pressure: Vec<f64>,
    /// The joints that slide: name, N, mm² and the largest pressure.
    pub faces: Vec<(String, f64, f64, f64)>,
}

#[derive(Clone, Debug)]
pub struct SquealResult {
    pub shape: Shape,
    /// By rising friction.
    pub at: Vec<AtFriction>,
    pub notes: Vec<String>,
}

impl SquealResult {
    /// The last friction without squeal and the first with it, side by side.
    pub fn limit(&self) -> (Option<f64>, Option<f64>) {
        let first = self.at.iter().position(AtFriction::squeals);
        let quiet = first.map_or(self.at.len(), |i| i).checked_sub(1);
        let of = |i: usize| self.at[i].friction;
        (quiet.map(of), first.map(of))
    }
}

/// Does the joint lie between what turns and what stands? Refuses one that
/// would hold both together.
fn slides(joint: &Joint, turning: &[usize]) -> Result<bool, AnalysisError> {
    let sides = joint.kind.sides();
    let [first, second] = sides.map(|s| s.iter().any(|f| turning.contains(&f.body)));
    if first == second || sides.iter().any(|s| s.is_empty()) {
        return Ok(false);
    }
    match &joint.kind {
        JointKind::Faces { behaviour, .. }
            if behaviour.opens() && !matches!(behaviour, FaceJoint::Glued(_)) =>
        {
            Ok(true)
        }
        _ => Err(refuse(format!(
            "{} holds a body that turns to one that stands still: let its faces part and slide \
             with friction",
            joint.name
        ))),
    }
}

struct Way<'a> {
    case: &'a SquealCase<'a>,
    /// The bodies with their loads, which slide freely where they slide.
    joined: Joined<'a>,
    structure: Structure<'a>,
    /// With what the bodies carry, for the motions.
    swings: Model,
    /// Which contacts slide.
    slides: Vec<bool>,
    speeds: Vec<f64>,
    drag: Drag,
    dampers: Vec<(f64, Vec<f64>)>,
    densities: Vec<f64>,
    /// The pressure found last, where the next friction begins.
    pressed: Vec<Vec<(usize, f64)>>,
}

const UNSTABLE: &str = "it has no steady state under the loads";

impl Way<'_> {
    /// The state with `forces` on the nodes beside the loads.
    fn state(&self, forces: &[f64], watch: &Watch) -> Result<ModelSolution, AnalysisError> {
        let mut model = self.joined.model.clone();
        let mut own = forces.chunks_exact(3);
        for body in &mut model.bodies {
            let nodes = body.mesh.nodes.len() as u32;
            let all = (0..nodes).zip(own.by_ref());
            let acting = all.filter(|(_, f)| f.iter().any(|v| *v != 0.0));
            let acting = acting.map(|(node, f)| Nodal::Nodal {
                node,
                force: [f[0], f[1], f[2]],
            });
            body.problem.loads.extend(acting);
        }
        let options = ModelOptions {
            memory: kangal_limits::memory(),
            direct_nodes: DIRECT_NODES,
            stopped: &watch.stopped,
        };
        let solved = (model.solve_with(&options, &mut |_| true))
            .map_err(|e| coupling_error("the joints", e))?;
        self.joined.refuse_slipping(&self.structure, &solved)?;
        Ok(solved)
    }

    /// The steady sliding with `friction`: the pressure sets the friction, which moves
    /// the pressure.
    fn steady(&mut self, friction: f64, watch: &Watch) -> Result<ModelSolution, AnalysisError> {
        for _ in 0..MOST_ROUNDS {
            let forces = (self.drag).forces(&self.speeds, &self.pressed, friction);
            let forces = forces.map_err(|e| loaded_error(e, UNSTABLE))?;
            let solved = self.state(&forces, watch)?;
            let new: Vec<_> = solved.contacts.iter().map(|c| c.pressed.clone()).collect();
            let (mut most, mut off) = (0.0, 0.0);
            for (old, new) in self.pressed.iter().zip(&new) {
                let old: std::collections::BTreeMap<_, _> = old.iter().copied().collect();
                for (n, p) in new {
                    let before = old.get(n).copied().unwrap_or(0.0);
                    most = kangal_field::larger(most, *p);
                    off = kangal_field::larger(off, (p - before).abs());
                }
            }
            self.pressed = new;
            // Without friction nothing hangs on the pressure.
            if off <= SETTLED * most || friction == 0.0 {
                return Ok(solved);
            }
        }
        Err(refuse(format!(
            "with a friction of {friction:.3} there is no steady sliding: the friction presses \
             the faces on ever harder, so they jam or tilt. Ask for less friction, or guide the \
             body that is pressed on closer to its face"
        )))
    }

    fn at(&mut self, friction: f64, watch: &mut Watch) -> Result<AtFriction, AnalysisError> {
        start(watch, Stage::Solve)?;
        let solved = self.steady(friction, watch)?;
        let sliding = self.slides.iter().zip(&solved.contacts);
        let faces: Vec<_> = sliding
            .filter(|(slides, _)| **slides)
            .map(|(_, c)| {
                let force = DVec3::from(c.carried.force).length();
                (c.carried.name.clone(), force, c.area, c.pressure)
            })
            .collect();
        if faces.iter().all(|f| f.2 <= 0.0) {
            return Err(refuse(
                "nothing presses the faces that slide: add the force that presses them on".into(),
            ));
        }
        let pressed = PressedState {
            displacement: (solved.bodies.iter())
                .flat_map(|b| vectors(&b.solution.displacement))
                .collect(),
            pressure: solved.bodies.into_iter().flat_map(|b| b.pressure).collect(),
            faces,
        };
        let request = SquealRequest {
            densities: &self.densities,
            dampers: &self.dampers,
            speeds: &self.speeds,
            pressed: &self.pressed,
        };
        let how = options(&watch.stopped);
        let told = |e: LoadedError| loaded_error(e, UNSTABLE);
        let own = Squeal::new(&self.swings, &request, &how).map_err(told)?;
        let rubs = Rubs {
            friction,
            over_speed: -self.case.falls,
        };
        let range = [0.0, TAU * self.case.highest];
        let found = own.motions(rubs, self.case.damping, range, self.case.most, &how);
        let (mut all, complete) = found.map_err(told)?;
        all.retain(|m| m.swings() || squeals(m));
        all.truncate(self.case.most);
        let quiet = !all.iter().any(squeals);
        let motions = all.iter().enumerate().map(|(i, m)| {
            let grows = squeals(m);
            SquealMotion {
                frequency: match m.swings() {
                    true => m.l.im / TAU,
                    false => 0.0,
                },
                growth: m.l.re,
                grows,
                shape: (grows || (quiet && i == 0)).then(|| own.shape(m).map(|u| vectors(&u))),
            }
        });
        Ok(AtFriction {
            friction,
            motions: motions.collect(),
            complete,
            pressed,
        })
    }
}

/// Steady sliding and its motions at every friction asked for, on the meshes of
/// [`super::mesh_structure`]. [`Stage::Solve`] comes once for each friction.
pub fn compute_squeal_on(
    structure: &Structure,
    meshed: &[&Meshed],
    case: &SquealCase,
    watch: &mut Watch,
) -> Result<SquealResult, AnalysisError> {
    check(structure)?;
    if meshed.len() != structure.bodies.len() {
        return Err(AnalysisError::BadInput("not every body has its mesh"));
    }
    let good = |v: f64| v.is_finite() && v >= 0.0;
    let rising = case.frictions.windows(2).all(|w| w[0] < w[1]);
    if case.frictions.is_empty() || !rising || !case.frictions.iter().all(|f| good(*f)) {
        return Err(AnalysisError::BadInput("the frictions"));
    }
    let asked = good(case.falls) && good(case.damping) && case.highest > 0.0 && case.most > 0;
    if !asked || !case.highest.is_finite() {
        return Err(AnalysisError::BadInput("what is asked of the motions"));
    }
    let direction = (case.direction.try_normalize())
        .ok_or(AnalysisError::BadInput("the axis of what turns"))?;
    if case.speed == 0.0 || !case.speed.is_finite() || !case.point.is_finite() {
        return Err(refuse("what turns needs a speed".into()));
    }
    // Where they slide they give way along the faces: the friction is a load.
    let mut smooth = structure.clone();
    let mut any = false;
    for joint in &mut smooth.joints {
        if !slides(joint, &case.turning)? {
            continue;
        }
        any = true;
        if let JointKind::Faces { behaviour, .. } = &mut joint.kind {
            *behaviour = FaceJoint::Touching;
        }
    }
    if !any {
        return Err(refuse(
            "no connection lies between what turns and what stands still: connect their faces \
             with friction"
                .into(),
        ));
    }
    let mut loads = case.loads.to_vec();
    loads.push(Load::Turning {
        bodies: case.turning.clone(),
        point: case.point,
        direction,
        speed: case.speed,
    });
    check_loads(&smooth, &loads)?;
    let free = freedom_of(&smooth)?;
    let joined = Joined::new(&smooth, meshed, &loads, &free)?;
    let told = |e: LoadedError| loaded_error(e, UNSTABLE);
    let drag = Drag::new(&joined.model, &watch.stopped).map_err(told)?;
    let mut swings = joined.model.clone();
    masses::add_to(&smooth, &mut swings)?;
    let mut speeds = Vec::new();
    for (b, body) in joined.model.bodies.iter().enumerate() {
        let turns = case.turning.contains(&b);
        for node in &body.mesh.nodes {
            let speed = match turns {
                true => case.speed * direction.cross(DVec3::from(*node) - case.point),
                false => DVec3::ZERO,
            };
            speeds.extend(speed.to_array());
        }
    }
    let contacts = &joined.model.contacts;
    let turns = |body: usize| case.turning.contains(&body);
    let mut way = Way {
        case,
        slides: (contacts.iter())
            .map(|c| turns(c.first.body) != turns(c.second.body))
            .collect(),
        pressed: vec![Vec::new(); contacts.len()],
        dampers: damper_pulls(&smooth, meshed, case.dampers)?,
        densities: densities(&smooth)?,
        swings,
        speeds,
        drag,
        joined,
        structure: smooth,
    };
    let mut at: Vec<AtFriction> = Vec::new();
    for friction in &case.frictions {
        at.push(way.at(*friction, watch)?);
    }
    for _ in 0..case.narrowed {
        let Some(first) = at.iter().position(AtFriction::squeals).filter(|i| *i > 0) else {
            break;
        };
        let middle = 0.5 * (at[first - 1].friction + at[first].friction);
        at.insert(first, way.at(middle, watch)?);
    }
    let notes = way.joined.notes.clone();
    Ok(SquealResult {
        shape: Shape::of(meshed),
        at,
        notes,
    })
}

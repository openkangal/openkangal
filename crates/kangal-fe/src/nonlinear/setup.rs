// SPDX-License-Identifier: AGPL-3.0-or-later
//! A study checked and made ready: the bodies cut into points, the equations
//! of supports and ties resolved, the loads as forces. Design:
//! `docs/design/nonlinear.md`.

use super::joints::{Joints, Past};
use super::matrix::Equations;
use super::meeting::Meeting;
use super::rooms;
use super::solid::{Sharing, Solid};
use super::standing::{self, Stand};
use super::touch::Touching;
use super::turning::Following;
use super::{turning, Control, NonlinearError, Study};
use crate::coupling::{ConstraintSet, Layout, System, TieReport, Transform};
use crate::{load_vector, FeError, Load, Problem};
use kangal_field::Mesh;
use kangal_linsolve::Csr;
use std::cell::{OnceCell, RefCell};
use std::rc::Rc;

/// A pressure that follows its element face.
#[derive(Clone, Copy, Debug)]
pub(super) struct Follower {
    pub solid: usize,
    pub element: usize,
    pub face: usize,
    pub pressure: f64,
}

/// A load set as it acts.
pub(super) struct Acting {
    /// Forces that keep their direction, on all freedoms.
    pub steady: Vec<f64>,
    pub followers: Vec<Follower>,
    /// Forces that turn along with their face, with large displacements.
    pub turning: Vec<Following>,
    /// Per body the strain it wants to take, the same everywhere, and what
    /// each piece of it wants besides (may be empty).
    pub free: Vec<f64>,
    pub warm: Vec<Vec<f64>>,
}

impl Acting {
    /// The freedoms that meet in its forces that turn along.
    fn groups(&self) -> impl Iterator<Item = Vec<u32>> + '_ {
        self.turning.iter().map(Following::freedoms)
    }

    fn turn(
        &mut self,
        force: &turning::TurningForce,
        study: &Study,
        layout: &Layout,
        meshes: &[Mesh],
    ) -> Result<(), NonlinearError> {
        let mesh = (meshes.get(force.body)).ok_or(NonlinearError::Input(
            "a force that turns along is on no body",
        ))?;
        let first = layout.first_node[force.body];
        let mut nodes = Vec::with_capacity(force.shares.len());
        for &(n, share) in &force.shares {
            let place = mesh.nodes.get(n as usize);
            let place = place.ok_or_else(|| {
                refused(&study.model.bodies[force.body].name, FeError::BadReference)
            })?;
            nodes.push((first + n as usize, *place, share));
        }
        let made = Following::new(&nodes, force).ok_or(NonlinearError::Input(
            "a force that turns along needs a face whose nodes are not all on one line",
        ))?;
        let given = force.force.iter().chain(&force.moment);
        if !given.into_iter().all(|v| v.is_finite()) {
            return Err(NonlinearError::Input("a load is not a number"));
        }
        if study.large {
            self.turning.push(made);
        } else {
            let still = vec![0.0; self.steady.len()];
            made.push(&still, 1.0, false, &mut self.steady);
        }
        Ok(())
    }
}

pub(super) struct Ready<'a> {
    pub study: &'a Study<'a>,
    pub solids: Vec<Solid>,
    pub meshes: Vec<Mesh>,
    pub layout: Layout,
    pub constraints: ConstraintSet,
    pub transform: Transform,
    /// Changes when faces meet elsewhere.
    pub meeting: RefCell<Rc<Meeting>>,
    /// The largest factor, in bytes.
    pub memory: usize,
    /// The places of all nodes without load, by freedom.
    pub places: Vec<f64>,
    pub sets: Vec<Acting>,
    pub ties: Vec<TieReport>,
    pub joints: Joints,
    /// See `unchanging.rs`.
    pub(super) unchanging: OnceCell<Csr>,
    /// What has come and gone before it, and what is not there.
    pub stand: Stand,
    pub(super) rooms: Vec<rooms::Skin>,
}

impl<'a> Ready<'a> {
    pub fn new(
        study: &'a Study<'a>,
        memory: usize,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Ready<'a>, NonlinearError> {
        Ready::standing(study, Stand::default(), memory, stopped)
    }

    /// [`Ready::new`] for one leg of a study in which things come and go.
    pub fn standing(
        study: &'a Study<'a>,
        stand: Stand,
        memory: usize,
        stopped: &dyn Fn() -> bool,
    ) -> Result<Ready<'a>, NonlinearError> {
        check(study)?;
        let system = if study.large {
            study.model.assemble_loose(stopped)?
        } else {
            study.model.assemble_with(stopped)?
        };
        let joints = Joints::new(study, &system)?;
        let mut places = vec![0.0; system.layout.freedoms()];
        for (b, mesh) in system.meshes.iter().enumerate() {
            let own = &mut places[system.layout.of_body(b)];
            for (o, p) in own.chunks_exact_mut(3).zip(&mesh.nodes) {
                o.copy_from_slice(p);
            }
        }
        let young: Vec<f64> = study.laws.iter().map(|l| l.young()).collect();
        let mut plans = study.model.plan_contacts(&system, &young)?;
        for (_, plan) in (plans.iter_mut().enumerate()).filter(|(i, _)| stand.is_parted(*i)) {
            plan.nodes.clear();
        }
        let touching = Touching::new(plans, &places);
        let System {
            layout,
            meshes,
            constraints,
            transform,
            ties,
            ..
        } = system;
        let bodies = study.model.bodies.iter().zip(&meshes).zip(&study.laws);
        let solids = (bodies.zip(&layout.first_node).enumerate())
            .map(|(b, (((body, mesh), law), &first))| {
                let from = stand.from(b);
                let mut own = match study.large && !from.is_empty() {
                    // It is without strain in the shape it came with.
                    true => Solid::new(first, &moved_by(mesh, from), law.clone()),
                    false => Solid::new(first, mesh, law.clone()),
                }
                .map_err(|e| refused(&body.name, e))?;
                own.from = from.to_vec();
                if let Some(ratios) = stand.born.ratios.get(b).filter(|r| !r.is_empty()) {
                    own.made_strained(ratios);
                }
                own.asleep = stand.is_asleep(b);
                if let Some(by) = study.uneven.get(b) {
                    own.differ(by);
                }
                Ok::<_, NonlinearError>(own)
            })
            .collect::<Result<Vec<_>, _>>()?;
        let sets = (0..study.loads.len())
            .map(|i| acting(study, i, &layout, &meshes, &solids))
            .collect::<Result<Vec<_>, _>>()?;
        let rooms = rooms::ready(study, &meshes, &solids, layout.freedoms())?;
        // The factor of the supports counts only where one of them moves.
        let follows = study.stages.iter().any(|s| s.follow.is_some());
        if follows && transform.constants().iter().any(|g| *g != 0.0) {
            return Err(NonlinearError::NotYet(
                "a way beyond the largest load with supports that move",
            ));
        }
        let equations = Rc::new(Equations::new(
            transform.matrix(),
            groups(study, &solids)
                .chain(joints.groups())
                .chain(touching.groups())
                .chain(sets.iter().flat_map(Acting::groups)),
            memory,
        )?);
        Ok(Ready {
            study,
            solids,
            meshes,
            layout,
            constraints,
            transform,
            meeting: RefCell::new(Rc::new(Meeting {
                touching,
                equations,
                at: Vec::new(),
            })),
            memory,
            places,
            sets,
            ties,
            joints,
            unchanging: OnceCell::new(),
            stand,
            rooms,
        })
    }
}

impl Ready<'_> {
    pub fn meeting(&self) -> Rc<Meeting> {
        self.meeting.borrow().clone()
    }

    pub fn equations(&self) -> Rc<Equations> {
        self.meeting.borrow().equations.clone()
    }

    /// What the joints remember before anything happened.
    pub fn untouched_joints(&self) -> Past {
        Past {
            rooms: self.drawn_rooms(),
            ..self.joints.untouched(&self.meeting().touching)
        }
    }
}

/// The mesh with its nodes moved by `u`.
pub(super) fn moved_by(mesh: &Mesh, u: &[f64]) -> Mesh {
    let mut out = mesh.clone();
    for (p, d) in out.nodes.iter_mut().zip(u.chunks_exact(3)) {
        (0..3).for_each(|k| p[k] += d[k]);
    }
    out
}

fn refused(body: &str, error: FeError) -> NonlinearError {
    NonlinearError::Body {
        body: body.to_string(),
        error,
    }
}

/// The three freedoms of each of `nodes`, the first node of the body being
/// `first`.
pub(super) fn freedoms(first: usize, nodes: &[u32]) -> Vec<u32> {
    let of = |&n: &u32| (0..3).map(move |k| 3 * (first as u32 + n) + k);
    nodes.iter().flat_map(of).collect()
}

/// The freedoms that meet in the stiffness: of the elements, of the patches
/// of elements that share their volume, of the beds.
pub(super) fn groups<'s>(
    study: &'s Study,
    solids: &'s [Solid],
) -> impl Iterator<Item = Vec<u32>> + 's {
    let elements = solids
        .iter()
        .filter(|s| !s.asleep)
        .flat_map(|s| (0..s.elements()).map(move |e| freedoms(s.first, s.element(e))));
    let shared = |s: &&Solid| !s.asleep && s.any_shares(Sharing::Node);
    let patches = solids.iter().filter(shared).flat_map(|s| {
        let mut around: Vec<Vec<u32>> = vec![Vec::new(); s.mesh.nodes.len()];
        for e in (0..s.elements()).filter(|e| s.sharing(*e) == Sharing::Node) {
            for &n in s.element(e) {
                around[n as usize].extend(s.element(e));
            }
        }
        around.into_iter().map(move |mut nodes| {
            nodes.sort_unstable();
            nodes.dedup();
            freedoms(s.first, &nodes)
        })
    });
    let beds = study.model.bodies.iter().zip(solids).flat_map(|(b, s)| {
        (b.beds.terms.iter()).map(move |(i, j, _)| freedoms(s.first, &[*i, *j]))
    });
    elements.chain(patches).chain(beds)
}

fn check(study: &Study) -> Result<(), NonlinearError> {
    let model = study.model;
    let count = model.bodies.len();
    let refuse = |what| Err(NonlinearError::Input(what));
    if count == 0 || study.laws.len() != count {
        return refuse("every body needs one material");
    }
    for (body, law) in model.bodies.iter().zip(&study.laws) {
        law.check(&body.name, study.large)?;
        body.rests
            .check_nodes(body.mesh.nodes.len())
            .map_err(|_| refused(&body.name, FeError::BadReference))?;
        body.beds
            .check_nodes(body.mesh.nodes.len())
            .map_err(|_| refused(&body.name, FeError::BadReference))?;
    }
    let fits = |n: usize, all: usize| n == all || n == 0;
    let sets = study.loads.iter().all(|s| {
        fits(s.bodies.len(), count)
            && fits(s.points.len(), model.points.len())
            && fits(s.free_strain.len(), count)
            && s.free_strain.iter().all(|e| e.is_finite() && *e > -0.5)
            && fits(s.warmed.len(), count)
            && (s.warmed.iter().zip(&model.bodies)).all(|(w, b)| fits(w.len(), b.mesh.nodes.len()))
            && (s.warmed.iter().flatten()).all(|e| e.is_finite() && *e > -0.5)
    });
    if !sets {
        return refuse("a load set does not fit the bodies and points");
    }
    let stages = study.stages.iter().all(|s| {
        s.loads.len() == study.loads.len()
            && s.moved.is_finite()
            && s.loads.iter().all(|f| f.is_finite())
    });
    if !stages {
        return refuse("every stage needs a factor for each load set");
    }
    let lasts = |s: &super::Stage| s.hours >= 0.0 && s.hours.is_finite();
    if !study.stages.iter().all(lasts) {
        return refuse("the time of a stage is not usable");
    }
    check_bolts(study)?;
    check_followed(study)?;
    super::calming::check(study)?;
    standing::check(study)?;
    rooms::check(study)?;
    super::uneven::check(study)?;
    let there = |n: &super::NodeRef| {
        (model.bodies.get(n.body)).is_some_and(|b| (n.node as usize) < b.mesh.nodes.len())
    };
    if study.large {
        turning::check(study)?;
    }
    if !study.watched.iter().all(there) {
        return refuse("a watched node is not in the mesh");
    }
    check_own(study)?;
    check_control(&study.control)
}

/// A tension that no stage gives would be forgotten.
fn check_bolts(study: &Study) -> Result<(), NonlinearError> {
    let model = study.model;
    let fits = |s: &super::Stage| {
        (s.pulls.is_empty() || s.pulls.len() == model.bolts.len())
            && s.pulls.iter().flatten().all(|t| t.is_finite())
            && s.pulled > 0.0
            && s.pulled <= 1.0
    };
    if !study.stages.iter().all(fits) {
        return Err(NonlinearError::Input(
            "a stage needs something for each bolt, or for none",
        ));
    }
    let wanted = model.bolts.iter().any(|b| b.preload.is_some());
    if wanted && !study.stages.iter().any(|s| s.led(model).is_some()) {
        return Err(NonlinearError::Input(
            "the bolts have a preload, but no stage tightens them",
        ));
    }
    Ok(())
}

/// Parts of a body come to touch only by large motions, and the faces are met
/// again only with these.
fn check_own(study: &Study) -> Result<(), NonlinearError> {
    let itself = study.model.contacts.iter().any(|c| c.itself);
    if itself && !study.large {
        return Err(NonlinearError::NotYet(
            "a body that touches itself with small displacements",
        ));
    }
    Ok(())
}

/// A stage whose load is found, not given.
fn check_followed(study: &Study) -> Result<(), NonlinearError> {
    let still = |s: &super::Stage| s.hours == 0.0 && s.led(study.model).is_none();
    let warm = |s: &super::Stage, i: usize| {
        let before = |k: usize| {
            if i == 0 {
                0.0
            } else {
                study.stages[i - 1].loads[k]
            }
        };
        (study.loads.iter().enumerate()).any(|(k, l)| {
            let mut strains = l.free_strain.iter().chain(l.warmed.iter().flatten());
            s.loads[k] != before(k) && strains.any(|e| *e != 0.0)
        })
    };
    let rests = study.model.bodies.iter().any(|b| !b.rests.is_empty());
    for (i, stage) in study.stages.iter().enumerate() {
        let Some(how) = stage.follow else { continue };
        if !still(stage) || warm(stage, i) || !study.model.contacts.is_empty() || rests {
            return Err(NonlinearError::NotYet(
                "a way beyond the largest load in which bodies warm up, time passes, bolts are \
                 tightened or faces part",
            ));
        }
        if !(how.largest > 0.0 && how.down_to < 1.0 && how.steps > 0) {
            return Err(NonlinearError::Input(
                "the way beyond the largest load has no end",
            ));
        }
    }
    Ok(())
}

fn check_control(c: &Control) -> Result<(), NonlinearError> {
    let part = |v: f64| v > 0.0 && v <= 1.0;
    let sound = part(c.first)
        && part(c.largest)
        && part(c.smallest)
        && c.smallest <= c.first
        && c.first <= c.largest
        && c.iterations >= 2
        && part(c.force)
        && part(c.motion)
        && c.strain > 0.0;
    if sound {
        Ok(())
    } else {
        Err(NonlinearError::Input(
            "the settings of the steps are not usable",
        ))
    }
}

/// Load set `i` of the study as forces and followers.
fn acting(
    study: &Study,
    i: usize,
    layout: &Layout,
    meshes: &[Mesh],
    solids: &[Solid],
) -> Result<Acting, NonlinearError> {
    let set = &study.loads[i];
    let mut out = Acting {
        steady: vec![0.0; layout.freedoms()],
        followers: Vec::new(),
        turning: Vec::new(),
        free: set.free_strain.clone(),
        warm: (set.warmed.iter().zip(solids))
            .map(|(at_nodes, solid)| match at_nodes[..] {
                [] => Vec::new(),
                _ => solid.over_pieces(at_nodes),
            })
            .collect(),
    };
    out.warm.resize(study.model.bodies.len(), Vec::new());
    out.free.resize(study.model.bodies.len(), 0.0);
    for (b, loads) in set.bodies.iter().enumerate() {
        let name = &study.model.bodies[b].name;
        let mut problem = Problem::new(study.model.bodies[b].problem.material);
        for load in loads {
            match *load {
                Load::Pressure {
                    element,
                    face,
                    pressure,
                } if study.large => {
                    let sides = meshes[b].find_element(element).map(|e| e.0.faces().len());
                    if sides.is_none_or(|sides| face >= sides) {
                        return Err(refused(name, FeError::BadReference));
                    }
                    out.followers.push(Follower {
                        solid: b,
                        element,
                        face,
                        pressure,
                    });
                }
                _ => problem.loads.push(*load),
            }
        }
        let own = load_vector(&meshes[b], &problem).map_err(|e| refused(name, e))?;
        out.steady[layout.of_body(b)].copy_from_slice(&own);
    }
    for (p, load) in set.points.iter().enumerate() {
        let at = layout.of_point(p);
        out.steady[at..at + 6].copy_from_slice(load);
    }
    for force in &set.turning {
        out.turn(force, study, layout, meshes)?;
    }
    let finite = out.steady.iter().all(|f| f.is_finite())
        && out.followers.iter().all(|f| f.pressure.is_finite());
    if finite {
        Ok(out)
    } else {
        Err(NonlinearError::Input("a load is not a number"))
    }
}

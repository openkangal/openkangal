// SPDX-License-Identifier: AGPL-3.0-or-later
//! Elements put right in the middle of a run: where they get bad while a body is
//! pressed or drawn far, the run stops at its last balanced step, the nodes
//! inside go to better places, the state is carried over, balance is found
//! again and the run goes on. The body is counted from the shape it has then.
//! Design: `docs/design/nonlinear.md`, "Elements put right".
//!
//! `shapes.rs`: how good an element is. `places.rs`: where the nodes go.
//! `carry.rs`: what goes over. `eye.rs`: when.

mod carry;
mod eye;
mod places;
mod shapes;

#[cfg(test)]
mod tests;

pub(super) use eye::Eye;

use super::changing::{take_over, Now};
use super::forces::Factors;
use super::setup::{moved_by, Ready};
use super::solid::Solid;
use super::standing::Stand;
use super::steps::{walk, Leg, Walked};
use super::{Ending, Keep, Law, NonlinearError, Outcome, Paused, Reached, Study, Watch};
use kangal_field::Mesh;
use places::{put_right, Shapes};

/// When elements are put right.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct PutRight {
    /// The worst corner of an element against the ideal one, 1 to 0.
    pub worst: f64,
    /// The volume of a point against that when its element was made.
    pub squeezed: f64,
    /// The plastic strain a point has gathered since the last time.
    pub gained: f64,
    /// Balanced steps between two times, at least.
    pub steps: usize,
    /// No more often than this.
    pub most: usize,
}

impl Default for PutRight {
    fn default() -> PutRight {
        PutRight {
            worst: 0.15,
            squeezed: 0.2,
            gained: 0.5,
            steps: 3,
            most: 50,
        }
    }
}

/// Why it was done.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Why {
    /// The worst corner was this bad.
    Shape(f64),
    /// A point had this part of its volume left.
    Squeezed(f64),
    /// A point had gathered so much plastic strain.
    Gained(f64),
    /// No step went on from there.
    Stuck,
}

/// One time the elements were put right.
#[derive(Clone, Debug, PartialEq)]
pub struct Righted {
    /// The balanced step it was done after, by its number in the history.
    pub history: usize,
    pub at: Reached,
    pub why: Why,
    /// How many nodes moved.
    pub nodes: usize,
    /// The worst corner before and after.
    pub worst: [f64; 2],
    /// The forces that were out of balance after it, against those that strain
    /// the elements. They were let go before the run went on.
    pub left: f64,
    /// The gathered plastic strain times the volume, before and after.
    pub strain: [f64; 2],
}

/// Can what the points of `law` remember be carried? Nobody else can turn the
/// numbers of a law of its own, what relaxes remembers its whole past, and a
/// rubber that softens or has cords knows directions and pulls of its first shape.
fn can_be_carried(law: &Law) -> bool {
    match law {
        Law::Own(_) | Law::Relaxing { .. } => false,
        Law::Rubber { energy, .. } => energy.softens.is_none() && energy.cords.is_empty(),
        _ => true,
    }
}

fn check(study: &Study, how: &PutRight) -> Result<(), NonlinearError> {
    let part = |v: f64| v > 0.0 && v < 1.0;
    if !(part(how.worst) && part(how.squeezed) && how.gained > 0.0) {
        return Err(NonlinearError::Input(
            "when elements are put right is not usable",
        ));
    }
    if !study.large {
        return Err(NonlinearError::NotYet(
            "elements put right with small displacements: they do not change",
        ));
    }
    if !study.laws.iter().any(can_be_carried) {
        return Err(NonlinearError::NotYet(
            "elements put right in a body that relaxes, softens after its first pull, has cords or \
             a law of its own",
        ));
    }
    let turns = study.loads.iter().any(|l| !l.turning.is_empty());
    if turns || !(study.rooms.is_empty() && study.uneven.is_empty()) {
        return Err(NonlinearError::NotYet(
            "elements put right beside closed rooms or forces that turn with a face, or in bodies \
             that differ from place to place",
        ));
    }
    if (study.loads.iter()).any(|l| l.warmed.iter().any(|w| !w.is_empty())) {
        return Err(NonlinearError::NotYet(
            "elements put right in bodies that are not equally warm: the temperatures belong to nodes",
        ));
    }
    let stages = &study.stages;
    if study.drag.is_some()
        || !study.there.is_empty()
        || (stages.iter()).any(|s| s.follow.is_some() || s.pause || s.pulled != 1.0)
    {
        return Err(NonlinearError::NotYet(
            "elements put right together with weak damping, a way beyond the largest load, things \
             that come and go, bolts drawn in part or a state that is kept to go on from",
        ));
    }
    Ok(())
}

/// [`super::run`] for a study whose elements are put right on the way.
pub(super) fn run(
    study: &Study,
    how: &PutRight,
    watch: &mut Watch,
) -> Result<Outcome, NonlinearError> {
    check(study, how)?;
    let mut ready = Ready::new(study, watch.memory, watch.stopped)?;
    ready.refuse_loose(watch.stopped)?;
    let mut state: Option<Paused> = None;
    let mut out: Option<Outcome> = None;
    let mut righted = Vec::new();
    // Where this leg began, and how many steps are taken without a look.
    let mut begun = Reached {
        stage: 0,
        part: 0.0,
    };
    let mut wait = how.steps;
    let mut eases = false;
    loop {
        let leg = Leg {
            until: study.stages.len(),
            from: state.as_ref(),
            eye: (righted.len() < how.most).then(|| Eye::new(*how, wait)),
            eases,
        };
        let Walked {
            mut outcome,
            last,
            worn,
        } = walk(ready, leg, watch)?;
        in_whole_stages(&mut outcome, begun);
        out = Some(match out {
            None => outcome,
            Some(all) => all.followed_by(outcome),
        });
        let all = out.as_mut().expect("just put there");
        let (Some(why), Some(known)) = (worn, last) else {
            break;
        };
        begun = all.history.last().map_or(begun, |h| h.at);
        let stand = Stand {
            born: known.born.clone(),
            ..Stand::default()
        };
        let was = Ready::standing(study, stand, watch.memory, watch.stopped)?;
        match right(&was, &known, study, watch)? {
            Some((next, changed, told)) => {
                if why == Why::Stuck && study.keep == Keep::Ends && begun.part < 1.0 {
                    // Its last state was kept as that of the end. That of a
                    // whole stage stays.
                    all.kept.pop();
                }
                righted.push(Righted {
                    history: all.history.len() - 1,
                    at: begun,
                    why,
                    ..told
                });
                ready = next;
                state = Some(changed);
                (wait, eases) = (how.steps, true);
            }
            // Nothing gets better, so nothing helps a run that is stuck.
            None if why == Why::Stuck => break,
            None => {
                ready = was;
                state = Some(known);
                (wait, eases) = (2 * wait.max(1), false);
            }
        }
    }
    let mut out = out.expect("a run has a first leg");
    out.righted = righted;
    Ok(out)
}

/// The steps of a leg that began in the middle of a stage tell how far they
/// came in what was left of it: as parts of the whole stage.
fn in_whole_stages(outcome: &mut Outcome, begun: Reached) {
    let whole = |at: &mut Reached| {
        if at.stage == begun.stage {
            at.part = match at.part {
                1.0 => 1.0,
                part => begun.part + (1.0 - begun.part) * part,
            };
        }
    };
    (outcome.history.iter_mut().skip(1)).for_each(|h| whole(&mut h.at));
    if let Ending::Limit(limit) = &mut outcome.ending {
        whole(&mut limit.at);
    }
}

impl Ready<'_> {
    /// The nodes of body `b` that must stay: those something holds, joins or
    /// watches.
    fn stays(&self, b: usize) -> Vec<bool> {
        let own = self.layout.of_body(b);
        let mut out = vec![false; own.len() / 3];
        let mut stay = |freedom: usize| {
            if own.contains(&freedom) {
                out[(freedom - own.start) / 3] = true;
            }
        };
        for equation in &self.constraints.equations {
            equation.terms.iter().for_each(|t| stay(t.0));
            equation.dependent.into_iter().for_each(&mut stay);
        }
        let joints = self
            .joints
            .groups()
            .chain(self.meeting().touching.groups().collect::<Vec<_>>());
        joints.flatten().for_each(|f| stay(f as usize));
        for (i, j, _) in &self.study.model.bodies[b].beds.terms {
            [i, j]
                .into_iter()
                .for_each(|n| stay(own.start + 3 * *n as usize));
        }
        for w in self.study.watched.iter().filter(|w| w.body == b) {
            stay(own.start + 3 * w.node as usize);
        }
        out
    }
}

/// The model with the elements of its bodies put right, standing where `known`
/// stands, and what is told of it. `None`: nothing gets better.
#[allow(clippy::type_complexity)]
fn right<'s>(
    was: &Ready,
    known: &Paused,
    study: &'s Study<'s>,
    watch: &Watch,
) -> Result<Option<(Ready<'s>, Paused, Righted)>, NonlinearError> {
    let bodies = study.model.bodies.len();
    if !known.met.is_empty() {
        let mut unread = known.past.clone();
        was.meet_again(&known.met, &mut unread, false)?;
    }
    let mut u = known.u.clone();
    let mut memories = known.memories.clone();
    let mut born = known.born.clone();
    born.from.resize(bodies, Vec::new());
    born.ratios.resize(bodies, Vec::new());
    let mut nodes = 0;
    let mut worst = [f64::INFINITY; 2];
    let mut strain = [0.0; 2];
    for (b, solid) in was.solids.iter().enumerate() {
        if !can_be_carried(&solid.law) {
            continue;
        }
        let own = was.layout.of_body(b);
        let here = moved_by(&was.meshes[b], &known.u[own.clone()]);
        let Some(places) = put_right(&here, &was.stays(b)) else {
            continue;
        };
        let there = Mesh {
            nodes: places,
            ..here.clone()
        };
        // Bent elements may have no volume at a point although their corners
        // are good: then this body stays as it is.
        let Ok(new) = Solid::new(solid.first, &there, solid.law.clone()) else {
            continue;
        };
        let free = was.free_strain(&known.factors, b);
        let Ok(swelling) = solid.swell(&known.u, &free, true) else {
            continue;
        };
        let from = (solid, &known.u[..], &swelling);
        let Some(carried) = carry::carry(from, &memories[b], &new, [&here, &there]) else {
            continue;
        };
        nodes += (here.nodes.iter().zip(&there.nodes))
            .filter(|(a, b)| a != b)
            .count();
        let shapes = Shapes::of(&here);
        for (w, mesh) in worst.iter_mut().zip([&here, &there]) {
            *w = w.min(shapes.worst(mesh, &mesh.nodes));
        }
        (0..2).for_each(|k| strain[k] += carried.strain[k]);
        let drawn = &was.meshes[b].nodes;
        for ((u, x), at) in (u[own.clone()].chunks_exact_mut(3))
            .zip(drawn)
            .zip(&there.nodes)
        {
            (0..3).for_each(|k| u[k] = at[k] - x[k]);
        }
        born.from[b] = u[own].to_vec();
        born.ratios[b] = carried.ratios;
        memories[b] = carried.memory;
    }
    if nodes == 0 {
        return Ok(None);
    }
    let factors = Factors {
        comes: 0.0,
        pulling: None,
        ..known.factors.clone()
    };
    (born.base, born.moved) = (u.clone(), factors.moved);
    let stand = Stand {
        born,
        ..Stand::default()
    };
    let ready = Ready::standing(study, stand, watch.memory, watch.stopped)?;
    let now = Now {
        factors,
        u,
        memories,
        past: known.past.clone(),
    };
    let (ready, changed, left) = take_over(was, known, ready, now, watch)?;
    let told = Righted {
        history: 0,
        at: Reached {
            stage: 0,
            part: 0.0,
        },
        why: Why::Stuck,
        nodes,
        worst,
        left,
        strain,
    };
    Ok(Some((ready, changed, told)))
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! From one leg to the next: what leaves is taken away at once and a push
//! that fades stands for it, what comes rides along with the parts it is
//! joined to and is without stress in the shape it has then. Design:
//! `docs/design/nonlinear.md`, "Things that come and go".

use super::element::Ask;
use super::forces::{Factors, Memories};
use super::joints::Past;
use super::matrix::{Equations, Square};
use super::newton::{norm, State};
use super::plastic::Memory;
use super::record::Book;
use super::setup::{freedoms, Ready};
use super::solid::Solid;
use super::standing::{legs, study_of, Born, Stand, There};
use super::steps::{walk, Leg};
use super::warming::FreeStrain;
use super::{Law, NonlinearError, Outcome, Paused, Study, Watch};
use kangal_linsolve::Csr;
use std::collections::BTreeMap;

/// How firmly a body that rides along keeps to what it is joined to, and how
/// weakly to its place, against its own stiffness.
const FIRM: f64 = 1e4;
const FAINT: f64 = 1e-9;
/// The lateral shape of a body that only rides along.
const POISSON: f64 = 0.3;

/// [`super::run_on`] for a study in which things come and go.
pub(super) fn run(
    study: &Study,
    from: Option<&Paused>,
    watch: &mut Watch,
) -> Result<Outcome, NonlinearError> {
    let meshes = study.model.closed_meshes()?;
    let mut whole = study.model.clone();
    for (body, mesh) in whole.bodies.iter_mut().zip(meshes) {
        body.mesh = mesh;
    }
    let legs = legs(study);
    let done = from.map_or(0, |p| p.stages);
    if done > study.stages.len() {
        return Err(NonlinearError::Input("more stages are done than there are"));
    }
    // The leg the kept state stands in, also at its very end: what is there in
    // the next one changes from here as in a run that does not stop.
    let first = legs.iter().position(|l| done <= l.end).unwrap_or(0);
    let mut state = from.cloned();
    let mut out: Option<Outcome> = None;
    let mut asked = None;
    for (n, leg) in legs.iter().enumerate().skip(first) {
        let there = &study.there[study.stages[leg.start].there];
        let model = there.model(&whole);
        let own = study_of(study, there, &model);
        let ready = if n == first {
            let born = state
                .as_ref()
                .map_or_else(Born::default, |s| s.born.clone());
            let stand = Stand::of(there, &whole, born);
            let ready = Ready::standing(&own, stand, watch.memory, watch.stopped)?;
            if state.is_none() {
                ready.refuse_loose(watch.stopped)?;
            }
            ready
        } else {
            let before = &study.there[study.stages[legs[n - 1].start].there];
            let known = state.as_ref().ok_or(NonlinearError::Loose)?;
            let was = before.model(&whole);
            let was_study = study_of(study, before, &was);
            let stand = Stand::of(before, &whole, known.born.clone());
            let was = Ready::standing(&was_study, stand, watch.memory, watch.stopped)?;
            let (ready, changed) = change(&was, known, &own, (there, &whole), watch)?;
            state = Some(changed);
            ready
        };
        let part = Leg {
            until: leg.end,
            from: state.as_ref(),
            eye: None,
            eases: false,
        };
        let mut found = walk(ready, part, watch)?;
        asked = found.outcome.paused.take().or(asked);
        let over = !matches!(found.outcome.ending, super::Ending::Complete);
        state = found.last;
        out = Some(match out {
            None => found.outcome,
            Some(all) => all.followed_by(found.outcome),
        });
        if over {
            break;
        }
    }
    let mut out = out.ok_or(NonlinearError::Input("a study needs a stage"))?;
    out.paused = asked;
    Ok(out)
}

impl Outcome {
    /// With the steps of `next`, whose first entry is the last of these.
    pub(super) fn followed_by(mut self, next: Outcome) -> Outcome {
        let more = self.history.len();
        self.history.extend(next.history.into_iter().skip(1));
        for mut kept in next.kept {
            if kept.history > 0 {
                kept.history += more - 1;
                self.kept.push(kept);
            }
        }
        self.ending = next.ending;
        self
    }
}

/// The model of the next leg in the state the last one ended in.
fn change<'s>(
    was: &Ready,
    known: &Paused,
    study: &'s Study<'s>,
    (there, whole): (&There, &crate::coupling::Model),
    watch: &Watch,
) -> Result<(Ready<'s>, Paused), NonlinearError> {
    let mut past = known.past.clone();
    if !known.met.is_empty() {
        was.meet_again(&known.met, &mut past, false)?;
        // As it was kept: only the places are wanted.
        past = known.past.clone();
    }
    let mut stand = Stand::of(there, whole, known.born.clone());
    let bodies = study.model.bodies.len();
    let come: Vec<usize> = (0..bodies)
        .filter(|&b| was.stand.is_asleep(b) && !stand.is_asleep(b))
        .collect();
    let gone: Vec<usize> = (0..bodies)
        .filter(|&b| !was.stand.is_asleep(b) && stand.is_asleep(b))
        .collect();

    let mut u = known.u.clone();
    stand.born.from.resize(bodies, Vec::new());
    stand.born.cold.resize(bodies, FreeStrain::default());
    for &b in &gone {
        (stand.born.from[b], stand.born.cold[b]) = (Vec::new(), FreeStrain::default());
    }
    if !come.is_empty() {
        // The equations tell what it is joined to; it stands as drawn in them.
        for &b in &come {
            stand.born.from[b] = Vec::new();
        }
        let drawn = Ready::standing(study, stand.clone(), watch.memory, watch.stopped)?;
        drawn.ride_along(&come, &mut u, watch)?;
    }
    stand.rising = vec![false; bodies];
    stand.first_cold = vec![None; bodies];
    let factors = Factors {
        comes: 0.0,
        pulling: None,
        ..known.factors.clone()
    };
    let layout = &was.layout;
    for &b in &come {
        stand.rising[b] = true;
        stand.born.from[b] = u[layout.of_body(b)].to_vec();
    }
    (stand.born.base, stand.born.moved) = (u.clone(), factors.moved);

    let mut ready = Ready::standing(study, stand, watch.memory, watch.stopped)?;
    for &b in &come {
        // Asked before there is anything it is counted from.
        let now = ready.wanted(&factors, b);
        ready.stand.born.cold[b] = match there.free_at.get(b).copied().flatten() {
            Some(at) => FreeStrain::even(at),
            None => now.clone(),
        };
        ready.stand.first_cold[b] = Some(now);
    }

    let mut memories = known.memories.clone();
    for &b in come.iter().chain(&gone) {
        memories[b].fill(Memory::NEW);
    }
    let now = Now {
        factors,
        u,
        memories,
        past,
    };
    let (ready, changed, _) = take_over(was, known, ready, now, watch)?;
    Ok((ready, changed))
}

/// Where a model that has changed begins.
pub(super) struct Now {
    pub factors: Factors,
    pub u: Vec<f64>,
    pub memories: Memories,
    pub past: Past,
}

/// Puts the changed model `ready` where `known` stood: the faces meet, and what
/// is out of balance becomes a push that fades. Tells that push against the
/// forces that strain the elements.
pub(super) fn take_over<'s>(
    was: &Ready,
    known: &Paused,
    mut ready: Ready<'s>,
    now: Now,
    watch: &Watch,
) -> Result<(Ready<'s>, Paused, f64), NonlinearError> {
    let Now {
        factors,
        u,
        memories,
        mut past,
    } = now;
    let old = was.meeting();
    let mut unread = ready.untouched_joints();
    let met = if ready.study.large && !old.touching.is_empty_for_good() {
        ready.meet_again(&u, &mut unread, false)?;
        u.clone()
    } else {
        Vec::new()
    };
    let meeting = ready.meeting();
    meeting.touching.take_over(&old.touching, &mut past, &u);

    let ask = Ask {
        large: ready.study.large,
        stiffness: false,
        stressed: true,
        hours: 0.0,
    };
    let turned = |_| NonlinearError::Input("a body is turned inside out where something comes");
    let old_factors = Factors {
        comes: 1.0,
        ..factors.clone()
    };
    let before = was
        .forces(
            &known.u,
            &old_factors,
            &known.memories,
            &known.past,
            ask,
            None,
        )
        .map_err(turned)?;
    let after = ready
        .forces(&u, &factors, &memories, &past, ask, None)
        .map_err(turned)?;
    // What is out of balance now is what the things that left have carried.
    let equations = ready.equations();
    let left = equations.gather(&after.left());
    let mut push = vec![0.0; u.len()];
    for (&at, left) in ready.transform.free.iter().zip(&left) {
        push[at] = -left;
    }
    let most = norm(&after.inner).max(f64::MIN_POSITIVE);
    let out_of_balance = norm(&push) / most;
    let state = State {
        factors: factors.clone(),
        q: vec![0.0; equations.unknowns()],
        u,
        memories,
        past,
    };
    let kept = |r: &Ready, own: &State, elastic: f64| elastic + r.plastic_work(own);
    let old_state = State {
        factors: old_factors,
        q: Vec::new(),
        u: known.u.clone(),
        memories: known.memories.clone(),
        past: known.past.clone(),
    };
    // The energy in what left goes with it.
    let lost = kept(&ready, &state, after.energies.elastic)
        - kept(was, &old_state, before.energies.elastic);
    ready.stand.push = push;
    let after = ready
        .forces(&state.u, &factors, &state.memories, &state.past, ask, None)
        .map_err(turned)?;
    ready.refuse_loose_at(&state, watch.stopped)?;
    let split = ready.split(&after);
    let changed = Paused {
        stages: known.stages,
        factors,
        q: state.q,
        u: state.u,
        memories: state.memories,
        past: state.past,
        met,
        scale: known.scale,
        book: Book {
            supports: split.supports,
            holding: split.holding,
            beds: after.beds,
            inner: after.inner,
            heat: after.energies.heat,
            work: known.book.work + lost,
            most_work: known.book.most_work,
        },
        calm: known.calm,
        born: ready.stand.born.clone(),
    };
    Ok((ready, changed, out_of_balance))
}

impl Ready<'_> {
    /// Leads the bodies `come` to where the parts they are joined to have
    /// moved: as elastic bodies with no other force on them. Their part of `u`
    /// is written anew.
    fn ride_along(
        &self,
        come: &[usize],
        u: &mut [f64],
        watch: &Watch,
    ) -> Result<(), NonlinearError> {
        // The freedoms of these bodies one after the other.
        let mut number: BTreeMap<usize, u32> = BTreeMap::new();
        for &b in come {
            for f in self.layout.of_body(b) {
                let next = number.len() as u32;
                number.insert(f, next);
            }
        }
        let count = number.len();
        let own: Vec<Solid> = come
            .iter()
            .map(|&b| {
                let law = Law::Elastic {
                    young: self.solids[b].law.young(),
                    poisson: POISSON,
                };
                let first = number[&self.layout.of_body(b).start] as usize / 3;
                Solid::new(first, &self.meshes[b], law).map_err(|error| NonlinearError::Body {
                    body: self.study.model.bodies[b].name.clone(),
                    error,
                })
            })
            .collect::<Result<_, _>>()?;
        // The equations it stands in, those of its supports too: what it
        // shares with the others, and where these have moved.
        let mut rows: Vec<(Vec<(u32, f64)>, f64)> = Vec::new();
        for equation in &self.constraints.equations {
            let size = (equation.terms.iter()).fold(0.0f64, |m, t| m.max(t.1.abs()));
            let mut wanted = 0.0;
            let mut terms = Vec::new();
            for &(f, c) in &equation.terms {
                match number.get(&f) {
                    Some(&at) => terms.push((at, c / size)),
                    None => wanted -= c / size * u[f],
                }
            }
            if !terms.is_empty() {
                rows.push((terms, wanted));
            }
        }
        let elements = own
            .iter()
            .flat_map(|s| (0..s.elements()).map(move |e| freedoms(s.first, s.element(e))));
        let joined = (rows.iter()).map(|r| r.0.iter().map(|t| t.0).collect::<Vec<u32>>());
        let equations = Equations::new(&unit(count), elements.chain(joined), self.memory)?;
        let mut k = equations.zero();
        let still = vec![0.0; count];
        let ask = Ask {
            large: false,
            stiffness: true,
            stressed: false,
            hours: 0.0,
        };
        let mut most = 0.0f64;
        for solid in &own {
            let swelling = (solid.swell(&still, &FreeStrain::default(), false))
                .expect("only large ones turn over");
            let new = vec![Memory::NEW; solid.count()];
            for e in 0..solid.elements() {
                let answer = solid.answer(e, &still, &swelling, &new, ask);
                most = answer.stiffness.iter().fold(most, |m, v| m.max(v.abs()));
                let at = freedoms(solid.first, solid.element(e));
                equations.add(&mut k, &at, &answer.stiffness);
            }
        }
        let mut force = vec![0.0; count];
        for (terms, wanted) in rows {
            for &(i, c) in &terms {
                force[i as usize] += FIRM * most * c * wanted;
            }
            let factor = FIRM * most;
            equations.add_square(&mut k, &Square { terms, factor });
        }
        for i in 0..count as u32 {
            equations.add(&mut k, &[i], &[FAINT * most]);
        }
        let found = equations.factor(&k, watch.stopped)?.solve(&force)?;
        for (f, at) in number {
            u[f] = found[at as usize];
        }
        Ok(())
    }
}

/// Every freedom an unknown of its own.
fn unit(count: usize) -> Csr {
    Csr {
        nrows: count,
        ncols: count,
        indptr: (0..=count).collect(),
        indices: (0..count as u32).collect(),
        vals: vec![1.0; count],
    }
}

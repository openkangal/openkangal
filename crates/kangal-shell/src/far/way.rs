// SPDX-License-Identifier: AGPL-3.0-or-later
//! Step by step to the whole loads: balance by Newton's rounds, with steps that
//! follow how hard that is. Where the load cannot grow any more, the unknown that
//! moves most is led and the load is found (docs/design/shells-and-beams.md,
//! "Bent far").

use super::made::{Fault, Look, Made, State};
use super::result::{FarPoint, FarState};
use super::turn::turn;
use super::{Bent, Early, Far};
use crate::model::{Model, ShellError};
use crate::system::{Assembly, Unknowns};
use glam::DVec3;
use kangal_linsolve::{Analysis, Cholesky, Csr, SolveError};

/// The remainder over the forces that counts as balance.
const BALANCED: f64 = 1e-6;
/// Rounding of the forces inside.
const ROUNDING: f64 = 1e-11;
const ROUNDS: usize = 25;
/// A step balanced in so many rounds may be followed by a longer one.
const EASY: usize = 6;
const GROWTH: f64 = 1.5;
const CUT: f64 = 0.3;
const CUTS: usize = 10;
/// The load has fallen when it is less by this part than the largest one. Where a
/// model leaves its way the load found goes up and down by rounding alone.
const FALL: f64 = 1e-4;
/// Balance is found far away too, on the other side of a load that nothing carries.
/// Where a step goes so many times as far as the one before, it is such a jump.
const JUMP: f64 = 8.0;
/// No point turns further in a round, radians.
const TURN: f64 = 0.5;
/// Nor does one go further, as a part of the size of the whole: what hangs slack
/// would go anywhere.
const WAY: f64 = 0.2;
/// Rounds towards the softest motion.
const TURNS: usize = 30;
/// Loads that do so small a part of the most work they could do on a motion do not
/// push that way.
const UNSEEN: f64 = 1e-4;
/// The spring at the unknown that is led, over its own stiffness.
const SPRING: f64 = 1.0;

pub(super) struct Way<'a> {
    made: &'a Made<'a>,
    far: &'a Far,
    /// The model with its points where they are, for what follows others.
    now: Model,
    unknowns: Unknowns,
    /// What the held values bring for the whole loads.
    held: Vec<f64>,
    size: f64,
    stopped: &'a dyn Fn() -> bool,
}

enum Failure {
    Fault(Fault),
    NoBalance(f64),
    /// The equations are not those of something that stands by itself.
    Soft,
}

impl From<Fault> for Failure {
    fn from(f: Fault) -> Failure {
        Failure::Fault(f)
    }
}

/// An unknown that is led by `go` in this step while the load is found.
#[derive(Clone, Copy)]
struct Led {
    unknown: usize,
    go: f64,
}

struct Balanced {
    state: State,
    look: Look,
    /// The motion of the free unknowns in the step.
    step: Vec<f64>,
    rounds: usize,
}

fn norm(v: &[f64]) -> f64 {
    v.iter().map(|v| v * v).sum::<f64>().sqrt()
}

fn dot(a: &[f64], b: &[f64]) -> f64 {
    a.iter().zip(b).map(|(a, b)| a * b).sum()
}

impl<'a> Way<'a> {
    pub fn new(
        made: &'a Made<'a>,
        far: &'a Far,
        stopped: &'a dyn Fn() -> bool,
    ) -> Result<Way<'a>, ShellError> {
        let now = made.model.clone();
        let unknowns = Unknowns::new(&now)?;
        let held = unknowns.spread(&vec![0.0; unknowns.free], true);
        // From corner to corner of a box around it.
        let points = &made.model.points;
        let far_corner = |start: f64, more: fn(DVec3, DVec3) -> DVec3| {
            points.iter().copied().fold(DVec3::splat(start), more)
        };
        let size = far_corner(f64::NEG_INFINITY, DVec3::max)
            .distance(far_corner(f64::INFINITY, DVec3::min));
        Ok(Way {
            made,
            size,
            far,
            now,
            unknowns,
            held,
            stopped,
        })
    }

    /// Ways of the unknowns with the points where `s` has them.
    fn place(&mut self, s: &State) -> Result<(), Failure> {
        if self.now.links.is_empty() {
            return Ok(());
        }
        self.now.points.clone_from(&s.x);
        let model = |e| Failure::Fault(Fault::Model(e));
        self.unknowns = Unknowns::new(&self.now).map_err(model)?;
        self.held = (self.unknowns).spread(&vec![0.0; self.unknowns.free], true);
        Ok(())
    }

    /// `s` after a motion of the free unknowns and `more` of the loads.
    fn moved(&self, s: &State, free: &[f64], more: f64) -> State {
        let mut whole = self.unknowns.spread(free, false);
        for (w, held) in whole.iter_mut().zip(&self.held) {
            *w += more * held;
        }
        let mut out = s.clone();
        let points = out.x.iter_mut().zip(&mut out.turns);
        for ((x, t), own) in points.zip(whole.chunks_exact(6)) {
            *x += DVec3::from_slice(own);
            *t = (turn(DVec3::from_slice(&own[3..])) * *t).normalize();
        }
        let rates = &whole[self.made.model.first_rate()..];
        out.rates.iter_mut().zip(rates).for_each(|(r, d)| *r += d);
        out.part += more;
        self.made.follow(&mut out);
        out
    }

    fn factor(&self, look: &Look, led: Option<Led>) -> Result<(Cholesky, f64), Failure> {
        let own = self.stiffness(look, led, 0.0)?;
        Ok((self.factored(&own.0)?, own.2))
    }

    /// The stiffness with `more` of its diagonal, that diagonal before, and the
    /// spring at the unknown that is led.
    fn stiffness(
        &self,
        look: &Look,
        led: Option<Led>,
        more: f64,
    ) -> Result<(Csr, Vec<f64>, f64), Failure> {
        let mut assembly = Assembly::new(&self.unknowns);
        for (places, matrix) in &look.matrices {
            assembly.add(places, matrix);
        }
        for n in 0..self.unknowns.free {
            assembly.touch(n);
        }
        let mut k = assembly.finish();
        let mut spring = 0.0;
        let mut diagonal = Vec::with_capacity(self.unknowns.free);
        for n in 0..self.unknowns.free {
            let Some(at) = k.position(n, n) else {
                return Err(Failure::Soft);
            };
            if k.vals[at] == 0.0 {
                // Nothing resists and nothing uses it.
                k.vals[at] = 1.0;
            }
            let own = k.vals[at].abs();
            diagonal.push(own);
            k.vals[at] += more * own;
            if led.is_some_and(|l| l.unknown == n) {
                spring = SPRING * own;
                k.vals[at] += spring;
            }
        }
        Ok((k, diagonal, spring))
    }

    fn factored(&self, k: &Csr) -> Result<Cholesky, Failure> {
        let wrong = |e: SolveError| match e {
            SolveError::NotPositiveDefinite | SolveError::BadDiagonal => Failure::Soft,
            e => Failure::Fault(Fault::Model(ShellError::Solve(e))),
        };
        let analysis = Analysis::of(k).map_err(wrong)?;
        analysis.factor(k, self.stopped).map_err(wrong)
    }

    /// The motion the model resists least in a state, where the loads do not push
    /// that way at all: there it can leave its way to either side.
    fn aside(&self, look: &Look, lead: &[f64]) -> Option<Vec<f64>> {
        // Already a little past it, some more of the diagonal helps.
        let more = [0.0, 1e-10, 1e-8, 1e-6, 1e-4, 1e-2];
        let (factor, diagonal) = more.into_iter().find_map(|more| {
            let (k, diagonal, _) = self.stiffness(look, None, more).ok()?;
            Some((self.factored(&k).ok()?, diagonal))
        })?;
        let size = |v: &[f64]| {
            let all = v.iter().zip(&diagonal);
            all.map(|(v, d)| v * v * d).sum::<f64>().sqrt()
        };
        // Any motion that is alike to none, turned towards the softest one.
        let any = diagonal.iter().enumerate();
        let mut way: Vec<f64> = any
            .map(|(n, d)| (1.0 + 2.3 * n as f64).sin() / d.sqrt())
            .collect();
        for _ in 0..TURNS {
            let by = 1.0 / size(&way);
            let side: Vec<f64> = way.iter().zip(&diagonal).map(|(v, d)| v * d * by).collect();
            way = self.solve(&factor, &side).ok()?;
        }
        let push: f64 = lead.iter().zip(&diagonal).map(|(l, d)| l * l / d).sum();
        let seen = dot(lead, &way).abs() / (push.sqrt() * size(&way));
        (seen < UNSEEN).then_some(way)
    }

    /// How the remainder grows with the part of the loads.
    fn lead(&self, look: &Look) -> Vec<f64> {
        let mut out = look.lead.clone();
        if self.held.iter().any(|v| *v != 0.0) {
            for (places, matrix) in &look.matrices {
                for (r, row) in places.iter().zip(matrix.chunks_exact(places.len())) {
                    let own = row.iter().zip(places);
                    out[*r] -= own.map(|(k, c)| k * self.held[*c]).sum::<f64>();
                }
            }
        }
        self.unknowns.gather(&out)
    }

    /// What is out of balance, over the forces that act.
    fn left(&self, look: &Look) -> (Vec<f64>, f64) {
        let net: Vec<f64> = (look.outer.iter().zip(&look.inner))
            .map(|(o, i)| o - i)
            .collect();
        let left = self.unknowns.gather(&net);
        let acting = norm(&look.outer) + norm(&self.unknowns.on_supports(&net));
        let floor = (ROUNDING * look.size + look.rough) / BALANCED;
        let over = norm(&left) / (acting + floor).max(f64::MIN_POSITIVE);
        (left, over)
    }

    /// The part of a motion that turns nothing further than allowed.
    fn share(&self, free: &[f64]) -> f64 {
        let whole = self.unknowns.spread(free, false);
        let points = whole[..6 * self.made.model.points.len()].chunks_exact(6);
        let mut by = 1.0f64;
        for p in points {
            let [way, turn] = [&p[..3], &p[3..]].map(|v| DVec3::from_slice(v).length());
            if turn > TURN {
                by = by.min(TURN / turn);
            }
            if way > WAY * self.size {
                by = by.min(WAY * self.size / way);
            }
        }
        by
    }

    fn solve(&self, factor: &Cholesky, side: &[f64]) -> Result<Vec<f64>, Failure> {
        let out = factor.solve(side).map_err(|_| Failure::Soft)?;
        match out.iter().all(|v| v.is_finite()) {
            true => Ok(out),
            false => Err(Failure::Soft),
        }
    }

    /// Balance with `more` of the loads from `start`; with an unknown led, `more` is
    /// only where the search begins. `aside` is a motion that the search starts with.
    fn balance(
        &mut self,
        start: &State,
        kept: &[f64],
        more: f64,
        led: Option<Led>,
        aside: Option<&[f64]>,
    ) -> Result<Balanced, Failure> {
        self.place(start)?;
        let mut state = start.clone();
        if self.unknowns.free == 0 {
            // Only ropes between places that are held.
            let state = self.moved(start, &[], more);
            return Ok(Balanced {
                look: self.made.look(&self.unknowns, &state, kept)?,
                state,
                step: Vec::new(),
                rounds: 1,
            });
        }
        let mut step = vec![0.0; self.unknowns.free];
        if let Some(aside) = aside {
            state = self.moved(start, aside, 0.0);
            self.place(&state)?;
            step.copy_from_slice(aside);
        }
        let mut look = self.made.look(&self.unknowns, &state, kept)?;
        let (mut left, mut over) = self.left(&look);
        for round in 1..=ROUNDS {
            if (self.stopped)() {
                let stopped = ShellError::Solve(SolveError::Stopped);
                return Err(Failure::Fault(Fault::Model(stopped)));
            }
            let (factor, spring) = self.factor(&look, led)?;
            let to_go = start.part + more - state.part;
            let mut side = left.clone();
            let mut go;
            let mut adds = 0.0;
            match led {
                None => {
                    if round == 1 {
                        adds = to_go;
                        let lead = self.lead(&look);
                        side.iter_mut().zip(&lead).for_each(|(s, l)| *s += adds * l);
                    }
                    go = self.solve(&factor, &side)?;
                }
                Some(led) => {
                    let i = led.unknown;
                    let mut unit = vec![0.0; left.len()];
                    unit[i] = spring;
                    let a = self.solve(&factor, &left)?;
                    let b = self.solve(&factor, &self.lead(&look))?;
                    let d = self.solve(&factor, &unit)?;
                    let own = led.go - step[i];
                    adds = ((1.0 - d[i]) * own - a[i]) / b[i];
                    if !adds.is_finite() {
                        return Err(Failure::Soft);
                    }
                    go = (a.iter().zip(&b).zip(&d))
                        .map(|((a, b), d)| a + adds * b + own * d)
                        .collect();
                }
            }
            let mut by = self.share(&go);
            if led.is_some() && by < 1.0 {
                // The constraint would be missed: a shorter step has to do.
                return Err(Failure::NoBalance(over));
            }
            let work = dot(&side, &go);
            let mut tried = 0;
            // The share before the place where the work of what is left is none, and
            // the one after it, each with its work.
            let mut low = (0.0, work);
            let mut high: Option<(f64, f64)> = None;
            let (next, seen, rest, now) = loop {
                let own: Vec<f64> = go.iter().map(|v| by * v).collect();
                let next = self.moved(&state, &own, adds);
                // Forces on what follows others go over the arms as they are now.
                self.place(&next)?;
                let seen = self.made.look(&self.unknowns, &next, kept)?;
                let (rest, now) = self.left(&seen);
                let after = dot(&rest, &go);
                tried += 1;
                let good = now <= BALANCED || after.abs() <= 0.8 * work.abs();
                if good || led.is_some() || tried > 4 || !after.is_finite() {
                    go = own;
                    break (next, seen, rest, now);
                }
                high = match high {
                    _ if after * work < 0.0 => Some((by, after)),
                    // The far end counts less each time it stays, or one that is much
                    // stiffer there keeps the shares small.
                    Some((far, end)) => {
                        low = (by, after);
                        Some((far, 0.5 * end))
                    }
                    None if after.abs() < work.abs() => {
                        go = own;
                        break (next, seen, rest, now);
                    }
                    None => None,
                };
                by = match high {
                    Some((far, end)) => {
                        let part = low.1 / (low.1 - end);
                        low.0 + (far - low.0) * part.clamp(0.1, 0.7)
                    }
                    None => 0.5 * by,
                };
                self.place(&state)?;
            };
            (state, look, left, over) = (next, seen, rest, now);
            step.iter_mut().zip(&go).for_each(|(s, g)| *s += g);
            if !over.is_finite() {
                // No number is told as none: it is as far off as can be.
                return Err(Failure::NoBalance(f64::INFINITY));
            }
            if over <= BALANCED {
                return Ok(Balanced {
                    state,
                    look,
                    step,
                    rounds: round,
                });
            }
        }
        Err(Failure::NoBalance(over))
    }

    /// The forces of the supports, and what is out of balance.
    fn record(&self, s: &State, look: &Look) -> FarPoint {
        let model = self.made.model;
        let mut most = 0.0f64;
        let mut place = 0;
        for (n, (x, drawn)) in s.x.iter().zip(&model.points).enumerate() {
            let far = x.distance(*drawn);
            if far > most {
                (most, place) = (far, n);
            }
        }
        FarPoint {
            part: s.part,
            moved: most,
            point: place as u32,
            energy: look.energy,
        }
    }

    fn state(&self, s: &State, look: &Look, kept: &[f64]) -> Result<FarState, ShellError> {
        FarState::new(self.made, &self.unknowns, s, look, kept)
    }

    /// Goes to the whole loads or as far as it can.
    pub fn follow(mut self, progress: &mut dyn FnMut(f64) -> bool) -> Result<Bent, ShellError> {
        let far = self.far;
        let mut state = self.made.start();
        self.made.follow(&mut state);
        let mut kept = vec![0.0; self.made.numbers()];
        let first = match self.made.look(&self.unknowns, &state, &kept) {
            Ok(look) => look,
            Err(Fault::Model(e)) => return Err(e),
            Err(Fault::Folded(n)) => return Err(ShellError::BadShell(n)),
            Err(Fault::Material(_)) => return Err(ShellError::Material),
        };
        // Ropes shorter than drawn pull before there is a load.
        let first = match self.left(&first).1 > BALANCED {
            false => first,
            true => match self.balance(&state, &kept, 0.0, None, None) {
                Ok(done) => {
                    state = done.state;
                    kept.clone_from(&done.look.keeps);
                    done.look
                }
                Err(Failure::Fault(Fault::Model(e))) => return Err(e),
                Err(Failure::Fault(Fault::Folded(n))) => return Err(ShellError::BadShell(n)),
                Err(Failure::Fault(Fault::Material(_))) => return Err(ShellError::Material),
                Err(Failure::NoBalance(left)) => {
                    return Err(ShellError::Solve(SolveError::NoConvergence(left)));
                }
                Err(Failure::Soft) => return Err(ShellError::NotHeld),
            },
        };
        let mut out = Bent {
            points: vec![self.record(&state, &first)],
            states: vec![self.state(&state, &first, &kept)?],
            early: None,
            peak: None,
        };
        let mut more = far.first.min(far.largest);
        let mut grow = 1.0f64;
        let mut cuts = 0;
        // The last step, once the load is found and not given.
        let mut led: Option<Vec<f64>> = None;
        // It leaves its way in this step, by this motion.
        let mut aside: Option<Vec<f64>> = None;
        let mut added = more;
        let mut every = 1;
        let mut taken = 0;
        let mut highest = 0.0f64;
        // How far the point that goes farthest went for the loads added.
        let mut rate: Option<f64> = None;
        while state.part < 1.0 - 1e-9 {
            if taken >= far.steps {
                out.early = Some(Early::GivesWay);
                break;
            }
            if !progress(state.part.clamp(0.0, 1.0)) {
                return Err(ShellError::Solve(SolveError::Stopped));
            }
            let lead = led.as_ref().map(|step| {
                let unknown = leader(step);
                Led {
                    unknown,
                    go: grow * step[unknown],
                }
            });
            let ask = match lead {
                Some(_) => grow * added,
                None => (grow * more).min(1.0 - state.part),
            };
            let kick = aside
                .as_ref()
                .map(|v| v.iter().map(|v| v * grow).collect::<Vec<f64>>());
            let found = self.balance(&state, &kept, ask, lead, kick.as_deref());
            let found = found.and_then(|done| {
                // A balance it would leave at the least push is none to go on from.
                if lead.is_none() && self.unknowns.free > 0 {
                    self.factor(&done.look, None)?;
                }
                let own = went(&state, &done.state);
                match rate.filter(|_| lead.is_none()) {
                    Some(rate) if own > JUMP * rate => Err(Failure::NoBalance(0.0)),
                    _ => Ok(done),
                }
            });
            let failed = match found {
                Ok(done) => {
                    let part = done.state.part - state.part;
                    if led.is_some() && done.state.part > 1.0 {
                        // Past the whole loads: from here to them with them given.
                        let last = 1.0 - state.part;
                        match self.balance(&state, &kept, last, None, None) {
                            Ok(end) => {
                                self.take(&mut out, &mut state, &mut kept, end, &mut every)?;
                                break;
                            }
                            Err(Failure::Fault(Fault::Model(e))) => return Err(e),
                            Err(_) => {}
                        }
                        // A state beyond them is no answer to them: go nearer first.
                        cuts += 1;
                        if cuts > CUTS {
                            out.early = Some(Early::NoBalance(f64::INFINITY));
                            break;
                        }
                        grow *= (0.9 * last / part).clamp(0.1, 0.9);
                        continue;
                    }
                    highest = kangal_field::larger(highest, state.part);
                    if done.state.part < highest * (1.0 - FALL) && out.peak.is_none() {
                        out.peak = Some(highest);
                    }
                    added = part;
                    aside = None;
                    rate = Some(went(&state, &done.state));
                    let easy = done.rounds <= EASY;
                    if led.is_some() {
                        led = Some(done.step.clone());
                        grow = if easy { GROWTH } else { 1.0 };
                        // The load may change no faster than when it is given.
                        if part.abs() * grow > far.largest {
                            grow = far.largest / part.abs();
                        }
                    } else {
                        more = ask * if easy { GROWTH } else { 1.0 };
                        more = more.min(far.largest);
                        grow = 1.0;
                    }
                    self.take(&mut out, &mut state, &mut kept, done, &mut every)?;
                    taken += 1;
                    cuts = 0;
                    continue;
                }
                Err(e) => e,
            };
            if let Failure::Fault(Fault::Model(e)) = failed {
                return Err(e);
            }
            cuts += 1;
            if cuts <= CUTS {
                grow *= CUT;
                // Soft or hard to balance: the load may be at its largest.
                if led.is_none() && cuts >= 3 && taken > 0 {
                    if let Some((step, leaves)) = self.onset(&state, &kept, &out) {
                        aside = leaves.then(|| step.clone());
                        added = if leaves { 0.0 } else { 0.1 * more };
                        led = Some(step);
                        grow = 1.0;
                        cuts = 0;
                    }
                }
                continue;
            }
            out.early = Some(match failed {
                Failure::Fault(Fault::Folded(n)) => Early::Folded(n),
                Failure::Fault(Fault::Material(why)) => Early::Material(why),
                Failure::Fault(Fault::Model(e)) => return Err(e),
                Failure::NoBalance(v) => Early::NoBalance(v),
                Failure::Soft if taken == 0 => return Err(ShellError::NotHeld),
                // The way back after it gave way may turn where one led unknown is not
                // enough; what is to be known is that it gave way.
                Failure::Soft if out.peak.is_some() => Early::GivesWay,
                Failure::Soft => Early::Loose,
            });
            break;
        }
        Ok(out)
    }

    /// A small motion with the load from `state` on, to lead the first unknown by.
    /// True: it is one to the side, which no load pushes to.
    fn onset(&mut self, state: &State, kept: &[f64], out: &Bent) -> Option<(Vec<f64>, bool)> {
        self.place(state).ok()?;
        let look = self.made.look(&self.unknowns, state, kept).ok()?;
        let lead = self.lead(&look);
        let aside = self.aside(&look, &lead);
        let leaves = aside.is_some();
        let mut step = match aside {
            Some(way) => way,
            None => self.with_loads(&look, &lead)?,
        };
        // As far as a tenth of what it moved up to here.
        let moved = out.points.last()?.moved;
        let whole = self.unknowns.spread(&step, false);
        let points = whole[..6 * self.made.model.points.len()].chunks_exact(6);
        let most = points
            .map(|p| DVec3::from_slice(p).length())
            .fold(0.0, kangal_field::larger);
        let by = 0.05 * moved / most;
        if !(by > 0.0 && by.is_finite()) {
            return None;
        }
        step.iter_mut().for_each(|v| *v *= by);
        Some((step, leaves))
    }

    /// The motion with the loads.
    fn with_loads(&self, look: &Look, lead: &[f64]) -> Option<Vec<f64>> {
        // At the largest load itself the equations are soft: any spring helps.
        let factor = match self.factor(look, None) {
            Ok(f) => f.0,
            Err(_) => {
                let most = (0..lead.len()).max_by(|a, b| lead[*a].abs().total_cmp(&lead[*b].abs()));
                let led = Led {
                    unknown: most?,
                    go: 0.0,
                };
                self.factor(look, Some(led)).ok()?.0
            }
        };
        self.solve(&factor, lead).ok()
    }

    fn take(
        &mut self,
        out: &mut Bent,
        state: &mut State,
        kept: &mut Vec<f64>,
        done: Balanced,
        every: &mut usize,
    ) -> Result<(), ShellError> {
        *state = done.state;
        kept.clone_from(&done.look.keeps);
        out.points.push(self.record(state, &done.look));
        let last = out.points.len() - 1;
        // The one kept before goes when it was only the last.
        if out.states.len() > 1 && (last - 1) % *every != 0 {
            out.states.pop();
        }
        out.states.push(self.state(state, &done.look, kept)?);
        if out.states.len() > self.far.kept.max(2) {
            // Every second one.
            *every *= 2;
            let count = out.states.len();
            let mut n = 0;
            out.states.retain(|_| {
                n += 1;
                (n - 1) % 2 == 0 || n == count
            });
        }
        Ok(())
    }
}

/// The farthest way of a point from one state to the other, over the loads added.
fn went(from: &State, to: &State) -> f64 {
    let ways = from.x.iter().zip(&to.x).map(|(a, b)| a.distance(*b));
    ways.fold(0.0, kangal_field::larger) / (to.part - from.part).abs().max(1e-12)
}

/// The unknown that moves most.
fn leader(step: &[f64]) -> usize {
    let all = step.iter().enumerate();
    all.max_by(|a, b| a.1.abs().total_cmp(&b.1.abs()))
        .map_or(0, |(i, _)| i)
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rounds of a steady flow, and one round of either kind.

use super::arriving::Arriving;
use super::edges::Edges;
use super::gentle;
use super::medium::Medium;
use super::momentum::{Forces, Momentum, FRICTION_RELAX};
use super::passing::Passing;
use super::pressure::{Earlier, Pressure, Response, LEAST_PULL};
use super::push::Push;
use super::reach::{self, Reach};
use super::settle::{eased, Settle};
use super::state::{mean_flow, mean_slope, Slopes, State};
use super::stirred::{Stirred, Within};
use super::zones::ZoneShares;
use crate::blades::Rotors;
use crate::burning::BurningField;
use crate::fluid::{follow, thin, Fluids, Now};
use crate::gases::{GasFields, Walls};
use crate::heat::{HeatField, Warm};
use crate::linear::Pattern;
use crate::read::{is_known, stands};
use crate::scheme::{Cells, Pace};
use crate::substance::{Around, Brings, SubstanceField};
use crate::unseen::Unseen;
use crate::{Case, FlowError, Heat, Mesh, Options, Round, Turbulence, Watch};
use glam::{DMat3, DVec3};
use kangal_field::larger;

/// How far the fastest fluid gets within a round, in cells.
const CELLS_A_ROUND: f64 = 6.0;
/// `Forces::straight`: third order on even cells.
pub(crate) const STRAIGHT: f64 = 1.0 / 3.0;
/// In turbulent flow, second order. A share of the mean lets the values in thin
/// free layers swing, and the model of the turbulence errs by more.
pub(crate) const STRAIGHT_TURBULENT: f64 = 0.0;
/// For temperatures that drive the flow and change with it.
const TOGETHER: Pace = Pace {
    relax: 0.7,
    follow: 1.0,
    stands: false,
};
/// The part of a new density that is taken in a round, of a steady flow and in time.
const DENSITY_RELAX: f64 = 0.5;
const DENSITY_IN_TIME: f64 = 0.8;
/// `Forces::rubs` where the viscosity follows the shear, and between walls under a force. A
/// hold grows with the viscosity: with more of it a thick middle between thin layers takes
/// thousands of rounds to gain its speed (docs/design/fluids-that-change.md).
const THINNED: f64 = 0.04;
const YIELDING: f64 = 0.016;
const THINNED_DRIVEN: f64 = 0.01;
/// `Response::least` must be no more than what is held back, or the pressure pushes slow
/// liquids too little for how easily they move, and they swing ever wider.
const YIELDING_PULL: f64 = 0.004;
const DRIVEN_PULL: f64 = 2e-4;
/// The viscosity stands when it changes by less than this in a round.
const STANDS: f64 = 1e-3;
/// Rounds for them alone, once the flow has settled.
const CARRIED_ROUNDS: usize = 2000;

pub(crate) struct Solver<'a> {
    pub case: &'a Case,
    pub options: Options,
    pub cells: Cells<'a>,
    pub edges: Edges,
    pub slopes: Slopes,
    pub zones: ZoneShares,
    pub rotors: Rotors,
    momentum: Momentum,
    pressure: Pressure,
    pub state: State,
    /// At the faces and on the boundary, molecular and turbulent.
    pub viscosity: Vec<f64>,
    pub viscosity_at: Vec<f64>,
    pub fluids: Fluids,
    pub medium: Medium,
    /// Of a gas in a closed room: its pressure over that at the start.
    pub pressed: Option<f64>,
    /// See `Forces::upstream`.
    upstream: Vec<f64>,
    /// The part of the gradient of the pressure that counts in each cell; empty: all.
    pub rises: Vec<f64>,
    pub heat: Option<HeatField<'a>>,
    pub burning: Option<BurningField>,
    pub substance: Option<SubstanceField>,
    pub gases: Option<GasFields>,
    pub age: Option<SubstanceField>,
    pub stirred: Option<Stirred>,
    /// Where the large eddies are followed: the small ones, and those that enter.
    pub unseen: Option<Unseen>,
    pub(super) arriving: Option<Arriving>,
    pub rounds: Vec<Round>,
    pub converged: bool,
    /// The part of a new velocity that is taken.
    relax: f64,
    /// How many times stronger than usual the new values are held back, 1 or more, and
    /// whether what the flow carries is that from upstream alone (`settle.rs`).
    pub(super) slower: f64,
    pub(super) rough: bool,
    driven: bool,
    /// By how much the viscosity that follows the shear changed in the last round.
    thinning: f64,
    /// The largest force and flow met so far, against which the residuals
    /// are measured, of each fluid.
    pub(crate) acting: Vec<f64>,
    pub(crate) passing: Vec<f64>,
}

/// The flow at an earlier step in time.
pub(crate) struct Before {
    pub state: State,
    /// The flow from the cells alone.
    pub mean: Vec<f64>,
    pub density: Vec<f64>,
    pub density_face: Vec<f64>,
}

/// The last steps in time, of which two count, and how much each weighs against the present one.
pub(crate) struct Past {
    pub states: Vec<Before>,
    pub step: f64,
    /// The length of the step before.
    pub before: f64,
}

/// Weights of the new value and of the `known` last ones, per second; the step before was
/// `before` long.
pub(crate) fn weights(known: usize, step: f64, before: f64) -> (f64, [f64; 2]) {
    if known < 2 {
        (1.0 / step, [1.0 / step, 0.0])
    } else {
        // With steps alike 1.5, 2 and -0.5.
        let ratio = step / before;
        let part = 1.0 + ratio;
        (
            (1.0 + 2.0 * ratio) / part / step,
            [part / step, -(ratio * ratio / part) / step],
        )
    }
}

impl Past {
    /// Weights of the new value and of the last ones, over the step: second
    /// order from the second step on.
    pub fn weights(&self) -> (f64, [f64; 2]) {
        weights(self.states.len(), self.step, self.before)
    }

    /// By how much the mass of each cell grows while it has this density, kg/s.
    fn grows(&self, density: &[f64], volume: &[f64]) -> Vec<f64> {
        let (new, old) = self.weights();
        let before = |i: usize| -> f64 {
            let all = self.states.iter().zip(old);
            all.map(|(b, w)| b.density[i] * w).sum()
        };
        (density.iter().zip(volume).enumerate())
            .map(|(i, (d, v))| (d * new - before(i)) * v)
            .collect()
    }
}

/// Between walls, driven by a force, a flow has only friction to settle against:
/// held back as others are it would take thousands of rounds.
fn is_driven(case: &Case, edges: &Edges) -> bool {
    case.drive != DVec3::ZERO && !edges.meets.iter().any(|m| m.is_opening())
}

impl<'a> Solver<'a> {
    pub fn new(mesh: &'a Mesh, case: &'a Case, mut options: Options) -> Result<Self, FlowError> {
        let cells = Cells::fluid(mesh);
        let edges = Edges::new(mesh, &cells, case)?;
        let pairs = cells.faces.iter().map(|f| (f.from, f.to));
        let pattern = Pattern::with_columns(cells.count(), pairs, &cells.flat.columns);
        let start = options.start.take().unwrap_or_default();
        let fluids = Fluids::new(&cells, &edges, case)?;
        let heat = (case.heat != Heat::None && case.burning.is_none())
            .then(|| HeatField::new(mesh, case, &edges, &start.temperature));
        let gases = (case.gases.as_ref()).map(|g| GasFields::new(&cells, &edges, g, &start.gases));
        let mut medium = Medium::of(&cells, &fluids);
        let mut pressed = None;
        if let (Some(h), true) = (&heat, fluids.is_warm()) {
            let now = Now {
                t: h.temperature(),
                at: h.at(),
                passes: None,
                lighter: gases.as_ref().and_then(GasFields::lighter),
            };
            pressed = follow(&fluids, &cells, &edges, &now, 1.0, &mut medium);
        }
        let burning = (case.burning.as_ref())
            .map(|b| BurningField::new(&cells, &edges, case, b, &start, &mut medium))
            .transpose()?;
        let slopes = Slopes::new(&cells, &edges);
        let driven = is_driven(case, &edges);
        let followed = match case.turbulence {
            Turbulence::Followed(f) => Some(f),
            _ => None,
        };
        let upstream = (options.upstream).or(followed.map(|_| gentle::USUAL));
        let mut state = State::at_rest(&cells, &edges, &medium);
        if let (Some(g), false) = (&gases, fluids.is_warm()) {
            let around = Around {
                cells: &cells,
                flow: &state,
                // Only what the gases weigh is asked for.
                passing: &Passing::default(),
                edges: &edges,
                medium: &Medium::of(&cells, &fluids),
                viscosity: &[],
            };
            g.follow(&around, &fluids, 1.0, &mut medium);
            // What enters weighs what the mixture does.
            state = State::at_rest(&cells, &edges, &medium);
        }
        state.begin(&cells, &edges, &slopes, &medium, &start);
        let rotors = Rotors::new(&cells, &case.rotors);
        if rotors.is_lost() {
            return Err(FlowError::BadInput(
                "a disc of blades, which lies where no fluid is",
            ));
        }
        // The age spreads as the fluid mixes with itself.
        let itself = case.fluid.viscosity / case.fluid.density;
        Ok(Solver {
            slopes,
            zones: ZoneShares::new(&cells, &case.zones),
            rotors,
            momentum: Momentum::new(&pattern),
            pressure: Pressure::new(&pattern),
            state,
            viscosity: medium.viscosity_face.clone(),
            viscosity_at: medium.viscosity_at.clone(),
            heat,
            substance: (case.substance).map(|spreads| SubstanceField::new(&cells, &edges, spreads)),
            gases,
            age: (case.age).then(|| SubstanceField::new(&cells, &edges, itself)),
            unseen: followed.map(|f| Unseen::new(f.small, cells.count())),
            arriving: followed.and_then(|f| Some(Arriving::new(&cells, &edges, &f, f.enters?))),
            stirred: (case.turbulence.is_averaged())
                .then(|| Stirred::new(&cells, &edges, case, &medium, start)),
            medium,
            burning,
            rounds: Vec::new(),
            converged: false,
            relax: if driven {
                1.0 - 0.1 * (1.0 - options.relax)
            } else {
                options.relax
            },
            slower: 1.0,
            rough: false,
            driven,
            thinning: 0.0,
            acting: vec![f64::MIN_POSITIVE; fluids.kinds.len()],
            passing: vec![f64::MIN_POSITIVE; fluids.kinds.len()],
            fluids,
            pressed,
            upstream: upstream.map_or(Vec::new(), |part| gentle::parts(&cells, &edges, part)),
            rises: Vec::new(),
            case,
            options,
            cells,
            edges,
        })
    }

    /// The temperature that is computed, of whichever kind.
    pub fn warmth(&self) -> Option<&dyn Warm> {
        match (&self.heat, &self.burning) {
            (_, Some(b)) => Some(b),
            (Some(h), None) => Some(h),
            (None, None) => None,
        }
    }

    pub fn burns(&self) -> crate::burning::Moves<'_> {
        crate::burning::Moves {
            state: &self.state,
            edges: &self.edges,
            passing: self.passing(),
            cells: &self.cells,
            turbulence: self.stirred.as_ref().map(|t| &t.model),
        }
    }

    pub fn steady(&mut self, watch: &mut Watch) -> Result<(), FlowError> {
        let mut settle = Settle::new(self);
        for round in 1..=self.options.rounds {
            let rough = self.rough;
            let mut now = match self.round(None) {
                Ok(now) => now,
                Err(why) => {
                    settle.blown_up(self, why)?;
                    if (watch.stopped)() {
                        return Err(FlowError::Stopped);
                    }
                    continue;
                }
            };
            now.round = round;
            if self.feels_heat() {
                now.energy = self.warm(None);
            }
            if self.feels_gases() {
                now.energy = larger(now.energy, self.mix(None));
            }
            let left = now.worst();
            let tolerance = self.options.tolerance;
            // Each by itself: the largest steps over what is not a number.
            let calm = [now.mass, now.momentum, now.energy].map(|v| v < tolerance);
            self.report(now, watch)?;
            settle.after(self, left);
            if rough || !self.rotors.rest() {
                continue;
            }
            let lit = self.burning.as_ref().is_none_or(|b| b.is_free());
            if round > 2 && lit && calm == [true; 3] && self.thinning < STANDS {
                self.converged = true;
                break;
            }
            let (rounds, wanted) = (&self.rounds, &self.options.watched);
            if (self.options.still).is_some_and(|w| stands(rounds, wanted, w))
                || (self.options.within).is_some_and(|w| is_known(rounds, wanted, w))
            {
                break;
            }
        }
        self.rough = false;
        self.pressure.exact();
        self.round(None)?;
        self.carry_on(watch)
    }

    /// What is only carried is computed once the flow stands.
    fn carry_on(&mut self, watch: &mut Watch) -> Result<(), FlowError> {
        for _ in 0..CARRIED_ROUNDS {
            let mut now = self.rounds.last().cloned().unwrap_or_default();
            now.energy = if self.feels_heat() {
                0.0
            } else {
                self.warm(None)
            };
            let spread = self.spread(None);
            let only = [&self.substance, &self.age].iter().any(|f| f.is_some());
            if self.heat.is_none() && !only && self.gases.is_none() {
                return Ok(());
            }
            let calm = [now.energy, spread].map(|v| v < self.options.tolerance);
            self.report(now, watch)?;
            if calm == [true; 2] {
                return Ok(());
            }
        }
        self.converged = false;
        Ok(())
    }

    /// One step in time after `past`, for a caller that keeps the past itself
    /// (`moving/`): rounds until they rest, the last one exact in the mass.
    pub(crate) fn one_step(&mut self, past: &Past, watch: &mut Watch) -> Result<(), FlowError> {
        self.converged = false;
        for round in 1..=self.options.rounds {
            let mut now = self.round(Some(past))?;
            now.round = round;
            let rests = now.worst() < self.options.tolerance;
            self.report(now, watch)?;
            if rests {
                self.converged = true;
                break;
            }
        }
        self.pressure.exact();
        self.round(Some(past)).map(|_| ())
    }

    /// Lets go of what followed a flow that is no more.
    pub(super) fn forget(&mut self) {
        self.momentum.forget();
        self.pressure.forget();
    }

    pub(super) fn feels_heat(&self) -> bool {
        let rises = matches!(self.case.heat, Heat::Rising { .. });
        self.burning.is_some() || rises || self.fluids.is_warm()
    }

    /// Does the density follow the gases that mix?
    pub(super) fn feels_gases(&self) -> bool {
        self.gases.as_ref().is_some_and(GasFields::weighs)
    }

    /// A round of the gases that mix; how far off it was.
    pub(super) fn mix(&mut self, time: Option<(f64, [f64; 2])>) -> f64 {
        let warm = self.fluids.is_warm();
        let passing = self.passing();
        let Some(g) = &mut self.gases else {
            return 0.0;
        };
        let warmth: Option<&dyn Warm> = match &self.heat {
            Some(h) => Some(h),
            None => None,
        };
        let around = Around {
            cells: &self.cells,
            flow: &self.state,
            passing: &passing,
            edges: &self.edges,
            medium: &self.medium,
            viscosity: &self.viscosity,
        };
        let walls = Walls {
            warmth,
            fluids: &self.fluids,
            stirred: self.stirred.is_some(),
        };
        let together = g.weighs();
        let off = g.round(&around, &walls, time, together);
        if together && !warm {
            let relax = time.map_or(DENSITY_RELAX, |_| DENSITY_IN_TIME);
            let mut medium = self.medium.clone();
            g.follow(&around, &self.fluids, relax, &mut medium);
            self.medium = medium;
        }
        off
    }

    /// A round of the temperature; how far off it was.
    pub(super) fn warm(&mut self, time: Option<(f64, [f64; 2])>) -> f64 {
        if self.burning.is_some() {
            return self.burn();
        }
        let mut rubs = self.rubs();
        if let Some(f) = self.case.fed.as_ref().filter(|f| !f.heat.is_empty()) {
            rubs.resize(self.cells.count(), 0.0);
            let fed = f.heat.iter().zip(self.cells.volume);
            (rubs.iter_mut().zip(fed)).for_each(|(r, (q, v))| *r += q * v);
        }
        let pace = match (time, self.feels_heat()) {
            (Some(_), _) => Pace::AT_ONCE,
            (None, true) => TOGETHER,
            (None, false) => Pace::ALONE,
        };
        let passing = self.passing();
        let Some(h) = &mut self.heat else { return 0.0 };
        let flow = crate::heat::Moves {
            state: &self.state,
            passing: &passing,
            edges: &self.edges,
            zones: &self.zones,
            cells: &self.cells,
            turbulence: self.stirred.as_ref().map(|t| &t.model),
            fluids: &self.fluids,
            medium: &self.medium,
            rubs: &rubs,
        };
        let off = h.round(&flow, time, pace);
        if self.fluids.is_warm() {
            let now = Now {
                t: h.temperature(),
                at: h.at(),
                passes: Some(&self.state.flux_out),
                lighter: self.gases.as_ref().and_then(GasFields::lighter),
            };
            let relax = time.map_or(DENSITY_RELAX, |_| DENSITY_IN_TIME);
            let (fluids, cells) = (&self.fluids, &self.cells);
            self.pressed = follow(fluids, cells, &self.edges, &now, relax, &mut self.medium);
        }
        off
    }

    fn passing(&self) -> Passing {
        Passing::new(&self.state, &self.edges, &self.medium, &self.zones)
    }

    /// A round of what burns, and the density the flow then has.
    fn burn(&mut self) -> f64 {
        let passing = self.passing();
        let Some(b) = &mut self.burning else {
            return 0.0;
        };
        let flow = crate::burning::Moves {
            state: &self.state,
            edges: &self.edges,
            passing,
            cells: &self.cells,
            turbulence: self.stirred.as_ref().map(|t| &t.model),
        };
        b.round(&flow, &mut self.medium)
    }

    /// A round of all that is only carried; how far off the worst was. In time the gases the
    /// flow feels had their rounds with it.
    pub(super) fn spread(&mut self, time: Option<(f64, [f64; 2])>) -> f64 {
        let gases = match time.is_some() && self.feels_gases() {
            true => 0.0,
            false => self.mix(time),
        };
        let age = self.grow_older(time);
        [gases, age].into_iter().fold(self.spread_one(time), larger)
    }

    fn grow_older(&mut self, time: Option<(f64, [f64; 2])>) -> f64 {
        let passing = self.passing();
        let Some(age) = &mut self.age else {
            return 0.0;
        };
        let around = Around {
            cells: &self.cells,
            flow: &self.state,
            passing: &passing,
            edges: &self.edges,
            medium: &self.medium,
            viscosity: &self.viscosity,
        };
        let brings = Brings {
            enters: &|_| 0.0,
            made: 1.0,
            fed: &[],
            at_walls: None,
            together: false,
        };
        age.round_with(&around, &brings, time)
    }

    fn spread_one(&mut self, time: Option<(f64, [f64; 2])>) -> f64 {
        if self.substance.is_none() {
            return 0.0;
        }
        let passing = self.passing();
        match &mut self.substance {
            Some(s) => {
                let (state, edges) = ((&self.state, &passing), &self.edges);
                let fed = self.case.fed.as_ref().map_or(&[][..], |f| &f.vapour[..]);
                s.round(
                    &self.cells,
                    state,
                    edges,
                    &self.medium,
                    (&self.viscosity, fed),
                    time,
                )
            }
            None => 0.0,
        }
    }

    pub(super) fn report(&mut self, mut now: Round, watch: &mut Watch) -> Result<(), FlowError> {
        now.watched = self.watched();
        (watch.round)(&now);
        self.rounds.push(now);
        if (watch.stopped)() {
            return Err(FlowError::Stopped);
        }
        Ok(())
    }

    /// One round of momentum and pressure.
    pub(super) fn round(&mut self, past: Option<&Past>) -> Result<Round, FlowError> {
        let cells = &self.cells;
        let s = &mut self.state;
        s.follow_velocity(cells, &self.edges, &self.medium);
        let turn = self.slopes.velocity(cells, s);
        // The plain half needs no holding back, and what is held back is lost.
        let reach = if self.stirred.is_some() && self.upstream.is_empty() {
            Reach::TURBULENT
        } else {
            Reach::LAMINAR
        };
        let mut slope = self.slopes.pressure(cells, &s.p, &s.p_at);
        let new = reach::pressed(cells, &self.edges, &s.p, &slope, reach);
        reach::follow(&mut self.rises, new);
        reach::hold(&mut slope, &self.rises);
        s.follow_pressure(cells, &self.edges, &slope, &self.medium);
        let mut push = mean_slope(cells, &s.p, &s.p_at, &slope);
        let mut body = self.body();
        let mut holds = vec![0.0; body.len()];
        (self.zones).act(&self.state.u, &self.medium, &mut body, &mut holds);
        (self.rotors).follow(&self.state.u, &self.medium.density);
        self.rotors.push(cells.volume, &mut body);
        let force = Push::new(cells, &body);
        // What is left of the pressure once the forces are balanced.
        push.iter_mut().zip(&force.cell).for_each(|(p, f)| *p -= *f);
        let time = past.map(Past::weights);
        self.thins(&turn);
        self.stir(&turn, time);
        let cells = &self.cells;
        // As the flow through the faces is told by differences to the cell, what the cell
        // held before counts with its density then.
        let inertia = past.map(|p| {
            let old = p.weights().1;
            let each = |i: usize| {
                p.states
                    .iter()
                    .zip(old)
                    .map(move |(b, w)| (b, b.density[i] * w))
            };
            let weight: Vec<f64> = (0..cells.count())
                .map(|i| each(i).map(|(_, w)| w).sum())
                .collect();
            let load: Vec<DVec3> = (0..cells.count())
                .map(|i| each(i).map(|(b, w)| b.state.u[i] * w).sum())
                .collect();
            (weight, load)
        });
        let grows = match past {
            Some(p) if self.fluids.swells() || self.feels_gases() => {
                p.grows(&self.medium.density, cells.volume)
            }
            _ => Vec::new(),
        };
        let pause = (past.is_none() && !self.driven)
            .then(|| self.pause())
            .flatten();
        let sheared = self.fluids.is_sheared();
        let (rubs, least) = match (sheared, self.driven) {
            (true, true) => (THINNED_DRIVEN, DRIVEN_PULL),
            (true, false) if self.fluids.yields() => (YIELDING, YIELDING_PULL),
            (true, false) => (THINNED, LEAST_PULL),
            (false, _) => (FRICTION_RELAX, LEAST_PULL),
        };
        let by_law = self.stirred.is_some() || self.burning.is_some() || self.fluids.changes();
        let forces = Forces {
            medium: &self.medium,
            edges: &self.edges,
            zones: &self.zones,
            viscosity: &self.viscosity,
            viscosity_at: &self.viscosity_at,
            uneven: by_law || self.unseen.is_some(),
            by_law,
            holds: &holds,
            inertia: inertia.as_ref().map(|(w, l)| (&w[..], &l[..])),
            relax: match past {
                Some(_) => 1.0,
                None => eased(self.relax, self.slower),
            },
            rubs,
            pull: self.stirred.as_ref().map_or(&[], |t| &t.model.pull),
            pause: pause.as_deref(),
            straight: if self.stirred.is_some() {
                STRAIGHT_TURBULENT
            } else {
                STRAIGHT
            },
            first_order: self.options.first_order || self.rough,
            upstream: &self.upstream,
            reach,
        };
        let s = &mut self.state;
        self.momentum.set_up(cells, s, &forces, &turn, &push);
        let off = self.momentum.off_by(&s.u, &self.fluids);
        let before = s.clone();
        let before_mean = mean_flow(cells, &before.u, &turn);
        self.momentum.solve(&mut s.u, sheared);
        s.follow_velocity(cells, &self.edges, &self.medium);
        let turn: Vec<DMat3> = self.slopes.velocity(cells, s);

        let held = &self.momentum.held;
        let mut earlier = vec![Earlier {
            state: &before,
            mean: &before_mean,
            weight: Box::new(|i| held[i] / cells.volume[i]),
            density: &self.medium.density_face,
        }];
        if let Some(p) = past {
            for (b, w) in p.states.iter().zip(p.weights().1) {
                earlier.push(Earlier {
                    state: &b.state,
                    mean: &b.mean,
                    weight: Box::new(move |i| b.density[i] * w),
                    density: &b.density_face,
                });
            }
        }
        let response = Response {
            momentum: &self.momentum,
            push: &push,
            force: &force,
            turn: &turn,
            earlier,
            grows: &grows,
            rises: &self.rises,
            least,
        };
        let lost = {
            (self.pressure).correct(cells, &self.edges, &self.slopes, &self.medium, s, &response)
        };
        drop(response);
        self.judge(&off, &lost, &body)
    }

    /// The viscosity of what thins or thickens when it is sheared.
    fn thins(&mut self, turn: &[DMat3]) {
        if !self.fluids.is_sheared() {
            return;
        }
        let t = self.heat.as_ref().map(|h| (h.temperature(), h.at()));
        let (fluids, now) = (&self.fluids, (&self.state, turn));
        self.thinning = thin(fluids, &self.cells, &self.edges, now, t, &mut self.medium);
    }

    /// One round of the turbulence, and the viscosity it adds.
    fn stir(&mut self, turn: &[DMat3], time: Option<(f64, [f64; 2])>) {
        let (lifts, passing) = (self.lifts(), self.passing());
        let Some(t) = &mut self.stirred else {
            if self.burning.is_some() || self.fluids.changes() {
                (self.viscosity).clone_from(&self.medium.viscosity_face);
                (self.viscosity_at).clone_from(&self.medium.viscosity_at);
            }
            self.stir_small(turn);
            return;
        };
        let relax = if time.is_some() {
            1.0
        } else {
            eased(self.options.relax.min(0.8), self.slower)
        };
        let at = (relax, time);
        let within = Within {
            state: &self.state,
            passing: &passing,
            medium: &self.medium,
            zones: &self.zones,
            turn,
            lifts: &lifts,
        };
        t.round(&self.cells, &within, at, &mut self.viscosity_at);
        let added = &t.model.viscosity;
        for (i, a, b, s) in self.cells.inner() {
            self.viscosity[i] = self.medium.viscosity_face[i] + s.mean(added[a], added[b]);
        }
    }

    /// What eddies too small for the cells add to the viscosity. At walls it is nothing.
    fn stir_small(&mut self, turn: &[DMat3]) {
        let Some(small) = &mut self.unseen else {
            return;
        };
        small.follow(self.cells.volume, turn, &self.medium.density);
        let added = &small.viscosity;
        for (i, a, b, s) in self.cells.inner() {
            self.viscosity[i] = self.medium.viscosity_face[i] + s.mean(added[a], added[b]);
        }
        for (i, c, _) in self.cells.outer() {
            let wall = self.edges.meets[i].is_wall();
            let added = if wall { 0.0 } else { added[c] };
            self.viscosity_at[i] = self.medium.viscosity_at[i] + added;
        }
    }

    /// How warm layers lift each cell, 1/s² (`Around::lifts`); empty where that is left out.
    pub(super) fn lifts(&self) -> Vec<f64> {
        let (Heat::Rising { gravity, .. }, Some(h)) = (self.case.heat, &self.heat) else {
            return Vec::new();
        };
        if !self.case.corrections.warm_layers || self.stirred.is_none() {
            return Vec::new();
        }
        let warm = h.temperature().iter().zip(h.slope());
        (warm.take(self.cells.count()).enumerate())
            .map(|(i, (t, slope))| self.fluids.of(i).swelling(*t) * gravity.dot(slope))
            .collect()
    }

    /// How long the flow needs for a few cells, for each cell of its size: `None`
    /// as long as all stands still. A part of the new velocity alone holds the
    /// cells of a slow eddy hardly at all, and it swings from round to round.
    fn pause(&self) -> Option<Vec<f64>> {
        let speeds = self.state.u.iter().map(|u| u.length());
        let fastest = speeds.fold(0.0, kangal_field::larger);
        let cells = self.cells.volume.iter().zip(&self.state.u).enumerate();
        let far = CELLS_A_ROUND / self.slower;
        let long = |(i, (v, u)): (usize, (&f64, &DVec3))| self.cells.flat.along(i, *v, *u);
        (fastest > 0.0).then(|| cells.map(|c| far * long(c) / fastest).collect())
    }

    /// The forces on each cubic metre that do not depend on the velocity.
    fn body(&self) -> Vec<DVec3> {
        let mut out = vec![self.case.drive; self.cells.count()];
        if let (Heat::Rising { gravity, at }, Some(h)) = (self.case.heat, &self.heat) {
            for (i, (b, t)) in out.iter_mut().zip(h.temperature()).enumerate() {
                let kind = self.fluids.of(i);
                *b += if kind.swells() {
                    gravity * (self.medium.density[i] - kind.density(at))
                } else {
                    -gravity * (kind.fluid.density * kind.fluid.expansion) * (t - at)
                };
            }
        }
        if let Some(b) = &self.burning {
            b.rises(&self.medium, &mut out);
        }
        if let Some(f) = &self.case.fed {
            out.iter_mut().zip(&f.force).for_each(|(b, f)| *b += *f);
        }
        // Where the density follows the temperature against its weight the mixture is in it.
        let told = matches!(self.case.heat, Heat::Rising { .. }) && self.fluids.swells();
        if let Some(g) = self.gases.as_ref().filter(|_| !told) {
            g.rises(&self.medium.density, &mut out);
        }
        out
    }
}

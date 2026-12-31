// SPDX-License-Identifier: AGPL-3.0-or-later
//! From a [`FlowCase`] to its [`FlowOutcome`]: the cells of the region, the
//! conditions at its boundaries, the rounds, and what is read from the result.

use super::begins::Begun;
use super::case::{Eddies, FlowCase, FluidPlace, Heating, Stirred, Until, Warmth};
use super::conditions::{self, width, Closed};
use super::course::{Course, FlowTime, Moment, Paced};
use super::onset::LayersTurn;
use super::outcome::{self, FlowOutcome};
use super::region::{self, Fine};
use super::section::Cut;
use super::skins::{walls_of, Rows, Skins};
use super::zones::Zones;
use super::{
    air, apart, begins, bodies, closes, fast, fire, follow, grains, ice, large_eddies, layers,
    onset, opinions, remarks, shine, told_over_time,
};
use super::{fluid_body, wall_state_by, RoomError, KELVIN, PER_MM};
use crate::told_stages::{flow_over_time, flow_rounds};
use crate::{AnalysisError, Stage, Watch};
use kangal_field::WallState;
use kangal_flow::spray::Fed;
use kangal_flow::{
    build, march_gas, solve, solve_gas, solve_march, Bodies, Case, Condition, Fineness, Flow,
    FlowError, GasFlow, Heat, March, Marched, Motion, Options, Other, Place, Region, Room, Shine,
    Start, Time, Turbulence, Wall, Walls, Watched,
};
use std::collections::BTreeSet;
use std::sync::Arc;

/// Straight pieces a full circle of the skin gets.
pub(super) const SEGMENTS: usize = 96;
/// Rounds within a step in time, at most: a step that small hardly needs them.
const ROUNDS_A_STEP: usize = 12;
/// Where eddies are followed: mass that does not balance would feed them.
const ROUNDS_OF_EDDIES: usize = 20;
/// Of a gas all is solved together, and sound may cross several cells in a step.
const ROUNDS_A_STEP_OF_GAS: usize = 20;
/// What may be left where gas burns: its density and its speeds change each other, and the
/// last of it takes long to die away.
const FLICKERS: f64 = 1e-4;
/// A study is refused when the cells miss the area of an opening by more than this part.
const FAR_OFF: f64 = 0.1;
/// A steady flow ends too when forces and losses change by less than this part.
const STANDS: f64 = 1e-4;
/// The part of a new velocity that is taken, when the steps are to be short.
const SHORT: f64 = 0.5;
/// What is left of the viscosity in a flow without friction: the solver wants some.
const SLIGHT: f64 = 1e-6;
/// Triangles of the skin in pictures, at most.
const DRAWN: usize = 60_000;
/// Above this the flow in a passage swirls, and behind a body.
const SWIRLS_INSIDE: f64 = 2300.0;
const SWIRLS_BEHIND: f64 = 2000.0;

pub(super) fn told(e: RoomError) -> AnalysisError {
    match e {
        RoomError::Flow(FlowError::Stopped) => AnalysisError::Stopped,
        RoomError::Flow(FlowError::Leak { at, width }) => {
            let at = at / PER_MM;
            let near = format!("({:.1}, {:.1}, {:.1}) mm", at.x, at.y, at.z);
            AnalysisError::Condition(if width.is_finite() {
                format!(
                    "the fluid runs out near {near} through a gap about {:.2} mm wide: close it, or \
                     put an inlet or an opening on that end",
                    width / PER_MM
                )
            } else {
                format!("the hollow is not closed near {near}: put an inlet or an opening there")
            })
        }
        RoomError::Flow(FlowError::ThinRim { at, wall, cell }) => {
            let (at, wall) = (at / PER_MM, down(wall / PER_MM));
            AnalysisError::Condition(format!(
                "the wall around an inlet or an opening is {wall} mm thick near ({:.1}, {:.1}, \
                 {:.1}) mm, thinner than the cells of {} mm: take cells of {wall} mm",
                at.x,
                at.y,
                at.z,
                down(cell / PER_MM)
            ))
        }
        RoomError::Flow(FlowError::OpenCells { at }) => {
            let at = at / PER_MM;
            AnalysisError::Condition(format!(
                "the cells do not close near ({:.1}, {:.1}, {:.1}) mm: take slightly larger or \
                 smaller cells",
                at.x, at.y, at.z
            ))
        }
        RoomError::Flow(FlowError::NoWayOut { at }) => {
            let at = at / PER_MM;
            AnalysisError::Condition(format!(
                "the walls press fluid out of a closed room near ({:.1}, {:.1}, {:.1}) mm: a fluid \
                 that cannot be pressed together needs an opening there",
                at.x, at.y, at.z
            ))
        }
        RoomError::Flow(FlowError::BlewUp { rounds, at }) => {
            let at = at / PER_MM;
            AnalysisError::Solve(format!(
                "the flow blew up near ({:.1}, {:.1}, {:.1}) mm after {rounds} rounds, also with \
                 shorter steps: try smaller cells there, or switch Shorter Steps on",
                at.x, at.y, at.z
            ))
        }
        RoomError::Flow(e @ FlowError::Diverged(_)) => {
            AnalysisError::Solve(format!("{e}: try smaller cells"))
        }
        e => AnalysisError::Condition(e.to_string()),
    }
}

/// Computes the flow of `case`.
pub fn compute_flow(case: &FlowCase, watch: &mut Watch) -> Result<FlowOutcome, AnalysisError> {
    let room = FlowRoom::new(case, watch)?;
    grains::ready(&room)?;
    if !(watch.stage)(Stage::Solve) {
        return Err(AnalysisError::Stopped);
    }
    let walls = case.warmth.heating().and_then(|h| h.walls.as_ref());
    let Some(time) = case.time else {
        let mut begun = Begun::of(&room, walls, watch)?;
        let start = begun.start.take();
        let (room, flow, told) = match &case.cells.follows {
            None => {
                let flow = room.solve(walls, start, watch)?;
                let told = begun.told(&room, &flow);
                (room, flow, told)
            }
            // The sizes of the first cells say nothing of the last ones.
            Some(f) => {
                let flow = room.solve_until(walls, start, follow::meanwhile(case), watch)?;
                follow::followed(case, f, (room, flow), walls, watch)?
            }
        };
        let (flow, felt) = grains::felt(&room, walls, flow, watch)?;
        let mut out = room.outcome(&flow);
        out.notes.extend(felt);
        out.notes.extend(told);
        (out.notes).extend(opinions::compared(&room, walls, &flow, watch)?);
        if let Some(own) = &case.ice {
            let (found, told) = ice::grow(&room, &flow, own, watch)?;
            out.notes.extend(told);
            out.ice = Some(found);
        }
        return Ok(out);
    };
    let steady = match time.from_rest {
        true => None,
        false => {
            let begun = Begun::of(&room, walls, watch)?;
            Some(room.solve(walls, begun.start, watch)?)
        }
    };
    let long = large_eddies::enters(&room, steady.as_ref())?;
    let before = (steady.as_ref()).map_or(Vec::new(), |s| large_eddies::before(&room, s));
    let begins = steady.map(|s| {
        let own = large_eddies::begins(&room, &s);
        begins::in_terms(&room, own.unwrap_or_else(|| s.as_start()))
    });
    let begins = room.with_bodies(begins);
    let (ran, moments) = room.over_time(time, walls, (begins, long), watch)?;
    let mut out = room.outcome(&ran.flow);
    let mut course = Course {
        points: outcome::points(&ran.flow, time.place.is_some()),
        moments,
        averages: (ran.means.as_ref()).map_or(Vec::new(), |m| outcome::averages(&room, m)),
        from: Some(time.from()),
        paced: time.by_error.map(|_| Paced {
            steps: ran.steps,
            thrown: ran.thrown,
            shortest: ran.shortest,
            longest: ran.longest,
        }),
        heard: None,
    };
    out.notes.extend(before);
    let step = time.runs / time.steps.max(1) as f64;
    out.notes.extend(large_eddies::after(&room, &ran, step));
    out.notes.extend(told_over_time::remarks(&course, &time));
    out.notes.extend(told_over_time::of_steps(&room, &ran));
    (out.notes).extend(told_over_time::heard_by(&room, &time, &mut course));
    out.course = Some(course);
    Ok(out)
}

/// The cells of a case and what holds at their boundaries: the same for every
/// temperature the walls may have.
pub struct FlowRoom<'a> {
    pub(super) case: &'a FlowCase<'a>,
    pub(super) rows: Rows,
    pub(super) walls: Box<dyn Walls>,
    pub(super) closed: Closed,
    pub(super) region: Region,
    pub(super) skins: Skins,
    pub(super) zones: Zones,
    /// The fluids beside that of the case.
    others: Vec<Other>,
    pub(super) reynolds: f64,
    pub(super) stirred: bool,
    pub(super) notes: Vec<String>,
    /// m.
    pub(super) fine: Fine,
    /// The section it is computed on, when it is not the whole.
    pub(super) cut: Option<Cut>,
    /// What its walls shine, and the part of their views that was missed.
    pub(super) shine: Option<(Arc<Shine>, f64)>,
}

impl<'a> FlowRoom<'a> {
    pub fn new(case: &'a FlowCase<'a>, watch: &mut Watch) -> Result<FlowRoom<'a>, AnalysisError> {
        Self::with(case, watch, |walls, room, fine, stopped| {
            build(walls, room, fine, stopped)
        })
    }

    /// The same with cells that `cells` makes.
    pub(super) fn with(
        case: &'a FlowCase<'a>,
        watch: &mut Watch,
        mut cells: impl FnMut(
            &dyn Walls,
            &Room,
            &Fineness,
            &dyn Fn() -> bool,
        ) -> Result<Region, FlowError>,
    ) -> Result<FlowRoom<'a>, AnalysisError> {
        check_friction(case)?;
        fast::check(case)?;
        fire::check(case)?;
        opinions::check(case)?;
        large_eddies::check(case)?;
        apart::check(case)?;
        grains::check(case)?;
        ice::check(case)?;
        air::check(case)?;
        follow::check(case)?;
        onset::check(case)?;
        shine::check(case)?;
        if case.bodies.is_empty() {
            return Err(AnalysisError::BadInput("the bodies"));
        }
        if !(watch.stage)(Stage::Mesh) {
            return Err(AnalysisError::Stopped);
        }
        let rows = Rows::new(&case.bodies);
        let mut closed = Closed::of(case).map_err(told)?;
        let walls: Box<dyn Walls> = match case.place {
            FluidPlace::Body => {
                let [solid] = case.bodies[..] else {
                    let why = "only one body can be the fluid itself";
                    return Err(AnalysisError::Condition(why.into()));
                };
                Box::new(
                    fluid_body(solid, &closed.faces(), SEGMENTS)
                        .map_err(told)?
                        .0,
                )
            }
            _ => Box::new(walls_of(&case.bodies, &rows, SEGMENTS).map_err(told)?),
        };
        let stopped = watch.stopped;
        let planes: Vec<_> = closed.openings.iter().map(|o| o.plane.clone()).collect();
        let (walls, gaps) = closes::plugged(case, walls, &planes, rows.count(), &stopped)?;
        let walls = ice::over(case, walls);
        let nodes = match case.cells.section {
            Some(_) => {
                let own = Skins::new(&case.bodies, SEGMENTS, f64::INFINITY, DRAWN);
                own.map_err(told)?.nodes
            }
            None => Vec::new(),
        };
        let mut left = Vec::new();
        let (fine, region, cut) = loop {
            let mut fine = Fine::of(case, &closed, &rows, walls.bounds())?;
            let cut = Cut::of(case, (&*walls, &nodes), &closed, fine.near)?;
            let room = match &cut {
                Some(c) => {
                    c.put_into(&mut fine.fineness);
                    c.room()
                }
                None => region::room(case, &closed, walls.bounds()),
            };
            match cells(&*walls, &room, &fine.fineness, &stopped) {
                Ok(region) => break (fine, region, cut),
                // The bolt holes of a flange: without them, with cells for the rest.
                Err(FlowError::LeadOut(holes)) => left.extend(closed.leave_out(&holes)),
                Err(e) => return Err(told(RoomError::Flow(e))),
            }
        };
        let skins = Skins::new(&case.bodies, SEGMENTS, fine.drawn(), DRAWN).map_err(told)?;
        let zones = Zones::of(&case.zones, &case.fluid).map_err(told)?;
        let others = apart::others(case, &closed, &rows, &region.mesh)?;
        apart::tell(&mut closed, &others, &region.mesh);
        let reynolds = reynolds(case, &closed, &skins);
        let most = match case.place {
            FluidPlace::Around(_) => SWIRLS_BEHIND,
            _ => SWIRLS_INSIDE,
        };
        let stirred = match case.turbulence {
            // Where layers are to turn, the calm parts are found and not told.
            Stirred::Told if case.runs.eddies.turn != LayersTurn::AtOnce => true,
            Stirred::Told => reynolds > most,
            Stirred::Never | Stirred::Frictionless => false,
            Stirred::Always => true,
        };
        if stirred && case.matter.changes.shear.is_some() {
            return Err(AnalysisError::Condition(format!(
                "a liquid that thins or thickens with shear is computed in laminar flow only, and \
                 this one has a Reynolds number of about {}. Where only pressures are known that is \
                 the most it could be: choose Laminar if it is slower",
                rounded(reynolds)
            )));
        }
        let mut notes = fine.notes.clone();
        notes.extend(cut.iter().flat_map(|c| c.told(case)));
        notes.extend(gaps);
        if case.turbulence == Stirred::Told {
            let how = if stirred { "turbulent" } else { "laminar" };
            notes.push(format!(
                "Computed as a {how} flow: its Reynolds number is about {}",
                rounded(reynolds)
            ));
        }
        notes.extend(remarks::manner(case, reynolds, most));
        notes.extend(remarks::lost(&region, "A wall"));
        notes.extend(remarks::left_out(&left));
        if let Some(p) = region.shut.first() {
            let at = *p / PER_MM;
            let many = match region.shut.len() {
                1 => "1 place".to_owned(),
                n @ 2..100 => format!("{n} places"),
                _ => "a hundred places or more".to_owned(),
            };
            notes.push(format!(
                "Beside the rim of an inlet or an opening the cells were closed with a wall of \
                 their own at {many}, such as near ({:.1}, {:.1}, {:.1}) mm: smaller cells \
                 follow the rim more closely",
                at.x, at.y, at.z
            ));
        }
        if let Some(c) = &cut {
            c.check_round(&*walls, &region.mesh, SEGMENTS)?;
        }
        // On a round section the cut says it.
        if !cut.as_ref().is_some_and(Cut::is_round) {
            notes.extend(layers::told(case, &fine.fineness, &region));
        }
        // Of a section an opening is only a part, whose area is known already.
        if cut.is_none() {
            notes.extend(areas(&region, &closed, &fine.fineness)?);
        }
        let mut out = FlowRoom {
            case,
            rows,
            walls,
            closed,
            region,
            skins,
            zones,
            others,
            reynolds,
            stirred,
            notes,
            fine,
            cut,
            shine: None,
        };
        out.shine = shine::of(&out, &stopped)?;
        Ok(out)
    }

    /// The flow while the walls have the temperatures of `walls`, begun from the
    /// flow `from` when there is one.
    pub fn solve(
        &self,
        walls: Option<&WallState>,
        from: Option<Start>,
        watch: &mut Watch,
    ) -> Result<Flow, AnalysisError> {
        self.solve_until(walls, from, self.case.runs.until, watch)
    }

    /// The same, ended by a rule of its own.
    pub(super) fn solve_until(
        &self,
        walls: Option<&WallState>,
        from: Option<Start>,
        until: Until,
        watch: &mut Watch,
    ) -> Result<Flow, AnalysisError> {
        self.solve_by(&self.case.runs.eddies, walls, from, until, watch)
    }

    /// The same by these equations of the turbulence, where it swirls.
    pub(super) fn solve_by(
        &self,
        eddies: &Eddies,
        walls: Option<&WallState>,
        from: Option<Start>,
        until: Until,
        watch: &mut Watch,
    ) -> Result<Flow, AnalysisError> {
        let mut case = self.solver_case(walls)?;
        self.put_eddies(&large_eddies::averaged(eddies), &mut case);
        self.solve_case(case, from, until, watch)
    }

    /// The flow while what flies through it gives it `fed`.
    pub(super) fn solve_fed(
        &self,
        walls: Option<&WallState>,
        from: Option<Start>,
        fed: Fed,
        watch: &mut Watch,
    ) -> Result<Flow, AnalysisError> {
        let mut case = self.solver_case(walls)?;
        case.fed = Some(fed);
        self.solve_case(case, from, self.case.runs.until, watch)
    }

    fn solve_case(
        &self,
        case: Case,
        from: Option<Start>,
        until: Until,
        watch: &mut Watch,
    ) -> Result<Flow, AnalysisError> {
        // Forces rest long before a flame does.
        let may_end = self.case.fire.is_none();
        let careful = self.case.runs.careful;
        let options = Options {
            rounds: self.case.rounds,
            tolerance: match self.case.fire {
                Some(_) => FLICKERS,
                None => Options::default().tolerance,
            },
            start: from,
            watched: outcome::watched(self),
            still: (may_end && until == Until::Stands).then_some(STANDS),
            within: match until {
                Until::Known(part) if may_end => Some(part),
                _ => None,
            },
            relax: if careful {
                SHORT
            } else {
                Options::default().relax
            },
            careful,
            ..Options::default()
        };
        let stopped = watch.stopped;
        let mut inner = kangal_flow::Watch {
            stopped: &stopped,
            round: &mut flow_rounds(options.tolerance),
        };
        let mesh = &self.region.mesh;
        let Some(gas) = &self.case.gas else {
            return solve(mesh, &case, &options, &mut inner)
                .map(|f| self.counted(f))
                .map_err(|e| told(RoomError::Flow(e)));
        };
        let areas: Vec<f64> = self.closed.openings.iter().map(|o| o.area).collect();
        let own = fast::gas_case(self.case, gas, &case, &areas);
        solve_gas(mesh, &own, &options, &mut inner)
            .map(|f| self.counted(fast::as_flow(f, gas, self.case.fluid.density)))
            .map_err(|e| told(RoomError::Flow(e)))
    }

    /// The flow over time, and the moments that are kept. `long`: the length of the eddies
    /// that enter, m, where large ones are followed.
    fn over_time(
        &self,
        time: FlowTime,
        walls: Option<&WallState>,
        (from, long): (Option<Start>, Option<f64>),
        watch: &mut Watch,
    ) -> Result<(Marched, Vec<Moment>), AnalysisError> {
        let steps = time.steps.max(1);
        if !(time.runs > 0.0 && time.runs.is_finite()) {
            return Err(AnalysisError::BadInput("how long the flow runs"));
        }
        if time.from() >= time.runs {
            return Err(AnalysisError::Condition(
                "the means of the flow over time would begin when it is over: let them begin \
                 earlier, or let it run longer"
                    .into(),
            ));
        }
        // Two steps in a swing tell nothing any more; one swing is the least there must be.
        let [slowest, quickest] = [
            1.0 / (time.runs - time.from()),
            0.25 * time.steps as f64 / time.runs,
        ];
        if (time.tone).is_some_and(|f| !(slowest..=quickest).contains(&f)) {
            return Err(AnalysisError::Condition(format!(
                "a frequency from {} to {} Hz can be followed with these steps and this time",
                super::begins::short(slowest),
                super::begins::short(quickest)
            )));
        }
        let mut case = self.solver_case(walls)?;
        let follows = match &mut case.turbulence {
            Turbulence::Followed(f) => {
                f.enters = long;
                true
            }
            _ => false,
        };
        let mut watched = outcome::watched(self);
        if let Some(p) = time.place {
            let at = p * PER_MM;
            let mesh = &self.region.mesh;
            let near = (mesh.centre[..mesh.fluid].iter()).any(|c| c.distance(at) < self.fine.near);
            if !near {
                return Err(AnalysisError::Condition(format!(
                    "the place ({:.1}, {:.1}, {:.1}) mm that is followed over time does not lie in \
                     the fluid",
                    p.x, p.y, p.z
                )));
            }
            watched.extend([Watched::Pressure(at), Watched::Speed(at)]);
        }
        let options = Options {
            rounds: if follows {
                ROUNDS_OF_EDDIES
            } else {
                ROUNDS_A_STEP
            },
            tolerance: if follows { 1e-5 } else { 1e-4 },
            time: Some(Time {
                step: time.runs / steps as f64,
                steps,
            }),
            start: from,
            watched,
            ..Options::default()
        };
        let stopped = watch.stopped;
        let mut inner = kangal_flow::Watch {
            stopped: &stopped,
            round: &mut flow_over_time(time.runs),
        };
        let every = steps.div_ceil(time.kept.max(1));
        let mut moments = Vec::new();
        let mut keep = |at: f64, flow: Flow| moments.push(outcome::moment(self, at, &flow));
        let mesh = &self.region.mesh;
        let step = time.runs / steps as f64;
        let march = March {
            by_error: time.by_error,
            keep: (1..=steps / every)
                .map(|k| (k * every) as f64 * step)
                .collect(),
            means_from: Some(time.from()),
            tones: time.tone.into_iter().collect(),
        };
        let ran = match &self.case.gas {
            None => solve_march(mesh, &case, &options, &mut inner, &march, &mut keep),
            Some(gas) => {
                let areas: Vec<f64> = self.closed.openings.iter().map(|o| o.area).collect();
                let own = fast::gas_case(self.case, gas, &case, &areas);
                let options = Options {
                    rounds: ROUNDS_A_STEP_OF_GAS,
                    ..options
                };
                let density = self.case.fluid.density;
                let told = |f: GasFlow| fast::as_flow(f, gas, density);
                march_gas(mesh, &own, &options, &march, &told, &mut inner, &mut keep)
            }
        };
        let mut ran = ran.map_err(|e| told(RoomError::Flow(e)))?;
        ran.flow = self.counted(std::mem::take(&mut ran.flow));
        Ok((ran, moments))
    }

    /// The flow with what passes and what was followed counted up to the whole, where only a
    /// section was computed.
    fn counted(&self, mut flow: Flow) -> Flow {
        if let Some(cut) = &self.cut {
            let wanted = outcome::watched(self);
            let is_amount = |k: &usize| matches!(wanted[*k], Watched::VolumeFlow(_));
            let amounts: Vec<usize> = (0..wanted.len()).filter(is_amount).collect();
            cut.count_up(&mut flow, &amounts);
        }
        flow
    }

    /// What `flow` does to the walls, for the statics and the heat of the bodies.
    pub fn at_walls(&self, flow: &Flow) -> WallState {
        let count = self.rows.count();
        // A wall that closes a gap is of no body.
        let of_bodies = |p: Place| !matches!(p, Place::Wall(w) if w >= count);
        let own = match flow.walls.iter().all(|w| of_bodies(w.place)) {
            true => wall_state_by(flow, |wall| self.rows.whose(wall), KELVIN),
            false => {
                let mut own = flow.clone();
                own.walls.retain(|w| of_bodies(w.place));
                wall_state_by(&own, |wall| self.rows.whose(wall), KELVIN)
            }
        };
        match &self.cut {
            Some(cut) => cut.all_over(&own, &self.skins),
            None => own,
        }
    }

    /// Has the flow a temperature?
    pub(super) fn is_warm(&self) -> bool {
        self.case.warmth != Warmth::None || self.case.gas.is_some() || self.case.fire.is_some()
    }

    pub fn outcome(&self, flow: &Flow) -> FlowOutcome {
        outcome::outcome(self, flow)
    }

    pub(super) fn solver_case(&self, walls: Option<&WallState>) -> Result<Case, AnalysisError> {
        let mut out = Case::new(self.case.fluid);
        self.put_eddies(&self.case.runs.eddies, &mut out);
        out.conditions = conditions::all(
            self.case,
            &self.closed,
            &self.rows,
            &self.skins,
            &self.zones,
            walls,
        )?;
        if self.case.turbulence == Stirred::Frictionless {
            self.without_friction(&mut out);
        }
        if let Some(cut) = &self.cut {
            // Faces no fluid of the section touches need no condition.
            let touched = self.region.mesh.places();
            cut.conditions(&mut out.conditions, &self.closed, &touched);
        }
        onset::stir_up(self, &mut out.conditions)?;
        out.zones = self.zones.all.clone();
        out.rotors = self.zones.rotors.clone();
        out.changes = self.case.matter.changes.clone();
        out.others = self.others.clone();
        out.rubs_warm = self.case.matter.rubs_warm;
        out.substance = self.case.carries();
        out.gases = self.case.air.gases(self.case.warmth != Warmth::None);
        out.age = self.case.air.age;
        out.burning = (self.case.fire).map(|f| f.burning(&self.case.warmth));
        out.shine = self.shine.as_ref().map(|s| Arc::clone(&s.0));
        let begins = self.closed.temperature(self.case);
        match &self.case.warmth {
            Warmth::None => {}
            Warmth::Carried(h) => {
                out.heat = Heat::Carried;
                out.bodies = self.bodies(h)?;
            }
            Warmth::Rising(h, gravity) => {
                out.heat = Heat::Rising {
                    gravity: *gravity,
                    at: begins,
                };
                out.bodies = self.bodies(h)?;
            }
        }
        Ok(out)
    }

    fn put_eddies(&self, own: &Eddies, case: &mut Case) {
        if self.stirred {
            (case.turbulence, case.corrections) = (own.by, own.corrections);
            if own.turn != LayersTurn::AtOnce {
                case.corrections.onset = onset::onset(self);
            }
        }
    }

    /// Every wall lets the fluid slide by, and next to nothing is rubbed inside of it.
    fn without_friction(&self, case: &mut Case) {
        case.fluid.viscosity *= SLIGHT;
        case.conditions
            .retain(|c| !matches!(c.1, Condition::Wall(_)));
        let slips = || {
            Condition::Wall(Wall {
                motion: Motion::Slip,
                ..Wall::default()
            })
        };
        let touched = self.region.mesh.bounds.iter().map(|b| b.place);
        let walls: BTreeSet<Place> = touched.filter(|p| matches!(p, Place::Wall(_))).collect();
        // Before all others, for of two the later one holds: a wall that blows is no wall.
        let all: Vec<_> = walls.into_iter().map(|w| (w, slips())).collect();
        let rest = std::mem::replace(&mut case.conditions, all);
        case.conditions.extend(rest);
    }

    /// What to begin with over time, the bodies being as warm as the case says.
    fn with_bodies(&self, from: Option<Start>) -> Option<Start> {
        let solid = self.case.warmth.heating().and_then(|h| h.solid.as_ref());
        let Some(warm) = solid.and_then(|s| s.begins) else {
            return from;
        };
        let mesh = &self.region.mesh;
        let mut out = from.unwrap_or_default();
        if out.temperature.len() != mesh.cells() {
            out.temperature = vec![self.closed.temperature(self.case); mesh.cells()];
        }
        out.temperature[mesh.fluid..].fill(warm);
        Some(out)
    }

    fn bodies(&self, h: &Heating) -> Result<Option<Bodies>, AnalysisError> {
        let own = h.solid.as_ref();
        let made = own.map(|own| bodies::bodies(&self.case.bodies, own, &self.region.mesh));
        made.transpose()
    }
}

/// A flow without friction is one liquid or slow gas, and no more.
fn check_friction(case: &FlowCase) -> Result<(), AnalysisError> {
    let more = case.gas.is_some() || case.fire.is_some() || case.warmth != Warmth::None;
    if case.turbulence != Stirred::Frictionless || !(more || !case.matter.is_even()) {
        return Ok(());
    }
    Err(AnalysisError::Condition(
        "without friction one fluid with even values and without heat is computed: heat passes a \
         wall only through the layer that friction makes. Switch the heat and the rest off, or \
         compute it with friction"
            .into(),
    ))
}

/// What is to be said when the cells miss the area of openings; an error when they miss
/// it by far, for then the speed there is wrong as well.
fn areas(
    region: &Region,
    closed: &Closed,
    fine: &Fineness,
) -> Result<Option<String>, AnalysisError> {
    let by = |o: &(u32, f64, f64)| (o.2 / o.1 - 1.0).abs();
    let Some(worst) = region.off.iter().max_by(|a, b| by(a).total_cmp(&by(b))) else {
        return Ok(None);
    };
    let own = closed.openings.iter().find(|o| o.plane.id == worst.0);
    // As a person types it: the cells at the walls are halved after.
    let halved = f64::from(1u32 << fine.at_walls.min(16));
    let now = fine.size.max_element();
    let across = own.map_or(now, |o| width(&o.plane) * halved / 3.0);
    let size = across.min(0.7 * now) / PER_MM;
    let what = format!(
        "The cells do not meet the area of {} of {} inlets and openings: the worst has {:.4} mm² \
         instead of {:.4}, so the speed there is wrong for the same amount. Take cells of {} mm \
         or smaller",
        region.off.len(),
        closed.openings.len(),
        worst.2 / (PER_MM * PER_MM),
        worst.1 / (PER_MM * PER_MM),
        down(size)
    );
    if by(worst) > FAR_OFF {
        return Err(AnalysisError::Condition(what));
    }
    Ok(Some(what))
}

/// A size with two digits, rounded down.
pub(super) fn down(v: f64) -> String {
    if !(v > 0.0 && v.is_finite()) {
        return "0".to_string();
    }
    let step = 10f64.powf(v.log10().floor() - 1.0);
    let digits = (-step.log10().round()).max(0.0) as usize;
    format!("{:.digits$}", (v / step).floor() * step)
}

/// Speed times size over the viscosity: of the narrowest known passage, or of the
/// stream on what stands in its way, by its narrower width.
fn reynolds(case: &FlowCase, closed: &Closed, skins: &Skins) -> f64 {
    match case.place {
        FluidPlace::Around(s) => {
            let (speed, size) = (
                s.velocity.length(),
                skins.seen_along(s.velocity, s.mirror).width,
            );
            let own = case.fluid_of(0);
            let rate = speed / size.max(f64::MIN_POSITIVE);
            speed * size * own.fluid.density / own.viscosity(rate)
        }
        _ => closed.reynolds(case),
    }
}

fn rounded(v: f64) -> String {
    if v < 100.0 {
        return format!("{v:.1}");
    }
    let step = 10f64.powf(v.log10().floor() - 1.0);
    format!("{:.0}", (v / step).round() * step)
}

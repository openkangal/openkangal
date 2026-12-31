// SPDX-License-Identifier: AGPL-3.0-or-later
//! The flow through a wheel of equal blades, computed in one of its passages
//! (docs/design/blade-passage.md): from solids to the head, the power and the
//! efficiency over the flow.

mod builder;
mod case;
mod holes;
mod joined;
mod march;
mod moments;
mod outcome;
mod outline;
mod pressed;
mod rows;
mod shown;
mod spread;
mod turns;
mod walls;

pub use builder::{Loading, Share, Side};
pub use case::{Blown, Leaves, Pressed, RingBlow, RingCase};
pub use holes::{Holes, HolesSeen};
pub use moments::{balances, Balance, BalanceOf, Moments};
pub use outcome::{RingOutcome, RingPoint};
pub use pressed::PressedPoint;
pub use rows::{compute_rows, RowSeen, RowsOutcome, RowsPoint};
pub use turns::{rows_in_turns, OfWalls};

use super::case::Stirred;
use super::compute::told;
use super::skins::{Rows, Skins};
use super::{remarks, skin, RoomError, PER_MM};
use crate::told_stages::flow_rounds;
use crate::{AnalysisError, Stage, Watch};
use glam::DVec3;
use kangal_flow::{
    build, solve, Around, Axis, ByPlace, Case, Condition, Entering, Fineness, Joined, Mesh, Motion,
    Options, Place, Region, Repeated, Room, Rule, Shape, Start, Turbulence, Velocity, Wall, Walls,
    Zone,
};
use outline::{Outline, Way, HAIR};
use spread::{Height, Level, Spread};
use std::sync::Arc;
use turns::WarmRow;
use walls::Passages;

/// Cells across a passage, before those at walls are halved.
const ACROSS: f64 = 12.0;
/// How often cells are halved to have four of them across the gap over the blades; once more
/// for twice as many.
const GAP_HALVINGS: u32 = 3;
/// Straight pieces a full circle gets, at least and at most.
const SEGMENTS: [f64; 2] = [192.0, 1440.0];
/// Triangles of the skin in pictures, at most.
const DRAWN: usize = 60_000;
/// Speed of the tip times radius over the viscosity: above this the flow swirls.
const SWIRLS: f64 = 5e4;
/// What may be left of the residuals: beyond this the head does not change.
const SETTLED: f64 = 2e-5;

const INNER: Place = Place::Side(0);
const OUTER: Place = Place::Side(1);
/// The fluid comes in here.
const FRONT: Place = Place::Side(4);
const BACK: Place = Place::Side(5);

/// The cells of a passage and what holds at its walls: the same for every flow.
struct Passage<'a> {
    case: &'a RingCase<'a>,
    way: Way,
    walls: Passages,
    skins: Skins,
    region: Region,
    outline: Outline,
    /// Faces from the first of these numbers on are of the hub that goes on, from the
    /// second on of the pipe.
    more: [u32; 2],
    rows: Rows,
    stirred: bool,
    notes: Vec<String>,
    /// Of a cell away from the walls, m.
    near: f64,
    /// rad/s; the walls stay the same whatever it is.
    speed: f64,
}

/// What other rows of blades bring in front and hold behind; `None`: the case tells it.
#[derive(Clone, Default)]
struct Beside {
    comes: Option<Spread>,
    leaves: Option<Spread>,
    /// How warm the walls are, where the part tells it.
    walls: Option<WarmRow>,
}

fn halvings(across: u32) -> u32 {
    let more = f64::from(across.max(1)) / 4.0;
    GAP_HALVINGS + more.log2().ceil().max(0.0) as u32
}

fn check(case: &RingCase) -> Result<(), AnalysisError> {
    let refused = |why: &str| Err(AnalysisError::Condition(why.into()));
    if case.bodies.is_empty() || case.bodies.len() != case.still.len() {
        return Err(AnalysisError::BadInput("the bodies"));
    }
    if case.blades < 3 {
        return refused("a wheel of fewer than three blades has no passages that can be cut out");
    }
    let good = |v: f64| v.is_finite() && v > 0.0;
    if let Some(p) = &case.pressed {
        let known = good(p.pressure) && good(p.temperature);
        if !known || p.behind.is_empty() || !p.behind.iter().all(|b| good(*b)) {
            return Err(AnalysisError::BadInput("the state of the gas"));
        }
        let warm = p.walls.is_none_or(good) && p.blows.iter().all(|b| good(b.temperature));
        if !warm || !p.blows.iter().all(|b| b.amount.is_some()) {
            return refused(
                "walls have a temperature above absolute zero and blow in more than nothing",
            );
        }
        let even = |b: &RingBlow| b.holes.is_none() && matches!(b.amount, Blown::From { .. });
        if p.blows.iter().any(even) {
            return refused("only single holes are told the pressure behind them");
        }
        if !p
            .blows
            .iter()
            .filter_map(|b| b.holes.as_ref())
            .all(Holes::is_sound)
        {
            return refused(
                "holes lie on their face, have a diameter and stand at 3 to 90 degrees to the wall",
            );
        }
    } else if case.flows.is_empty() || !case.flows.iter().all(|q| good(*q)) {
        return refused("say how much passes the wheel: more than nothing");
    }
    if !(1..=32).contains(&case.gap_cells) {
        return Err(AnalysisError::BadInput("the cells across the gap"));
    }
    if case.swirl.abs() > 1.4 || !case.speed.is_finite() {
        return Err(AnalysisError::BadInput("the swirl or the speed"));
    }
    if case.leaves == Leaves::Outwards && !case.still.contains(&true) {
        return refused(
            "the fluid leaves outwards between a housing and the wall behind the wheel: draw the \
             housing as a body and mark it as still",
        );
    }
    if !good(case.fluid.density) || !good(case.fluid.viscosity) {
        return Err(AnalysisError::BadInput("the fluid"));
    }
    Ok(())
}

/// Computes the flows of `case` one after the other.
pub fn compute_ring(case: &RingCase, watch: &mut Watch) -> Result<RingOutcome, AnalysisError> {
    check(case)?;
    let passage = Passage::new(case, watch)?;
    let mut points = Vec::with_capacity(case.flows.len());
    let mut from = None;
    let alone = Beside::default();
    if let Some(gas) = &case.pressed {
        let rounds = pressed::TIMES * case.rounds;
        for behind in &gas.behind {
            if !(watch.stage)(Stage::Solve) {
                return Err(AnalysisError::Stopped);
            }
            let flow = passage.solve_gas(gas, *behind, &alone, from.take(), rounds, watch)?;
            from = Some(flow.as_start());
            points.push(passage.gas_point(&gas.gas, flow));
        }
        return Ok(passage.outcome(points));
    }
    for q in &case.flows {
        if !(watch.stage)(Stage::Solve) {
            return Err(AnalysisError::Stopped);
        }
        let flow = passage.solve(*q, &alone, from.take(), case.rounds, watch)?;
        points.push(passage.liquid_point(*q, &flow));
        from = Some(flow.as_start());
    }
    Ok(passage.outcome(points))
}

/// So many straight pieces that every passage gets the same, and that a gap over the
/// blades stays open.
fn segments(case: &RingCase, tip: f64) -> usize {
    let blades = f64::from(case.blades);
    let round = |n: f64| (n.clamp(SEGMENTS[0], SEGMENTS[1]) / blades).ceil() * blades;
    // A piece may leave the circle by a tenth of the gap.
    let off = 0.1 * case.gap.max(1e-3 * tip);
    round(std::f64::consts::PI / (2.0 * off / tip).sqrt()) as usize
}

impl<'a> Passage<'a> {
    fn new(case: &'a RingCase<'a>, watch: &mut Watch) -> Result<Passage<'a>, AnalysisError> {
        if !(watch.stage)(Stage::Mesh) {
            return Err(AnalysisError::Stopped);
        }
        let way = Way::of(case)?;
        let rows = Rows::new(&case.bodies);
        let coarse = Skins::new(&case.bodies, 96, f64::INFINITY, DRAWN).map_err(told)?;
        let far = (coarse.nodes.iter())
            .map(|n| way.flat(*n * PER_MM)[1])
            .fold(0.0, kangal_field::larger);
        let segments = segments(case, far / PER_MM);
        let of = |stands: bool| -> Result<Joined, AnalysisError> {
            let mut all: Vec<Box<dyn Walls>> = Vec::new();
            for (b, solid) in case.bodies.iter().enumerate() {
                let first = rows.wall(b, 0).unwrap_or_default();
                if case.still[b] == stands {
                    let own = skin(solid, segments, first, |_| true, false).map_err(told)?;
                    all.push(Box::new(own));
                }
            }
            Ok(Joined(all))
        };
        let (turns, still) = (of(false)?, of(true)?);
        let has_housing = case.still.contains(&true);
        let outline = Outline::find(
            case,
            &way,
            &coarse,
            &turns,
            has_housing.then_some(&still as &dyn Walls),
            |b, f| rows.wall(b, f),
        )?;
        let first = case.bodies.iter().map(|b| b.faces.len() as u32).sum();
        let (straight, pipe) = walls::straight(&outline, case.hub_goes_on, case.leaves, first);
        let walls = Passages {
            way,
            turns: Repeated::new(turns, way.through, way.on, case.blades),
            still: outline.housing.clone().map(|h| (still, h)),
            straight,
        };
        let room = room(case, &way, &outline)?;
        let near = near(case, &way, &outline, &walls);
        let fineness = Fineness {
            at_walls: case.cells.at_walls,
            in_gaps: halvings(case.gap_cells),
            across: case.gap_cells,
            allowed: case.cells.most,
            ..Fineness::even(near)
        };
        let stopped = watch.stopped;
        let region = build(&walls, &Room::Around(room), &fineness, &stopped)
            .map_err(|e| told(RoomError::Flow(e)))?;
        let skins =
            Skins::new(&case.bodies, segments.min(360), near / PER_MM, DRAWN).map_err(told)?;
        let speed = case.speed.abs() * outline.tip;
        let through =
            case.flows.iter().copied().fold(0.0, kangal_field::larger) / outline.tip.powi(2);
        let reynolds = speed.max(through) * outline.tip * case.fluid.density / case.fluid.viscosity;
        let stirred = match case.turbulence {
            Stirred::Told => reynolds > SWIRLS,
            // Rows of blades turn the flow by their losses too: never without friction.
            Stirred::Never | Stirred::Frictionless => false,
            Stirred::Always => true,
        };
        let mut notes = Vec::new();
        notes.extend(remarks::lost(&region, "A blade"));
        Ok(Passage {
            case,
            way,
            walls,
            skins,
            region,
            outline,
            more: [first, pipe],
            rows,
            stirred,
            notes,
            near,
            speed: case.speed,
        })
    }

    fn turning(&self) -> Axis {
        let axis = self.case.axis.normalize_or_zero();
        Axis {
            through: self.way.through,
            rate: axis * self.speed,
        }
    }

    /// Does the wall at `place` turn with the wheel?
    fn turns(&self, place: Place) -> bool {
        match place {
            Place::Wall(w) if w >= self.more[0] => w < self.more[1],
            Place::Wall(w) => !self.case.still[self.rows.whose(w).0 as usize],
            Place::Side(0) => self.outline.bore > 0.0,
            _ => false,
        }
    }

    /// Those that turn with the wheel, with their conditions.
    fn turning_walls(&self) -> Vec<(Place, Condition)> {
        let wall = Wall {
            motion: Motion::Turning(self.turning()),
            ..Wall::default()
        };
        let all = self.region.mesh.places().into_iter();
        all.filter(|p| self.turns(*p))
            .map(|p| (p, Condition::Wall(wall.clone())))
            .collect()
    }

    /// The end of the room that is a wall and stands still. A housing may take all of its
    /// place: then no fluid touches it.
    fn end_wall(&self) -> Option<Place> {
        let wall = match self.case.leaves {
            Leaves::Along => OUTER,
            Leaves::Outwards => BACK,
        };
        let mut touched = self.region.mesh.bounds.iter();
        touched.any(|b| b.place == wall).then_some(wall)
    }

    /// How fast what comes goes round, over its speed along the way.
    fn swirl(&self) -> f64 {
        self.case.swirl.tan() * self.turning().rate.dot(self.way.on).signum()
    }

    fn solver_case(&self, flow: f64, beside: &Beside) -> Case {
        let mesh = &self.region.mesh;
        let mut out = Case::new(self.case.fluid);
        if self.stirred {
            out.turbulence = Turbulence::Sst;
        }
        let turning = self.turning();
        out.zones = vec![Zone {
            shape: Shape::Everywhere,
            rule: Rule::Turning(turning),
        }];
        out.conditions = self.turning_walls();
        if self.outline.bore == 0.0 {
            out.conditions.push((INNER, Condition::Symmetry));
        }
        let still = Condition::Wall(Wall::default());
        let leaves = match &beside.leaves {
            None => Condition::Pressure(0.0, Entering::default()),
            Some(s) => {
                let by = s.by_place(self.way, Height::of(mesh, &self.way, self.exit()));
                let by = ByPlace(Arc::new(move |p| by(p).pressure));
                Condition::PressureBy(by, Entering::default())
            }
        };
        out.conditions.push((self.exit(), leaves));
        out.conditions.extend(self.end_wall().map(|w| (w, still)));
        // One passage of all, evenly over what is open.
        let flow = flow / f64::from(self.case.blades);
        let speed = flow / area(mesh, FRONT);
        let even = Spread::even(Level {
            speed: DVec3::new(speed, 0.0, speed * self.swirl()),
            ..Level::default()
        });
        let comes = beside.comes.as_ref().unwrap_or(&even);
        let comes = Velocity::Field(Arc::new(comes.comes_in(mesh, self.way, FRONT, flow)));
        (out.conditions).push((FRONT, Condition::Velocity(comes, Entering::default())));
        out
    }

    fn solve(
        &self,
        flow: f64,
        beside: &Beside,
        start: Option<Start>,
        rounds: usize,
        watch: &mut Watch,
    ) -> Result<kangal_flow::Flow, AnalysisError> {
        let options = Options {
            rounds,
            tolerance: SETTLED,
            start,
            ..Options::default()
        };
        let stopped = watch.stopped;
        let mut inner = kangal_flow::Watch {
            stopped: &stopped,
            round: &mut flow_rounds(options.tolerance),
        };
        solve(
            &self.region.mesh,
            &self.solver_case(flow, beside),
            &options,
            &mut inner,
        )
        .map_err(|e| told(RoomError::Flow(e)))
    }
}

/// m²
fn area(mesh: &Mesh, place: Place) -> f64 {
    let own = mesh.bounds.iter().filter(|b| b.place == place);
    own.map(|b| b.area.length())
        .sum::<f64>()
        .max(f64::MIN_POSITIVE)
}

/// The part of a ring the fluid is computed in.
fn room(case: &RingCase, way: &Way, o: &Outline) -> Result<Around, AnalysisError> {
    let hair = HAIR * o.tip;
    let front = o
        .housing
        .as_ref()
        .map_or(o.ends[0], |h| h.ends[0].min(o.ends[0]));
    let back = o
        .housing
        .as_ref()
        .map_or(o.ends[1], |h| h.ends[1].max(o.ends[1]));
    let (outer, behind) = match (case.leaves, &o.housing) {
        (Leaves::Along, None) => (
            // A ring around the blades turns: the pipe goes on from it.
            if case.gap > 0.0 {
                o.tip + case.gap * PER_MM
            } else {
                o.tip - hair
            },
            back + case.behind * o.tip,
        ),
        (Leaves::Along, Some(h)) => (h.within - hair, back + case.behind * o.tip),
        (Leaves::Outwards, h) => {
            let far = h.as_ref().map_or(0.0, |h| h.far) - hair;
            if far < 1.02 * o.tip {
                return Err(AnalysisError::Condition(
                    "the housing has to reach beyond the rim of the wheel, by a tenth of its radius \
                     or more: there the pressure is taken"
                        .into(),
                ));
            }
            // In the back of the wheel, level with its rim behind it.
            (far, o.floor - hair)
        }
    };
    let inner = if o.bore > 0.0 {
        o.bore + hair
    } else {
        0.02 * o.tip
    };
    let [first, last] = case.cut.map(|c| c.map(|c| c * PER_MM));
    let along = [
        first.unwrap_or(front - case.before.max(0.05) * o.tip),
        last.unwrap_or(behind),
    ];
    if outer <= inner || along[1] <= along[0] {
        return Err(AnalysisError::BadInput("the room around the wheel"));
    }
    Ok(Around {
        through: way.through,
        axis: way.on,
        from: way.zero,
        angle: way.pitch,
        radius: [inner, outer],
        along,
        openings: Vec::new(),
        inside: false,
    })
}

/// How large the cells are away from the walls, m.
fn near(case: &RingCase, way: &Way, o: &Outline, walls: &dyn Walls) -> f64 {
    if let Some(own) = case.cells.size {
        return own.max(1e-3) * PER_MM;
    }
    let span = o.tip - o.widest_hub.max(o.bore);
    let arc = way.pitch * (o.tip - 0.5 * span);
    let high = match case.leaves {
        Leaves::Along => span,
        // The breadth at the rim, asked in the middle between two walls.
        Leaves::Outwards => {
            let step = 0.005 * o.tip;
            let open = |k: usize| {
                let q = o.floor - step * (k as f64 + 0.5);
                walls.nearest(way.at([q, 1.01 * o.tip], 0.0)).distance > 0.0
            };
            step * (0..200).take_while(|k| open(*k)).count().max(2) as f64
        }
    };
    arc.min(high).min(o.tip) / (ACROSS * case.cells.finer.max(0.1))
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! The air of a room (docs/design/air-of-rooms.md): gases that mix into it, its moisture and
//! what settles on cold walls, how old it is, and how people feel in it.

use super::case::{FlowCase, FluidPlace, Passes, Warmth};
use super::compute::FlowRoom;
use crate::AnalysisError;
use glam::DVec3;
use kangal_flow::air::{draught, relative, speed_felt, Comfort, Draught};
use kangal_flow::{Dew, Flow, Gases, Mixed, Place, GASES};

/// kg/kmol, of dry air.
const AIR: f64 = kangal_flow::air::MOLAR_AIR;
/// Heat that water gives off where it settles, J/kg, near 20 °C.
const LATENT: f64 = 2.45e6;
/// More of other gases than this and the air is hardly air any more.
const MUCH: f64 = 0.05;
/// Heights above the floor at which people feel the air: ankles, middle and neck of someone
/// who sits, m.
const HEIGHTS: [f64; 3] = [0.1, 0.6, 1.1];
/// The air so near to such a height counts for it, m, when the cells are no larger.
const NEAR: f64 = 0.05;
/// People are where the air is this far above the floor at most, m.
const OCCUPIED: f64 = 1.8;
/// Where nothing is known of the eddies: the usual of a room with mixed air, percent.
const SWINGS: f64 = 40.0;
/// What the formula of the draught knows of it.
const KNOWN_SWINGS: [f64; 2] = [10.0, 60.0];
/// More dissatisfied people than this percentage is no good room.
const TENTH: f64 = 10.0;

/// What is asked of the air; nothing by default.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct RoomAir {
    pub mixture: Option<Mixture>,
    /// How long ago the air in each place came in.
    pub age: bool,
    pub people: Option<People>,
}

/// Gases beside the air, [`GASES`] at most.
#[derive(Clone, Debug, PartialEq)]
pub struct Mixture {
    pub kinds: Vec<Mixed>,
    /// What the mixture weighs moves the flow, against this, m/s²; `None`: it does not.
    pub weighs: Option<DVec3>,
    /// The number of the one that is water, which settles on cold walls.
    pub water: Option<usize>,
    /// Around, absolute, Pa.
    pub around: f64,
}

/// Who is in the room.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct People {
    /// What the body makes, and what of it goes into outward work, met; the clothes, clo.
    pub met: f64,
    pub work: f64,
    pub clo: f64,
    /// Relative, 0 to 1; where vapour is carried it is that instead.
    pub humidity: f64,
    pub draught: Draught,
    /// Away from the floor, of length one.
    pub up: DVec3,
}

/// What came of it.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct AirOutcome {
    pub age: Option<Aged>,
    /// Water that settles on the walls, kg/s; `None` where none could.
    pub dew: Option<f64>,
    /// The wettest place: relative humidity, 0 to 1.
    pub wettest: Option<f64>,
    /// By height above the floor.
    pub felt: Vec<FeltAt>,
    /// The part of the air people are in, up to 1.8 m, where more than a tenth of them would
    /// not be content.
    pub poor: Option<f64>,
}

#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Aged {
    /// Mean of the room, of the air that leaves, and the oldest, s.
    pub mean: f64,
    pub leaves: f64,
    pub oldest: f64,
    /// Where that is, mm.
    pub oldest_at: DVec3,
    /// How long it takes to change all air of the room, s.
    pub changes_in: f64,
    /// The time the air needs at the least over that: 1 where it goes through as a plug, 0.5
    /// where all is stirred, less with short cuts.
    pub worth: f64,
}

/// Means over the air at one height.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct FeltAt {
    /// Above the floor, m.
    pub height: f64,
    /// °C, m/s, and the relative humidity, 0 to 1.
    pub air: f64,
    pub speed: f64,
    pub humidity: f64,
    /// Mean vote, and of a hundred people so many are not content.
    pub vote: f64,
    pub dissatisfied: f64,
    /// So many are troubled by the draught; `None` outside of what the formula knows.
    pub draught: Option<f64>,
    /// All is within what the formulas were made for.
    pub within: bool,
}

fn refused(why: &str) -> AnalysisError {
    AnalysisError::Condition(why.into())
}

/// What is not computed together, by name.
pub(super) fn check(case: &FlowCase) -> Result<(), AnalysisError> {
    let own = &case.air;
    if *own == RoomAir::default() {
        return Ok(());
    }
    if case.gas.is_some() || case.fire.is_some() {
        return Err(refused(
            "gases that mix, the age of the air and how people feel are computed of slow air that \
             does not burn: switch off that it is pressed together, and the fuel",
        ));
    }
    if own.mixture.is_some() && !case.matter.others.is_empty() {
        return Err(refused(
            "gases mix into the one fluid of a case: leave out the other fluids",
        ));
    }
    let around = matches!(case.place, FluidPlace::Around(_));
    if around && (own.age || own.people.is_some()) {
        return Err(refused(
            "the age of the air and how people feel belong to a room: take a flow through a part",
        ));
    }
    let leaves = |p: &Passes| match p {
        Passes::Open(_) => true,
        Passes::Speed(v) | Passes::Volume(v) | Passes::Mass(v) => *v < 0.0,
    };
    if own.age && !case.ends.iter().any(|e| leaves(&e.passes)) {
        return Err(refused(
            "in a room without a way out the air grows older for ever: give it an opening",
        ));
    }
    if own.people.is_some() && case.warmth == Warmth::None {
        return Err(refused(
            "how people feel hangs on the temperatures: switch the heat of the flow on",
        ));
    }
    Ok(())
}

impl RoomAir {
    /// In the terms of the solver. `warm`: with heat, so that there can be dew.
    pub(super) fn gases(&self, warm: bool) -> Option<Gases> {
        let own = self.mixture.as_ref()?;
        Some(Gases {
            kinds: own.kinds.clone(),
            medium: AIR,
            weighs: own.weighs,
            dew: own.water.filter(|_| warm).map(|which| Dew {
                which,
                pressure: own.around,
                zero: 0.0,
            }),
        })
    }

    /// The density of what enters with these parts of the gases, over that of the air.
    pub(super) fn lighter(&self, gases: &[f64; GASES]) -> f64 {
        let own = self.gases(false).filter(|g| g.weighs.is_some());
        own.map_or(1.0, |g| g.lighter(|k| gases[k]))
    }
}

/// The relative humidity in a cell, 0 to 1.
fn humidity(of: &FlowRoom, flow: &Flow, cell: usize) -> Option<f64> {
    let mixture = of.case.air.mixture.as_ref()?;
    let vapour = flow.gases.get(mixture.water?)?;
    let t = flow.temperature.get(cell)?;
    Some(relative(vapour[cell], *t, mixture.around))
}

/// The mean temperature of the walls, by their area, °C.
fn walls(flow: &Flow) -> f64 {
    let all = flow.walls.iter().filter(|w| w.temperature.is_finite());
    let (sum, area) = all.fold((0.0, 0.0), |(s, a), w| {
        let own = w.area.length();
        (s + own * w.temperature, a + own)
    });
    sum / area.max(f64::MIN_POSITIVE)
}

impl People {
    fn at(&self, of: &FlowRoom, flow: &Flow, walls: f64, cell: usize) -> Option<Comfort> {
        let own = Comfort {
            air: *flow.temperature.get(cell)?,
            walls,
            speed: speed_felt(flow.velocity[cell].length(), self.met),
            vapour: 0.0,
            met: self.met,
            work: self.work,
            clo: self.clo,
        };
        Some(own.with_humidity(humidity(of, flow, cell).unwrap_or(self.humidity)))
    }
}

/// The mean vote of people in each cell; empty when nobody is asked.
pub(super) fn votes(of: &FlowRoom, flow: &Flow) -> Vec<f64> {
    let Some(people) = &of.case.air.people else {
        return Vec::new();
    };
    if flow.temperature.is_empty() {
        return Vec::new();
    }
    let walls = walls(flow);
    (0..of.region.mesh.fluid)
        .map(|c| {
            let own = people.at(of, flow, walls, c).and_then(|c| c.felt());
            // Beyond -3 and 3 there is no name for it.
            own.map_or(0.0, |f| f.vote.clamp(-3.0, 3.0))
        })
        .collect()
}

pub(super) fn outcome(of: &FlowRoom, flow: &Flow) -> Option<AirOutcome> {
    let own = &of.case.air;
    if *own == RoomAir::default() {
        return None;
    }
    let mut out = AirOutcome {
        age: own.age.then(|| aged(of, flow)),
        ..AirOutcome::default()
    };
    let wet = (0..of.region.mesh.fluid).filter_map(|c| humidity(of, flow, c));
    out.wettest = wet.reduce(kangal_field::larger);
    out.dew = out
        .wettest
        .map(|_| flow.dew.iter().map(|d| d.1).sum::<f64>());
    if let Some(p) = own.people.as_ref().filter(|_| !flow.temperature.is_empty()) {
        feel(of, flow, p, &mut out);
    }
    Some(out)
}

fn aged(of: &FlowRoom, flow: &Flow) -> Aged {
    let mesh = &of.region.mesh;
    let cells = || flow.age.iter().zip(&mesh.volume);
    let volume: f64 = cells().map(|c| c.1).sum();
    let mean = cells().map(|(a, v)| a * v).sum::<f64>() / volume.max(f64::MIN_POSITIVE);
    let leaving = || flow.openings.iter().filter(|o| o.mass_flow < 0.0);
    let mass: f64 = leaving().map(|o| o.mass_flow).sum();
    let leaves = match mass < 0.0 {
        true => leaving().map(|o| o.mass_flow * o.age).sum::<f64>() / mass,
        false => 0.0,
    };
    let (cell, oldest) =
        (flow.age.iter().enumerate())
            .fold((0, 0.0), |m, (i, a)| if *a > m.1 { (i, *a) } else { m });
    // Twice the mean age of the room, whatever way the air takes (Etheridge & Sandberg).
    let changes_in = 2.0 * mean;
    Aged {
        mean,
        leaves,
        oldest,
        oldest_at: mesh.centre[cell] / super::PER_MM,
        changes_in,
        worth: match changes_in > 0.0 {
            true => leaves / changes_in,
            false => 0.0,
        },
    }
}

fn feel(of: &FlowRoom, flow: &Flow, p: &People, out: &mut AirOutcome) {
    let mesh = &of.region.mesh;
    let above = |c: usize| mesh.centre[c].dot(p.up);
    let half = |c: usize| 0.5 * mesh.volume[c].cbrt();
    let floor = (0..mesh.fluid)
        .map(|c| above(c) - half(c))
        .fold(f64::INFINITY, f64::min);
    let walls = walls(flow);
    for height in HEIGHTS {
        // Volume, temperature, speed, humidity, swings.
        let mut sum = [0.0; 5];
        for c in 0..mesh.fluid {
            if (above(c) - floor - height).abs() > half(c).max(NEAR) {
                continue;
            }
            let v = mesh.volume[c];
            let speed = flow.velocity[c].length();
            let swings = flow.turbulence.as_ref().map(|t| {
                // Of the fluctuations along one direction.
                let own = (2.0 / 3.0 * t.k[c].max(0.0)).sqrt();
                100.0 * own / speed.max(1e-3)
            });
            let [low, high] = KNOWN_SWINGS;
            let own = [
                1.0,
                flow.temperature[c],
                speed,
                humidity(of, flow, c).unwrap_or(p.humidity),
                swings.unwrap_or(SWINGS).clamp(low, high),
            ];
            for (s, o) in sum.iter_mut().zip(own) {
                *s += v * o;
            }
        }
        // The room is not so high.
        if sum[0] <= 0.0 {
            continue;
        }
        let [_, air, speed, humid, swings] = sum.map(|s| s / sum[0]);
        let own = Comfort {
            air,
            walls,
            speed: speed_felt(speed, p.met),
            vapour: 0.0,
            met: p.met,
            work: p.work,
            clo: p.clo,
        };
        let Some(felt) = own.with_humidity(humid).felt() else {
            continue;
        };
        out.felt.push(FeltAt {
            height,
            air,
            speed,
            humidity: humid,
            vote: felt.vote,
            dissatisfied: felt.dissatisfied,
            draught: draught(air, speed, swings, p.draught),
            within: felt.within,
        });
    }
    let (mut poor, mut whole) = (0.0, 0.0);
    for c in (0..mesh.fluid).filter(|c| above(*c) - floor <= OCCUPIED) {
        whole += mesh.volume[c];
        let felt = p.at(of, flow, walls, c).and_then(|c| c.felt());
        if felt.is_none_or(|f| f.dissatisfied > TENTH) {
            poor += mesh.volume[c];
        }
    }
    out.poor = (whole > 0.0).then(|| poor / whole);
}

/// What a reader of the numbers must know of the method.
pub(super) fn remarks(of: &FlowRoom, flow: &Flow, out: &AirOutcome) -> Vec<String> {
    let mut said = Vec::new();
    let own = &of.case.air;
    if own.mixture.is_some() {
        let brought = of.case.ends.iter().map(|e| e.gases.iter().sum::<f64>());
        if brought.fold(0.0, kangal_field::larger) > MUCH {
            said.push(
                "The mixture has the viscosity, the conductivity and the heat capacity of the air \
                 alone: with this much of other gases, helium and hydrogen above all, take the \
                 result for a first look"
                    .to_owned(),
            );
        }
        if own.mixture.as_ref().is_some_and(|m| m.weighs.is_none()) {
            said.push("The gases go with the air and do not change what it weighs".to_owned());
        }
    }
    if let Some(part) = flow.clipped {
        said.push(format!(
            "The parts of the gases left what can be, none to all, by {part:.1e} of all of them and \
             were cut off there: smaller cells help"
        ));
    }
    if let Some(dew) = out.dew.filter(|d| *d > 0.0) {
        let place = |p: &Place| matches!(p, Place::Wall(_));
        let walls = flow.dew.iter().filter(|d| place(&d.0)).count();
        said.push(format!(
            "{:.3} g/h of water settle on {walls} cold faces. The {:.3} W this gives off are not \
             handed to the walls, which would warm them a little, and no drops run or dry",
            3.6e6 * dew,
            LATENT * dew
        ));
    }
    if out.wettest.is_some_and(|w| w > 1.0) {
        said.push(
            "In places the air holds more vapour than it can: mist would form there, which is not \
             computed"
                .to_owned(),
        );
    }
    if let Some(p) = &own.people {
        said.push(format!(
            "The walls are felt with their mean temperature, {:.1} °C, everywhere: beside a cold \
             window or a radiator it is worse than said",
            walls(flow)
        ));
        if out.felt.iter().any(|f| !f.within) {
            said.push(
                "The mean vote was found with people at 10 to 30 °C, below 1 m/s, 0.8 to 4 met, up \
                 to 2 clo and 2700 Pa of vapour, and counts from -2 to 2: some of this room lies \
                 outside"
                    .to_owned(),
            );
        }
        if out.felt.iter().any(|f| f.draught.is_none()) {
            said.push(
                "The draught is told from 20 to 26 °C and below 0.5 m/s only: that is where people \
                 were asked"
                    .to_owned(),
            );
        } else {
            said.push(
                match p.draught {
                    Draught::Usual => "The draught by 3.413, 0.369 and the power 0.622",
                    Draught::Older => "The draught by 3.14, 0.37 and the power 0.62",
                }
                .to_owned(),
            );
        }
    }
    said
}

/// The part of the mass that is vapour in air of this relative humidity (0 to 1) at the
/// pressure `around`, Pa.
pub fn vapour_in(celsius: f64, relative: f64, around: f64) -> f64 {
    kangal_flow::air::share_of(relative * kangal_flow::air::saturated(celsius), around)
}

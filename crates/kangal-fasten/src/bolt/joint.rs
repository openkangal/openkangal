// SPDX-License-Identifier: AGPL-3.0-or-later
//! One bolt with the parts it clamps, judged at the least and the largest
//! preload. A computation gives the forces at the middle one; both bounds
//! follow from it, because the load changes tension and clamping by the same
//! amount whatever the preload is, as long as the joint stays closed.

use super::shank::{self, Plate, Row, RESERVE};
use super::thread::{Engagement, Strengths, Thread};
use super::tightening::Preload;
use crate::error::{check, not_negative, positive, FastenError};
use crate::verdict::Verdict;
use std::f64::consts::PI;

/// What the bolt presses together.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Clamped {
    /// The head presses on the ring between these diameters, mm.
    pub head: f64,
    pub hole: f64,
    /// The pressure the material under the head stands, MPa.
    pub bearing: f64,
    /// Friction between the parts, and how many faces between them slip
    /// together; 0: nothing is known of such faces, and friction holds
    /// nothing.
    pub friction: f64,
    pub faces: usize,
}

/// What the loads do to the bolt, from a computation or by hand.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub struct Loads {
    /// How much the tension of the bolt rises, at the most and the least of
    /// the loads, N.
    pub tension: [f64; 2],
    /// How much the force between the parts falls at the most, N.
    pub unclamped: f64,
    /// The force along the faces this bolt has to hold by friction, N.
    pub shear: f64,
    /// The moment that bends the shank, at its worse end, N·mm.
    pub bending: f64,
    /// The clamping force that must be left, as for a seal, N.
    pub kept: f64,
}

impl Loads {
    /// From the axial load on the bolt and the part of it the bolt takes, as
    /// calculated by hand.
    pub fn by_factor(axial: f64, factor: f64, shear: f64) -> Loads {
        Loads {
            tension: [factor * axial, 0.0],
            unclamped: (1.0 - factor) * axial,
            shear,
            bending: 0.0,
            kept: 0.0,
        }
    }
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct BoltCase {
    pub thread: Thread,
    pub strengths: Strengths,
    pub preload: Preload,
    /// Friction in the thread.
    pub friction: f64,
    pub clamped: Clamped,
    pub engaged: Option<Engagement>,
    /// The parts it goes through, where they are known: for their holes.
    pub plates: [Option<Plate>; 2],
    /// How the bolts of the joint stand, for these holes.
    pub row: Row,
    pub loads: Loads,
}

#[derive(Clone, Debug, PartialEq)]
pub struct BoltVerdict {
    pub demands: Vec<Verdict>,
    /// The force between the parts that is left with the least preload; below
    /// zero they part.
    pub left: f64,
    /// Does friction keep the shear from the shank, with a reserve?
    pub held: bool,
    /// The largest tension of the bolt.
    pub largest: f64,
    /// The engaged length that would hold as much as the bolt, mm.
    pub length: Option<f64>,
    pub notes: Vec<String>,
}

/// Half of the torsion of tightening is counted while the loads act, as VDI
/// 2230 recommends.
const TORSION_LEFT: f64 = 0.5;

/// The amplitude the thread of a bolt rolled before its heat treatment
/// stands for ever, MPa: VDI 2230 part 1 (2015), compared with the help of
/// two programs that name it, not with the guideline itself.
fn endurance(diameter: f64) -> f64 {
    0.85 * (150.0 / diameter + 45.0)
}

/// Bolts from this tensile strength on are hardened, MPa: [`endurance`] is
/// for the classes 8.8 to 12.9.
const HARDENED: f64 = 800.0;

/// Less shear than this, N, and less bending stress, MPa, is not worth a word.
const SHEAR_COUNTS: f64 = 1.0;
const BENDING_COUNTS: f64 = 1.0;

/// Where the shear goes, in words.
fn shank_notes(shear: f64, joined: bool, held: bool) -> Vec<String> {
    if shear < SHEAR_COUNTS {
        return Vec::new();
    }
    let on_shank = "its thread is taken to stand in the cut, and it is judged after EN 1993-1-8, \
                    table 3.4. How often that shear comes and goes is not judged";
    vec![match (held, joined) {
        (true, _) => format!(
            "Friction holds the shear of {shear:.0} N with a reserve of {RESERVE}: it does not \
             reach the shank and is not in its stress"
        ),
        (false, true) => format!(
            "Friction does not hold the shear of {shear:.0} N with a reserve of {RESERVE}: the \
             shank carries it; {on_shank}"
        ),
        (false, false) => {
            format!("No friction is counted, so the shank carries the shear of {shear:.0} N; {on_shank}")
        }
    }]
}

/// How the shank is bent, in words.
fn bending_note(moment: f64, stress: f64, held: bool) -> Option<String> {
    (stress >= BENDING_COUNTS).then(|| {
        let counts = match held {
            true => {
                "its half is in the swing of the stress, not in the stress under the loads, as in \
                 VDI 2230"
            }
            false => "it is in the stress under the loads, and its half in the swing",
        };
        format!(
            "The shank is bent by {:.2} N m, {stress:.0} MPa at the edge of its thread: {counts}. \
             What tightening alone bends is in it",
            moment / 1000.0
        )
    })
}

/// Judges one bolt.
pub fn judge_bolt(case: &BoltCase) -> Result<BoltVerdict, FastenError> {
    let (thread, loads, clamped) = (&case.thread, &case.loads, &case.clamped);
    thread.checked()?;
    case.preload.checked()?;
    let yielding = positive(case.strengths.yielding, "the yield strength of a bolt")?;
    let tensile = positive(case.strengths.tensile, "the tensile strength of a bolt")?;
    not_negative(case.friction, "the friction in a thread")?;
    not_negative(clamped.friction, "the friction between the parts")?;
    not_negative(loads.kept, "the clamping force that must be left")?;
    not_negative(loads.bending, "the bending of a bolt")?;
    let pressed = PI / 4.0 * (clamped.head.powi(2) - clamped.hole.powi(2));
    positive(pressed, "the ring under the head of a bolt")?;
    let numbers = [
        loads.unclamped,
        loads.shear,
        loads.tension[0],
        loads.tension[1],
    ];
    check(numbers.iter().all(|v| v.is_finite()), "loads on a bolt")?;

    let (area, d) = (thread.area(), thread.carrying());
    let more = loads.tension[0].max(loads.tension[1]);
    let largest = case.preload.largest() + more.max(0.0);
    let (least, taken) = (case.preload.least(), loads.unclamped.max(0.0));
    let left = least - loads.unclamped;
    let twist = |force: f64| {
        let torque = force * thread.thread_arm(case.friction);
        torque / (PI / 16.0 * d.powi(3))
    };
    let tightened =
        (case.preload.largest() / area).hypot(3f64.sqrt() * twist(case.preload.largest()));
    let torsion = TORSION_LEFT * twist(case.preload.largest());
    let grip = clamped.friction * clamped.faces as f64 * left.max(0.0);
    let shear = loads.shear.abs();
    // With a reserve friction keeps the shear from the shank.
    let held = clamped.faces > 0 && RESERVE * shear <= grip;
    let bent = loads.bending / (PI / 32.0 * d.powi(3));
    let (cut, leaning) = if held {
        (0.0, 0.0)
    } else {
        (shear / area, bent)
    };
    let working = (largest / area + leaning).hypot(3f64.sqrt() * (torsion + cut));
    let swing = 0.5 * ((loads.tension[0] - loads.tension[1]).abs() / area + bent);

    let mut demands = Vec::new();
    if clamped.faces > 0 {
        demands.push(Verdict::force(
            "The parts stay together",
            taken + loads.kept,
            least,
        ));
        demands.push(Verdict::force("The parts do not slip", shear, grip));
    }
    demands.extend([
        Verdict::new("Stress while tightening", tightened, 0.9 * yielding),
        Verdict::new("Stress under the loads", working, yielding),
        Verdict::new("Swing of the stress", swing, endurance(thread.diameter)),
        Verdict::new(
            "Pressure under the head",
            largest / pressed,
            positive(clamped.bearing, "the pressure the parts stand")?,
        ),
    ]);
    if !held {
        let pull = loads.tension[0] + loads.unclamped;
        let on = (thread, &case.strengths);
        demands.extend(shank::judge(on, [shear, pull], (&case.plates, case.row))?);
    }
    let mut length = None;
    if let Some(engaged) = &case.engaged {
        let strong = tensile * area;
        let holds = thread.stripped(tensile, engaged)?;
        demands.push(Verdict::force(
            "The thread does not strip",
            largest,
            holds[0].min(holds[1]),
        ));
        length = Some(thread.length_for(strong, tensile, engaged.tensile)?);
    }
    let mut notes = shank_notes(shear, clamped.faces > 0, held);
    if !held && shear > 0.0 {
        let on = (thread.diameter, case.strengths.counted);
        notes.extend(shank::row_note(on, &case.plates, case.row)?);
    }
    notes.extend(bending_note(loads.bending, bent, held));
    if case.engaged.is_some() {
        notes.push(
            "Threads are taken to shear at 0.5 of the tensile strength, the usual rule; tables \
             for bolts go from 0.60 to 0.72. The sizes are the nominal ones, without tolerances"
                .to_string(),
        );
    }
    if tensile < HARDENED {
        notes.push(
            "The swing its thread stands is known for hardened bolts, class 8.8 to 12.9; this one is softer"
                .to_string(),
        );
    }
    if left < 0.0 {
        notes.push(
            "With the least preload the parts come apart: the bolt then takes the whole load, \
             more than is judged here"
                .to_string(),
        );
    }
    if let (Some(needed), Some(engaged)) = (length, &case.engaged) {
        if engaged.length < needed {
            notes.push(format!(
                "The thread strips before the bolt breaks; {needed:.1} mm of thread would hold as \
                 much as the bolt"
            ));
        }
    }
    Ok(BoltVerdict {
        demands,
        left,
        held,
        largest,
        length,
        notes,
    })
}

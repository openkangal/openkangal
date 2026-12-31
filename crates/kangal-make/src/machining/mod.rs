// SPDX-License-Identifier: AGPL-3.0-or-later
//! Machining (docs/design/manufacturability.md, "Machining"): milling on
//! three axes, on three with a tilting table, and turning with driven tools.

mod clamped;
mod corners;
mod cover;
pub mod drills;
pub mod holding;
mod holes;
mod pushed;
pub mod reach;
pub mod setups;
mod shut;
mod thin;
pub mod turning;

pub(crate) use corners::{distinct, together};
pub use holding::{Held, Hold, Kind};
pub use setups::{Plan, Setup};
pub use turning::Turned;

use crate::finding::{sorted, Finding, Place, Rule, Weight};
use crate::part::Part;
use crate::round::{holes_and_corners, Hole};
use crate::shop::{Limit, Shop, Stuff, Unit};
use crate::walls;

/// The machine.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq)]
pub enum Machine {
    /// Three axes: one direction in each clamping.
    #[default]
    ThreeAxes,
    /// Three axes and a table that tilts between the cuts.
    Tilting,
    /// A lathe with driven tools: what is round is turned, the rest milled.
    Lathe,
}

/// What machining a part comes to.
#[derive(Clone, Debug)]
pub struct Machined {
    pub findings: Vec<Finding>,
    pub plan: Plan,
    pub turned: Option<Turned>,
    pub holes: Vec<Hole>,
}

impl Machined {
    /// Clampings, the lathe's own among them.
    pub fn setups(&self) -> usize {
        self.plan.setups.len() + usize::from(self.turned.is_some())
    }
}

/// What is asked of a part.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Asked {
    pub machine: Machine,
    pub stuff: Stuff,
    /// Young's modulus and Poisson's ratio, where the material is known.
    pub elastic: Option<[f64; 2]>,
    pub hold: Hold,
}

/// The check without a look at what holds the part.
pub fn check(part: &Part, shop: &Shop, machine: Machine, stuff: Stuff) -> Machined {
    let asked = Asked {
        machine,
        stuff,
        ..Asked::default()
    };
    check_as(part, shop, &asked)
}

pub fn check_as(part: &Part, shop: &Shop, asked: &Asked) -> Machined {
    let (machine, stuff) = (asked.machine, asked.stuff);
    let (holes, rounds) = holes_and_corners(part);
    let turned = (machine == Machine::Lathe)
        .then(|| turning::turned(part))
        .flatten();
    let done = match &turned {
        Some(t) => t.reached.clone(),
        None => vec![false; part.spots.len()],
    };
    let tilt = match machine {
        Machine::Tilting => shop.get(Limit::TableTilt).to_radians(),
        _ => 0.0,
    };
    let mills = corners::Mills::of(shop);
    let round = match &turned {
        Some(t) => t.faces.clone(),
        None => vec![false; part.solid.faces.len()],
    };
    let todo = setups::todo(part, &holes, &mills.cutters, done, &round);
    let plan = match asked.hold.kinds.is_empty() {
        true => setups::plan(part, &todo, tilt),
        false => {
            let begun = turned.is_some();
            let held = holding::ways(part, &holes, &todo.tried, shop, &asked.hold, begun);
            clamped::plan(part, &todo, held, &mills.cutters, tilt)
        }
    };

    let mut is_hole = vec![false; part.solid.faces.len()];
    for f in holes.iter().flat_map(|h| &h.faces) {
        is_hole[*f] = true;
    }
    let mut findings = shut::check(part, &plan, &rounds, &mills.cutters, &todo.tried);
    findings.extend(corners::sharp(part, shop, &mills, &plan, turned.as_ref()));
    findings.extend(corners::rounds(part, &mills, &plan, &rounds));
    findings.extend(corners::gaps(
        part,
        &mills,
        &plan,
        &walls::over(part),
        &is_hole,
    ));
    let [least, ..] = stuff.limits();
    let through = walls::through(part);
    findings.extend(thin::check(part, &plan, &through, shop.get(least)));
    let metal = (stuff, asked.elastic);
    findings.extend(pushed::check(part, &plan, &through, shop, &mills, metal));
    findings.extend(holes::check(shop, &holes));
    let mut made = Machined {
        findings: Vec::new(),
        plan,
        turned,
        holes,
    };
    findings.extend(many(part, shop, &made));
    findings.extend(slender(part, shop, &made));
    made.findings = sorted(findings);
    made
}

/// More clampings than the shop likes; the place is what the last one is for.
fn many(part: &Part, shop: &Shop, made: &Machined) -> Option<Finding> {
    let (count, most) = (made.setups() as f64, shop.get(Limit::SetupsMost));
    let last = made.plan.setups.last().filter(|_| count > most)?;
    let at = part.middle(*last.faces.first()?);
    let place = Place::faces(last.faces.clone(), at);
    let rule = Rule::ManySetups;
    Some(Finding::new(
        rule,
        Weight::Costly,
        place,
        [count, most],
        Unit::Count,
    ))
}

/// A turned part that whips.
fn slender(part: &Part, shop: &Shop, made: &Machined) -> Option<Finding> {
    let t = made.turned.as_ref()?;
    let ratio = t.length / t.diameter.max(f64::MIN_POSITIVE);
    let most = shop.get(Limit::TurnSlender);
    if ratio <= most {
        return None;
    }
    let faces: Vec<_> = (0..t.faces.len()).filter(|f| t.faces[*f]).collect();
    let at = part.middle(*faces.first()?);
    let place = Place::faces(faces, at);
    let rule = Rule::Slender;
    Some(Finding::new(
        rule,
        Weight::Costly,
        place,
        [ratio, most],
        Unit::Ratio,
    ))
}

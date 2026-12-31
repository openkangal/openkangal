// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the study says, as `kangal-network` takes it: SI units, and the parts
//! by their places instead of the numbers the user gave them.

use super::machines::{Drawn, Wheels};
use super::places::{self, Places};
use super::{drive, links, metal};
use crate::analysis::{Item, Load, Settings, NETWORK};
use crate::engines::Job;
use kangal_analysis::AnalysisError;
use kangal_network::{Curve, How, Network, Run, Start};
use std::collections::BTreeMap;
use std::f64::consts::PI;
use std::ops::Range;

/// Pa in a MPa.
pub(super) const MPA: f64 = 1e6;
pub(super) const SQUARE_MM: f64 = 1e-6;
pub(super) const CUBIC_MM: f64 = 1e-9;

pub(super) fn refuse(why: impl Into<String>) -> AnalysisError {
    AnalysisError::Condition(why.into())
}

/// rad/s of turns in a minute.
pub(super) fn per_second(turns: f64) -> f64 {
    turns * PI / 30.0
}

/// A load of the study.
#[derive(Clone, Copy)]
pub(super) struct Component<'a> {
    /// The name of its form.
    pub form: &'static str,
    pub name: &'a str,
    pub settings: &'a Settings,
    pub rows: &'a [Vec<f64>],
}

impl<'a> Component<'a> {
    fn of(item: &'a Item<Load>) -> Option<Component<'a>> {
        let Load::Form(f) = &item.what else {
            return None;
        };
        Some(Component {
            form: f.of.id,
            name: &item.name,
            settings: &f.settings,
            rows: &item.rows,
        })
    }

    pub fn refuse(&self, why: impl std::fmt::Display) -> AnalysisError {
        refuse(format!("{}: {why}", self.name))
    }

    /// Its table over time, the values times `unit`.
    pub fn course(&self, unit: f64) -> Result<Curve, AnalysisError> {
        let points = self.rows.iter().filter(|r| r.len() == 2);
        let points = points.map(|r| [r[0], r[1] * unit]).collect();
        Curve::new(points).ok_or_else(|| self.refuse("its table over time is missing"))
    }

    /// Setting `id` times `unit`, or its table when it changes over time.
    pub fn value(&self, id: &str, unit: f64) -> Result<Curve, AnalysisError> {
        match self.settings.is_on("over_time") {
            true => self.course(unit),
            false => Ok(Curve::constant(self.settings.get(id) * unit)),
        }
    }
}

/// A component as tables and charts show it: the links it is made of.
pub(super) struct Shown {
    pub name: String,
    pub first: usize,
    pub last: usize,
}

pub(super) struct Asked {
    pub net: Network,
    pub run: Run,
    pub places: Places,
    pub shown: Vec<Shown>,
    /// The contacts each heat path is made of.
    pub paths: Vec<Range<usize>>,
    /// The machines with a map or a curve.
    pub drawn: Vec<Drawn>,
    pub notes: Vec<String>,
}

/// The numbers the user gave, with the places of what has them.
pub(super) type Numbers = BTreeMap<usize, usize>;

/// Finds `number` among `all`; 0 stands for none.
pub(super) fn find(
    all: &Numbers,
    number: usize,
    c: &Component,
    what: &str,
) -> Result<Option<usize>, AnalysisError> {
    if number == 0 {
        return Ok(None);
    }
    let found = all.get(&number).copied();
    found
        .map(Some)
        .ok_or_else(|| c.refuse(format!("there is no {what} {number}")))
}

/// Gives every one of `all` the number it says it has.
fn numbered<'a>(
    all: impl Iterator<Item = &'a Component<'a>>,
    what: &str,
) -> Result<Numbers, AnalysisError> {
    let mut out = Numbers::new();
    for (i, c) in all.enumerate() {
        let number = c.settings.count("number");
        if out.insert(number, i).is_some() {
            return Err(c.refuse(format!("there is another {what} {number}")));
        }
    }
    Ok(out)
}

/// How it is to be looked at.
fn run_of(s: &Settings) -> Run {
    let start = match s.chosen("start") {
        "settled" => Start::Settled,
        _ => Start::AsGiven,
    };
    Run {
        how: match s.chosen("look") {
            "slowly" => How::Slowly,
            "over_time" => How::OverTime(start),
            _ => How::Settled,
        },
        time: s.get("time"),
        kept: s.count("kept"),
        error: match s.chosen("accuracy") {
            "quick" => 1e-2,
            "fine" => 1e-5,
            _ => 1e-3,
        },
    }
}

impl Asked {
    pub fn of(job: &Job) -> Result<Asked, AnalysisError> {
        let form = job.study.kind.form().filter(|f| f.of.id == NETWORK.id);
        let form = form.ok_or(AnalysisError::BadInput("the study"))?;
        let s = &form.settings;
        let all: Vec<Component> = job.study.loads.iter().filter_map(Component::of).collect();
        places::some(&all)?;
        let run = run_of(s);
        let mut net = Network::new(places::of_study(s));
        net.ambient = s.get("around") * MPA;
        net.waves = matches!(run.how, How::OverTime(_)) && s.is_on("waves");
        let of = |form: &'static str| all.iter().filter(move |c| c.form == form);
        let shafts = numbered(of("net_shaft"), "shaft")?;
        let controls = numbered(of("net_controller"), "controller")?;
        let metals = numbered(of("net_metal"), "metal part")?;
        let mut out = Asked {
            places: Places::of(&all, &mut net, places::law(s))?,
            net,
            run,
            shown: Vec::new(),
            paths: Vec::new(),
            drawn: Vec::new(),
            notes: Vec::new(),
        };
        for c in &all {
            let store = match c.form {
                "net_open_end" => places::open_end(c)?,
                "net_tank" if places::has_both(c) => {
                    out.drum(c)?;
                    continue;
                }
                "net_tank" => places::tank(c),
                _ => continue,
            };
            let node = out.places.put(&mut out.net, c, store)?;
            if c.form == "net_open_end" {
                out.boiling_end(c, node)?;
                out.humid(c, node)?;
            }
        }
        for c in of("net_metal") {
            out.net.bodies.push(metal::body(c)?);
        }
        let wheels = Wheels::of(job.source);
        let numbers = links::Known {
            shafts: &shafts,
            controls: &controls,
            metals: &metals,
            wheels: &wheels,
        };
        for c in &all {
            links::add(&mut out, c, &numbers)?;
        }
        for c in &all {
            drive::add(&mut out, c, &shafts, &controls)?;
        }
        for c in of("net_heat_path") {
            metal::path(&mut out, c, &metals)?;
        }
        out.rub();
        Ok(out)
    }

    /// Adds `part` between the points `from` and `to` of `c`.
    pub fn link(&mut self, c: &Component, ends: [&str; 2], part: kangal_network::Part) -> usize {
        let [from, to] = self.ends(c, ends);
        let link = self.net.link(c.name, from, to, part);
        self.draws(c, ends, [link; 2]);
        self.shown.push(Shown {
            name: c.name.to_owned(),
            first: link,
            last: link,
        });
        link
    }

    /// The links of the component that runs between the two points `c`
    /// names; of several side by side the first one made.
    pub fn between(&self, c: &Component) -> Result<(usize, usize), AnalysisError> {
        let [from, to] = ["from", "to"].map(|id| self.places.known(c, id));
        let (from, to) = (from?, to?);
        let links = &self.net.links;
        let mut shown = self.shown.iter();
        let found = shown.find(|s| links[s.first].from == from && links[s.last].to == to);
        let none = || c.refuse("no component runs from the first point to the second");
        found.map(|s| (s.first, s.last)).ok_or_else(none)
    }

    pub fn ends(&mut self, c: &Component, ends: [&str; 2]) -> [usize; 2] {
        ends.map(|id| self.places.node(&mut self.net, c.settings.count(id)))
    }
}

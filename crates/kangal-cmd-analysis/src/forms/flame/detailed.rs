// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the steps of a file say of a flame (docs/design/reaction-schemes.md): gas that ignites,
//! a stirred vessel, vessels in a row, soot, and which steps drive the answer.

use super::MPA;
use crate::analysis::{FormCell, FormValues, Line, Settings, Weight};
use kangal_analysis::AnalysisError;
use kangal_burn::scheme::{
    bent, in_a_row, made_and_taken, soot_along, Entering, Inflow, Keeps, Lot, Moment, Run, Scheme,
    Vessels,
};
use kangal_burn::{flame, BurnError, Feed, R};

/// Points of a curve.
const POINTS: usize = 400;
/// The steps whose slope is worked out.
const TURNED: usize = 20;
/// The stays between which a flame is sought that goes out, s, and how near they come.
const STAYS: [f64; 2] = [1e-6, 10.0];
const NEAR: f64 = 1.02;
/// K above what comes in: less is no flame.
const BURNS: f64 = 300.0;
/// Gases drawn while the gas ignites, where the scheme has them.
const DRAWN: [&str; 7] = ["O2", "CO2", "H2O", "CO", "H2", "OH", "NO"];

pub(super) struct ByScheme<'a> {
    pub scheme: &'a Scheme,
    pub feed: &'a Feed,
    pub settings: &'a Settings,
    /// kg/s of fuel.
    pub fuel_rate: f64,
    pub stopped: fn() -> bool,
}

/// Parts in a million of the dry gas.
fn dry(scheme: &Scheme, lot: &Lot, name: &str) -> Option<f64> {
    let own = lot.share(scheme.find(name)?);
    let water = scheme.find("H2O").map_or(0.0, |i| lot.share(i));
    Some(1e6 * own / (1.0 - water))
}

fn thinned<T: Copy>(all: Vec<T>) -> Vec<T> {
    let every = all.len().div_ceil(POINTS).max(1);
    let last = all.last().copied();
    let mut out: Vec<T> = all.into_iter().step_by(every).collect();
    out.extend(last);
    out
}

impl ByScheme<'_> {
    fn pressure(&self) -> f64 {
        self.settings.get("pressure") * MPA
    }

    fn go(&self) -> impl Fn() -> bool {
        let stopped = self.stopped;
        move || !stopped()
    }

    /// Fuel and air mixed, before anything burns.
    fn fresh(&self) -> Result<Lot, BurnError> {
        self.scheme
            .lot(&self.feed.mixture(), self.feed.mixed_temperature()?)
    }

    /// J/kg of fuel and air: what the flame gives off is taken off.
    fn lost(&self) -> f64 {
        let fuel = self.feed.fuel;
        self.feed.lost * fuel.lower_heat() * fuel.gas().mass() / self.feed.mixture().mass()
    }

    /// Where a vessel that burns begins.
    fn hot(&self) -> Result<Lot, BurnError> {
        let settled = flame(self.feed, self.pressure())?;
        Ok(self.scheme.guess(&settled.mixture, settled.temperature))
    }

    fn run(&self, scheme: &Scheme, time: f64) -> Result<Run, BurnError> {
        let keeps = match self.settings.chosen("keeps") {
            "volume" => Keeps::Volume(self.pressure()),
            _ => Keeps::Pressure(self.pressure()),
        };
        scheme.runs(&self.fresh()?, keeps, time, &self.go())
    }

    /// `None`: the flame goes out.
    fn stirred(&self, scheme: &Scheme, stay: f64) -> Result<Option<Lot>, BurnError> {
        let fresh = self.fresh()?;
        let enters = Inflow {
            enthalpy: fresh.enthalpy(scheme) - self.lost(),
            mol: fresh.mol,
            stay,
        };
        let end = scheme.stirs(&self.hot()?, &enters, self.pressure(), &self.go())?;
        Ok((end.temperature > fresh.temperature + BURNS).then_some(end))
    }

    /// The shortest stay at which the flame goes on, s.
    fn shortest(&self) -> Result<f64, BurnError> {
        let [mut out, mut burns] = STAYS;
        if self.stirred(self.scheme, burns)?.is_none() {
            return Err(BurnError::DoesNotBurn);
        }
        if self.stirred(self.scheme, out)?.is_some() {
            return Ok(out);
        }
        while burns / out > NEAR {
            let middle = f64::sqrt(out * burns);
            match self.stirred(self.scheme, middle)?.is_some() {
                true => burns = middle,
                false => out = middle,
            }
        }
        Ok(burns)
    }

    /// Three vessels: all fuel and a part of the air go into the first.
    fn chain(&self) -> Result<Vec<(Lot, f64)>, BurnError> {
        let s = self.settings;
        let part = |id: &str| 0.01 * s.get(id);
        let [first, second] = [part("first_air"), part("second_air")];
        let third = 1.0 - first - second;
        if third < -1e-9 {
            return Err(BurnError::BadInput(
                "the air of the vessels, which is more than all of it,",
            ));
        }
        let air = self.feed.air_given();
        let fuel = kangal_burn::Mixture::of(&[(self.feed.fuel.gas(), 1.0)]);
        let air_rate = self.fuel_rate * air.mass() / fuel.mass();
        let entering = |of: &kangal_burn::Mixture, t: f64, flow: f64| {
            let lot = self.scheme.lot(of, t)?;
            Ok::<_, BurnError>(Entering {
                flow,
                enthalpy: lot.enthalpy(self.scheme),
                mol: lot.mol,
            })
        };
        let air_in = |part: f64| entering(&air, self.feed.air_temperature, part * air_rate);
        let mut fuel_in = entering(&fuel, self.feed.fuel_temperature, self.fuel_rate)?;
        // What the flame gives off, by a kilogram of the fuel.
        fuel_in.enthalpy -= self.feed.lost * self.feed.fuel.lower_heat();
        let mut enters = vec![vec![fuel_in, air_in(first)?], Vec::new(), Vec::new()];
        for (to, part) in [(1, second), (2, third)] {
            if part > 1e-9 {
                enters[to].push(air_in(part)?);
            }
        }
        let back = part("goes_back");
        let vessels = Vessels {
            stay: ["first_stay", "second_stay", "third_stay"]
                .map(|id| s.get(id))
                .to_vec(),
            enters,
            passes: vec![
                vec![0.0, 1.0, 0.0],
                vec![back, 0.0, 1.0 - back],
                vec![0.0, 0.0, 0.0],
            ],
        };
        let flows = vessels.flows()?;
        let all = in_a_row(
            self.scheme,
            &vessels,
            self.pressure(),
            &self.hot()?,
            &self.go(),
        )?;
        // m³ of each: what goes through it in a stay.
        let room = |(i, lot): (usize, &Lot)| {
            flows[i] * vessels.stay[i] * lot.amount() * R * lot.temperature / self.pressure()
        };
        let rooms: Vec<f64> = all.iter().enumerate().map(room).collect();
        Ok(all.into_iter().zip(rooms).collect())
    }

    /// `out` with all that was asked for.
    pub(super) fn fill(&self, mut out: FormValues) -> Result<FormValues, AnalysisError> {
        let s = self.settings;
        for text in &self.scheme.remarks {
            out = out.say(Weight::Note, text.clone());
        }
        if self.scheme.find("AR").is_none() {
            out = out.say(
                Weight::Note,
                "The scheme does not have argon: that of the air counts as nitrogen.",
            );
        }
        if s.is_on("stirred") {
            let found = self.stirred(self.scheme, s.get("stay"));
            out = self.told(out, "Stirred vessel", found, |out, v| {
                self.of_vessel(out, v)
            })?;
            out = self.told(out, "Shortest stay", self.shortest(), |out, stay| {
                self.of_shortest(out, stay)
            })?;
        }
        if s.is_on("ignites") {
            let found = self.run(self.scheme, s.get("within"));
            out = self.told(out, "Ignition", found, |out, run| self.of_run(out, &run))?;
        }
        if s.is_on("chain") {
            out = self.told(out, "Vessels in a row", self.chain(), |out, all| {
                self.of_chain(out, &all)
            })?;
        }
        if s.is_on("drives") && (s.is_on("ignites") || s.is_on("stirred")) {
            out = self.told(out, "What drives the answer", self.drives(), |out, own| {
                let (rows, of) = own;
                out.table("driving", rows).say(Weight::Note, of)
            })?;
        }
        Ok(out.say(
            Weight::Note,
            format!(
                "Igniting, going out and the vessels follow the {} reactions of the file; what they \
                 are worth is what the scheme was made for: hold its fuel, pressure and warmth \
                 against its source. The speed of the flat flame does not come from the file.",
                self.scheme.steps.len()
            ),
        ))
    }

    /// What was found goes into `out`; what has no result is said.
    fn told<T>(
        &self,
        out: FormValues,
        what: &str,
        found: Result<T, BurnError>,
        put: impl FnOnce(FormValues, T) -> FormValues,
    ) -> Result<FormValues, AnalysisError> {
        match found {
            Ok(v) => Ok(put(out, v)),
            Err(BurnError::Stopped) => Err(AnalysisError::Stopped),
            Err(e) => Ok(out.say(Weight::Warning, format!("{what}: no result, {e}."))),
        }
    }

    fn of_vessel(&self, out: FormValues, found: Option<Lot>) -> FormValues {
        let Some(lot) = found else {
            return out.say(
                Weight::Critical,
                "The gas does not stay long enough in the vessel: the flame goes out.",
            );
        };
        let mut out = out.number("stirred_temperature", lot.temperature);
        let fuel = self.scheme.find(self.feed.fuel.gas().name());
        if let (Some(i), Ok(fresh)) = (fuel, self.fresh()) {
            out = out.number("burnt", 100.0 * (1.0 - lot.mol[i].max(0.0) / fresh.mol[i]));
        }
        match dry(self.scheme, &lot, "NO") {
            Some(v) => out.number("nitric_vessel", v),
            None => out,
        }
    }

    fn of_shortest(&self, out: FormValues, least: f64) -> FormValues {
        let stay = self.settings.get("stay");
        let out = out.number("shortest_stay", least);
        match stay < 3.0 * least && stay > least {
            true => out.say(
                Weight::Warning,
                format!(
                    "The gas stays only {:.1} times as long as it must: a gust may blow the flame \
                     out.",
                    stay / least
                ),
            ),
            false => out,
        }
    }

    fn of_run(&self, out: FormValues, run: &Run) -> FormValues {
        let found = run.ignition();
        let Some(after) = found.after else {
            let text = format!(
                "The gas does not ignite by itself within {} s.",
                self.settings.get("within")
            );
            return out.say(Weight::Note, text);
        };
        let near: Vec<&Moment> = run.course.iter().filter(|m| m.time < 2.0 * after).collect();
        let fuel = self.feed.fuel.gas().name();
        let line = |name: &str| -> Option<Line> {
            let i = self.scheme.find(name)?;
            let points = near.iter().map(|m| [m.time, 100.0 * m.lot.share(i)]);
            Some((name.to_owned(), thinned(points.collect())))
        };
        let warm = near.iter().map(|m| [m.time, m.lot.temperature]).collect();
        let out = out
            .number("ignition", after)
            .chart("igniting", vec![("Gas at rest".to_owned(), thinned(warm))])
            .chart(
                "gases_igniting",
                std::iter::once(fuel)
                    .chain(DRAWN)
                    .filter_map(line)
                    .collect(),
            );
        match self.settings.is_on("soot") {
            true => self.of_soot(out, run),
            false => out,
        }
    }

    fn of_soot(&self, out: FormValues, run: &Run) -> FormValues {
        let Some(all) = soot_along(self.scheme, run) else {
            return out.say(
                Weight::Warning,
                "Soot: no result, the scheme has neither acetylene (C2H2) nor benzene (C6H6).",
            );
        };
        let end = all.last().copied().unwrap_or_default();
        let course = run.course.iter().zip(&all);
        let points = course.map(|(m, s)| [m.time, 1e6 * s.mass]).collect();
        out.number("soot", 1e6 * end.mass)
            .number("soot_across", 1e9 * end.across())
            .chart("soot_igniting", vec![("Soot".to_owned(), thinned(points))])
            .say(
                Weight::Warning,
                "The rates of the soot were fitted to flames of methane and propane near 1 atm: \
                 take it as a trend, not as a number. What it takes of the gas and what it shines \
                 is not taken off.",
            )
    }

    fn of_chain(&self, out: FormValues, all: &[(Lot, f64)]) -> FormValues {
        let names = ["Hot pocket", "Main zone", "More air"];
        // A blank where the scheme does not have the gas.
        let cell = |v: Option<f64>| match v {
            Some(v) => FormCell::from(v),
            None => FormCell::from(String::new()),
        };
        let row = |(name, (lot, room)): (&str, &(Lot, f64))| {
            vec![
                FormCell::from(name.to_owned()),
                FormCell::from(lot.temperature),
                cell(dry(self.scheme, lot, "CO")),
                cell(dry(self.scheme, lot, "NO")),
                FormCell::from(1000.0 * room),
            ]
        };
        let mut out = out.table("vessels", names.into_iter().zip(all).map(row).collect());
        let end = all.last().and_then(|(lot, _)| dry(self.scheme, lot, "NO"));
        if let Some(v) = end {
            out = out.number("nitric_chain", v);
        }
        out.say(
            Weight::Note,
            "The vessels in a row stand for a chamber whose zones are well mixed each by itself: \
             they tell which way carbon monoxide and nitric oxide go when air and stays change.",
        )
    }

    /// The rows of the steps that drive the answer, and what the answer is.
    fn drives(&self) -> Result<(Vec<Vec<FormCell>>, String), BurnError> {
        let s = self.settings;
        let (turned, of) = if s.is_on("ignites") {
            let whole = self.run(self.scheme, s.get("within"))?;
            let after = whole.ignition().after.ok_or(BurnError::DoesNotBurn)?;
            // A little longer, so that a slower step still lets it ignite.
            let time = (2.0 * after).min(s.get("within"));
            let run = self.run(self.scheme, time)?;
            let went = made_and_taken(self.scheme, &run);
            let answer = |other: &Scheme| {
                let run = self.run(other, time)?;
                run.ignition().after.ok_or(BurnError::DoesNotBurn)
            };
            let of = "the time until the gas ignites";
            (bent(self.scheme, &went, TURNED, &answer)?, of)
        } else {
            let stay = s.get("stay");
            let lot = self.stirred(self.scheme, stay)?;
            let lot = lot.ok_or(BurnError::DoesNotBurn)?;
            let volume = lot.amount() * R * lot.temperature / self.pressure();
            let held: Vec<f64> = lot.mol.iter().map(|n| n.max(0.0) / volume).collect();
            let goes = self.scheme.goes(lot.temperature, &held);
            let went: Vec<f64> = goes.iter().map(|q| q * volume * stay).collect();
            let (gas, of) = match self.scheme.find("NO").or_else(|| self.scheme.find("CO")) {
                Some(i) if self.scheme.find("NO").is_some() => {
                    (Some(i), "the nitric oxide in the vessel")
                }
                Some(i) => (Some(i), "the carbon monoxide in the vessel"),
                None => (None, "the temperature in the vessel"),
            };
            let answer = |other: &Scheme| {
                let lot = self.stirred(other, stay)?;
                let lot = lot.ok_or(BurnError::DoesNotBurn)?;
                Ok(gas.map_or(lot.temperature, |i| lot.share(i)))
            };
            (bent(self.scheme, &went, TURNED, &answer)?, of)
        };
        let row = |t: &kangal_burn::scheme::Turned| {
            vec![
                FormCell::from(self.scheme.steps[t.step].text.clone()),
                FormCell::from(t.went),
                FormCell::from(t.slope),
            ]
        };
        let text = format!(
            "What drives the answer is told for {of}: by how many percent it grows when a reaction \
             goes one percent faster, of the {TURNED} reactions that go farthest."
        );
        Ok((turned.iter().map(row).collect(), text))
    }
}

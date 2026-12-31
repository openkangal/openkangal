// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a flame gave, as numbers, tables, curves and sentences.

use super::WAITED;
use crate::analysis::{FormCell, FormValues, Line, Weight, FLAME};
use kangal_burn::{
    BurnError, Feed, FlameRange, Front, Gas, Ignition, Nitric, Settled, Steps, Stirred,
};

/// One place of the curves over the air ratio.
pub(super) struct AirRatio {
    pub(super) ratio: f64,
    pub(super) settled: Settled,
    /// K
    pub(super) whole: f64,
}

type Tried<T> = Option<Result<T, BurnError>>;

pub(super) struct Found {
    pub(super) feed: Feed,
    /// W
    pub(super) power: f64,
    pub(super) steps: Steps,
    pub(super) settled: Settled,
    pub(super) whole: f64,
    pub(super) over_air: Vec<AirRatio>,
    pub(super) shortest: Tried<Stirred>,
    /// `None` within: it goes out.
    pub(super) stirred: Tried<Option<Stirred>>,
    /// s
    pub(super) stay: f64,
    pub(super) ignition: Tried<Ignition>,
    pub(super) front: Tried<Front>,
    pub(super) nitric: Tried<Nitric>,
    /// In the hot gas, s.
    pub(super) hot_stay: f64,
    /// Where the speed of a flat flame was held against measurements.
    pub(super) range: Option<FlameRange>,
    /// Pa
    pub(super) pressure: f64,
}

/// Gases of the smoke that are worth a line, as a share of all.
const SHOWN: f64 = 1e-6;
/// What the curves over the air ratio show.
const DRAWN: [Gas; 6] = [
    Gas::Oxygen,
    Gas::CarbonDioxide,
    Gas::Steam,
    Gas::CarbonMonoxide,
    Gas::Hydrogen,
    Gas::NitricOxide,
];
/// Above this much carbon monoxide in dry smoke a flame wants more air, or time
/// to cool slowly; parts in a million.
const MUCH_MONOXIDE: f64 = 1000.0;

/// Good results of what was asked for.
fn good<T>(tried: &Tried<T>) -> Option<&T> {
    tried.as_ref()?.as_ref().ok()
}

impl Found {
    /// kg/s of fuel for the power.
    pub(super) fn fuel_rate(&self) -> f64 {
        self.power / self.feed.fuel.lower_heat()
    }

    fn smoke(&self) -> Vec<Vec<FormCell>> {
        let m = &self.settled.mixture;
        let (all, mass) = (m.amount(), m.mass());
        let dry = all - m.get(Gas::Steam);
        let mut parts: Vec<(Gas, f64)> = m.parts().filter(|p| p.1 > SHOWN * all).collect();
        parts.sort_by(|a, b| b.1.total_cmp(&a.1));
        let row = |(g, n): (Gas, f64)| {
            let of_dry = if g == Gas::Steam { 0.0 } else { n / dry };
            vec![
                FormCell::from(g.name().to_owned()),
                FormCell::from(100.0 * n / all),
                FormCell::from(100.0 * of_dry),
                FormCell::from(100.0 * n * g.mass() / mass),
            ]
        };
        parts.into_iter().map(row).collect()
    }

    /// Parts in a million of the dry smoke.
    fn monoxide(&self) -> f64 {
        let m = &self.settled.mixture;
        1e6 * m.get(Gas::CarbonMonoxide) / (m.amount() - m.get(Gas::Steam))
    }

    fn temperatures(&self) -> Vec<Line> {
        let line = |name: &str, of: &dyn Fn(&AirRatio) -> f64| {
            let points = self.over_air.iter().map(|a| [a.ratio, of(a)]);
            (name.to_owned(), points.collect())
        };
        vec![
            line("Flame", &|a| a.settled.temperature),
            line("Whole burning, by hand", &|a| a.whole),
        ]
    }

    fn gases(&self) -> Vec<Line> {
        let line = |g: Gas| {
            let share = |a: &AirRatio| [a.ratio, 100.0 * a.settled.mixture.share(g)];
            let points: Vec<[f64; 2]> = self.over_air.iter().map(share).collect();
            let seen = points.iter().any(|p| p[1] > 0.01);
            seen.then(|| (g.name().to_owned(), points))
        };
        DRAWN.into_iter().filter_map(line).collect()
    }

    pub(super) fn values(&self) -> FormValues {
        let fuel = self.fuel_rate();
        let molar = self.feed.fuel.gas().mass();
        let air = self.feed.air_given().mass() / molar * fuel;
        let density =
            (self.settled.mixture).density(self.settled.temperature, self.settled.pressure);
        let mut out = FormValues::of(&FLAME)
            .number("temperature", self.settled.temperature)
            .number("whole", self.whole)
            .number("monoxide", self.monoxide())
            .number("fuel_rate", fuel)
            .number("air_rate", air)
            .number("smoke_rate", (fuel + air) / density)
            .table("smoke", self.smoke())
            .chart("over_air", self.temperatures())
            .chart("gases_over_air", self.gases());
        if let Some(f) = good(&self.front) {
            let through = f.course.iter().map(|p| [1000.0 * p.at, p.temperature]);
            out = out
                .number("speed", 1000.0 * f.speed)
                .number("thickness", 1000.0 * f.thickness)
                .chart(
                    "through_front",
                    vec![("Flat flame".to_owned(), through.collect())],
                );
        }
        if let Some(s) = good(&self.shortest) {
            out = out.number("shortest_stay", s.stay);
        }
        if let Some(Some(s)) = good(&self.stirred) {
            out = out
                .number("stirred_temperature", s.temperature)
                .number("burnt", 100.0 * s.burnt);
        }
        if let Some(n) = good(&self.nitric) {
            let dry = 1e6 / (1.0 - self.settled.mixture.share(Gas::Steam));
            out = out
                .number("nitric", n.share * dry)
                .number("nitric_most", n.most * dry);
        }
        if let Some(i) = good(&self.ignition) {
            if let Some(after) = i.after {
                // The end says nothing new.
                let near = i.course.iter().filter(|p| p[0] < 2.0 * after);
                out = out.number("ignition", after).chart(
                    "igniting",
                    vec![("Gas at rest".to_owned(), near.copied().collect())],
                );
            }
        }
        for (weight, text) in self.said() {
            out = out.say(weight, text);
        }
        out
    }

    fn said(&self) -> Vec<(Weight, String)> {
        let mut out = vec![self.said_of_air()];
        out.extend(self.said_of_vessel());
        out.extend(self.failed());
        if let Some(Ignition { after: None, .. }) = good(&self.ignition) {
            let text = format!("The gas does not ignite by itself within {WAITED:.0} s.");
            out.push((Weight::Note, text));
        }
        out.extend(self.said_of_front());
        out.extend(self.said_of_nitric());
        if self.shortest.is_some() || self.ignition.is_some() {
            let steps = self.steps_in_words();
            let text = format!(
                "Going out and igniting are told by {steps} with the published rate, not by that \
                 of the flat flame. The shortest stay and the time to ignite show which way \
                 things go, not a number to rely on."
            );
            out.push((Weight::Note, text));
        }
        out
    }

    fn steps_in_words(&self) -> &'static str {
        match self.steps {
            Steps::One => "one step",
            Steps::Two => "two steps",
        }
    }

    /// Which rate gave the speed of the flat flame, and whether anything was measured
    /// where the case is.
    fn said_of_front(&self) -> Option<(Weight, String)> {
        good(&self.front)?;
        let range = self.range?;
        let steps = self.steps_in_words();
        let set = format!(
            "The speed of the flat flame is told by {steps} with a rate of its own, set to \
             measured flames"
        );
        let [thin, much] = range.air_ratio;
        let [cold, warm] = range.warm;
        let [light, heavy] = range.pressure.map(|p| 1e-5 * p);
        let held = format!(
            "air ratios of {thin:.2} to {much:.2}, {cold:.0} to {warm:.0} K and {light:.2} to \
             {heavy:.2} bar"
        );
        Some(match range.covers(&self.feed, self.pressure) {
            true => (
                Weight::Note,
                format!(
                    "{set}. Held against others it was within {:.0} %, for {held}.",
                    100.0 * range.off
                ),
            ),
            false => (
                Weight::Warning,
                format!(
                    "{set}. This study lies outside of what was measured, which is common air with \
                     no heat given off, {held}: take the speed as a trend."
                ),
            ),
        })
    }

    /// Where the oxygen atoms came from decides more than the rates do.
    fn said_of_nitric(&self) -> Option<(Weight, String)> {
        let n = good(&self.nitric)?;
        let text = format!(
            "The nitric oxide is that of the thermal way after {:.4} s as hot as the flame, with as \
             many oxygen atoms as the gas holds at rest: {:.0} % of what it would come to. The \
             front of a real flame has more of them and makes 2 to 10 times as much as this way \
             tells there. It falls fast with the warmth: 40 to 70 K less halve it.",
            self.hot_stay,
            100.0 * n.share / n.most.max(f64::MIN_POSITIVE)
        );
        Some((Weight::Note, text))
    }

    fn said_of_air(&self) -> (Weight, String) {
        let monoxide = self.monoxide();
        if self.feed.air_ratio < 1.0 {
            let text = "There is less air than the fuel needs: carbon monoxide and hydrogen \
                        leave with the smoke. They are poisonous and can burn."
                .to_owned();
            return (Weight::Critical, text);
        }
        if monoxide > MUCH_MONOXIDE {
            let text = format!(
                "In the hottest part {monoxide:.0} parts in a million of the dry smoke are carbon \
                 monoxide. It burns only while the smoke cools slowly: cold walls near the flame \
                 would keep it."
            );
            return (Weight::Warning, text);
        }
        let text = format!(
            "All fuel burns, with {monoxide:.0} parts in a million of carbon monoxide in the dry \
             smoke."
        );
        (Weight::Good, text)
    }

    fn said_of_vessel(&self) -> Option<(Weight, String)> {
        let (vessel, least) = (good(&self.stirred)?, good(&self.shortest)?);
        let (stay, least) = (1000.0 * self.stay, 1000.0 * least.stay);
        Some(match vessel {
            None => (
                Weight::Critical,
                format!(
                    "The gas stays {stay:.3} ms and would have to stay {least:.3} ms: the flame \
                     goes out."
                ),
            ),
            Some(_) if stay < 3.0 * least => (
                Weight::Warning,
                format!(
                    "The gas stays only {:.1} times as long as it must: a gust may blow the flame \
                     out.",
                    stay / least
                ),
            ),
            Some(_) => (
                Weight::Good,
                format!(
                    "The gas stays {:.0} times as long as it must for the flame to go on.",
                    stay / least
                ),
            ),
        })
    }

    /// What was asked for and has no result.
    fn failed(&self) -> Vec<(Weight, String)> {
        fn of<T>(what: &str, tried: &Tried<T>) -> Option<(Weight, String)> {
            let e = tried.as_ref()?.as_ref().err()?;
            Some((Weight::Warning, format!("{what}: no result, {e}.")))
        }
        let all = [
            of("Flat flame", &self.front),
            of("Shortest stay", &self.shortest),
            of("Stirred vessel", &self.stirred),
            of("Ignition", &self.ignition),
            of("Nitric oxide", &self.nitric),
        ];
        all.into_iter().flatten().collect()
    }
}

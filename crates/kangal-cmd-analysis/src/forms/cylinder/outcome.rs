// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a cylinder gave, as the numbers, tables, curves and sentences of the study.

use super::super::room::text;
use super::{Found, MPA, PERCENT};
use crate::analysis::{FormCell, FormValues, Line, Weight, CYLINDER};
use kangal_burn::cylinder::{Over, Point, Ran};
use std::f64::consts::PI;

/// mm³ in a m³.
const VOLUME: f64 = 1e9;
const HOUR: f64 = 3600.0;
const DEGREE: f64 = PI / 180.0;
/// Of a sum of waiting that is near to 1.
const NEAR: f64 = 0.8;

type Said = (Weight, String);

fn line(course: &[Point], of: impl Fn(&Point) -> Option<f64>) -> Vec<[f64; 2]> {
    let point = |p: &Point| Some([p.angle, of(p)?]);
    course.iter().filter_map(point).collect()
}

/// The mean over the angle, W/(m² K), and the temperature that gives the same heat to a wall.
fn felt(course: &[Point]) -> [f64; 2] {
    let (mut turn, mut film, mut warm) = (0.0, 0.0, 0.0);
    for w in course.windows(2) {
        let by = 0.5 * (w[1].angle - w[0].angle);
        turn += 2.0 * by;
        film += by * (w[0].film + w[1].film);
        warm += by * (w[0].film * w[0].mean + w[1].film * w[1].mean);
    }
    [film / turn, warm / film]
}

impl Found {
    fn heat(&self) -> f64 {
        self.ran.heat
    }

    fn goes(&self) -> Vec<Vec<FormCell>> {
        let r = &self.ran;
        let rest = self.heat() - r.work - r.to_walls;
        let rows = [
            ("Work on the piston", r.work),
            ("Walls", r.to_walls),
            ("Out with the smoke", rest),
        ];
        let row =
            |(name, v): (&str, f64)| vec![text(name), v.into(), (v / self.heat() / PERCENT).into()];
        rows.into_iter().map(row).collect()
    }

    fn by_walls(&self) -> Vec<Vec<FormCell>> {
        let row = |times: f64, r: &Ran| -> Vec<FormCell> {
            let top = r.top().pressure / MPA;
            vec![times.into(), r.work.into(), top.into(), r.to_walls.into()]
        };
        let own = self.asked.walls.map_or(1.0, |w| w.times);
        let mut all: Vec<(f64, &Ran)> = vec![(own, &self.ran)];
        all.extend(self.doubted.iter().map(|(t, r)| (t * own, r)));
        all.sort_by(|a, b| a.0.total_cmp(&b.0));
        all.into_iter().map(|(t, r)| row(t, r)).collect()
    }

    fn warmth(&self) -> Vec<Line> {
        let c = &self.ran.course;
        let mut out = vec![("All gas together".to_owned(), line(c, |p| Some(p.mean)))];
        if c.iter().any(|p| p.burnt.is_some()) {
            out.push(("Not yet burnt".to_owned(), line(c, |p| p.fresh)));
            out.push(("Burnt".to_owned(), line(c, |p| p.burnt)));
        }
        out
    }

    pub(super) fn values(&self) -> FormValues {
        let (r, c) = (&self.ran, &self.asked);
        let top = r.top();
        // Cycles of all cylinders in a second.
        let cycles = self.count * c.cycles();
        let hottest = |p: &Point| p.burnt.unwrap_or(p.mean);
        let hottest = r.course.iter().map(hottest);
        let one = |name: &str, points: Vec<[f64; 2]>| vec![(name.to_owned(), points)];
        let round = r.course.iter();
        let round = round.map(|p| [VOLUME * p.volume, p.pressure / MPA]);
        let mut out = FormValues::of(&CYLINDER)
            .number("power", r.work * cycles)
            .number("moment", r.work * cycles / c.speed)
            .number("work", r.work)
            .number("mean_pressure", r.work / c.crank.swept() / MPA)
            .number("top_pressure", top.pressure / MPA)
            .number("top_angle", top.angle)
            .number("hottest", hottest.fold(0.0, kangal_field::larger))
            .number("left", r.left / PERCENT)
            .chart(
                "pressure",
                one(
                    "In the cylinder",
                    line(&r.course, |p| Some(p.pressure / MPA)),
                ),
            )
            .chart("round", one("In the cylinder", round.collect()))
            .chart("warmth", self.warmth());
        if r.heat > 0.0 {
            // The burnt part is told while the valves are shut.
            let shut: Vec<Point> = (r.course.iter())
                .take_while(|p| p.angle <= PI && p.mass == r.mass)
                .copied()
                .collect();
            out = out
                .number("efficiency", r.work / r.heat / PERCENT)
                .number("fuel", r.fuel * cycles * HOUR)
                .table("goes", self.goes())
                .chart(
                    "burnt",
                    one("Burnt", line(&shut, |p| Some(p.share / PERCENT))),
                );
        }
        if c.walls.is_some_and(|w| w.times > 0.0) {
            let [film, gas] = felt(&r.course);
            out = out
                .number("film_mean", film)
                .number("gas_mean", gas)
                .table("by_walls", self.by_walls())
                .chart(
                    "film",
                    one("To the walls", line(&r.course, |p| Some(p.film))),
                );
        }
        if let Some(f) = &r.flowed {
            out = out
                .number("filled", f.filled / PERCENT)
                .number("passed", f.passed / f.taken / PERCENT)
                .number("smoke", f.warm);
        }
        if let Some(share) = r.nitric {
            out = out.number("nitric", 1e6 * share);
        }
        if let Some(Ok(k)) = &self.knock {
            out = out.number("knock_sum", k.sum);
            if let Some([at, left]) = k.at {
                out = out
                    .number("knock_at", at)
                    .number("knock_left", left / PERCENT);
            }
        }
        for (weight, said) in self.said() {
            out = out.say(weight, said);
        }
        out
    }

    fn said(&self) -> Vec<Said> {
        let mut out: Vec<Said> = self.said_of_knock().into_iter().collect();
        if self.rich {
            let text = "There is less air than the fuel needs: carbon monoxide leaves with the \
                        smoke, which is poisonous, and part of the heat of the fuel goes with it.";
            out.push((Weight::Warning, text.to_owned()));
        }
        if let Some(r) = self.doubted_range() {
            out.push(r);
        }
        if self.asked.fire.is_some() {
            let text = "The course of the fire is put in, not found: this cannot tell how another \
                        shape of chamber, spark or fuel would burn. Set it by a measured pressure.";
            out.push((Weight::Note, text.to_owned()));
        }
        if self.ran.nitric.is_some() {
            let text =
                "The nitric oxide is that of the thermal way in one even zone of burnt gas. \
                        What burns first gets hotter than that and makes more: a trend.";
            out.push((Weight::Note, text.to_owned()));
        }
        out.push((
            Weight::Note,
            match (&self.asked.over, &self.ran.flowed) {
                (Over::Shut { .. }, _) | (_, None) => "Work, power and efficiency are those with \
                     the valves shut alone. Changing the gas and rubbing take from them."
                    .to_owned(),
                (_, Some(_)) => format!(
                    "The cycle repeats after {} rounds. The gas in the pipes stands at its \
                     pressure: waves in them, which fill a real cylinder more or less, are not \
                     computed, nor is rubbing.",
                    self.ran.cycles
                ),
            },
        ));
        out
    }

    fn said_of_knock(&self) -> Option<Said> {
        Some(match self.knock.as_ref()? {
            Err(()) => (
                Weight::Note,
                "The gas not yet burnt stays below 600 K: the waiting is not summed up.".to_owned(),
            ),
            Ok(k) => match k.at {
                Some([at, left]) => (
                    Weight::Critical,
                    format!(
                        "It knocks: at {:.1} degrees {:.0} % of the gas is not burnt yet and \
                         ignites by itself. This gas is even and has no hot spots: a sign, not a \
                         yes or no.",
                        at / DEGREE,
                        left / PERCENT
                    ),
                ),
                None if k.sum > NEAR => (
                    Weight::Warning,
                    format!(
                        "The sum of waiting reaches {:.2}, at 1 the gas ignites by itself: hot \
                         spots are enough to make it knock.",
                        k.sum
                    ),
                ),
                None => (
                    Weight::Note,
                    format!(
                        "No sign of knock: the sum of waiting reaches {:.2} of 1. Hot spots are \
                         not in it.",
                        k.sum
                    ),
                ),
            },
        })
    }

    /// The law of the walls is the part that is known least.
    fn doubted_range(&self) -> Option<Said> {
        let works = self.doubted.iter().map(|(_, r)| r.work);
        let least = works.clone().reduce(f64::min)?;
        let most = works.reduce(f64::max)?;
        Some((
            Weight::Note,
            format!(
                "The heat to the walls follows a law fitted to one kind of engine. With 0.7 and \
                 1.3 times as much the work is {least:.1} to {most:.1} J, not {:.1} J: fit the \
                 factor to a measured pressure, and the angle to a run without fire first.",
                self.ran.work
            ),
        ))
    }
}

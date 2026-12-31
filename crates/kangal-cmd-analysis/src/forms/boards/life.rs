// SPDX-License-Identifier: AGPL-3.0-or-later
//! The life of a board over the events of a year (docs/design/boards.md, "A
//! life of events"): the solder of each part and each group of plated holes
//! against every event, and all of them against each other.

use super::body::{all_of, place, refused, why};
use super::solder::{soldered, DAYS, FIRST, PPM};
use crate::analysis::{FormCell, FormValues, Settings, Weight, BOARD_EVENT, BOARD_VIAS};
use crate::analysis_sensors::ZERO_CELSIUS;
use crate::engines::Job;
use kangal_analysis::AnalysisError;
use kangal_boards::course::{cycles, LEAST_SWING};
use kangal_boards::events::{failed, until, Wear};
use kangal_boards::hole::{Hole, Laminate};
use kangal_boards::solder::Cycle;
use kangal_boards::{Cooled, Grid};

/// Points of the curve of the failures.
const POINTS: usize = 41;
/// The shares between which it is drawn.
const DRAWN: [f64; 2] = [1e-3, 0.995];
/// So many of the weakest places have a line of their own.
const WEAKEST: usize = 3;

/// The temperatures of one cycle.
#[derive(Clone, Copy, Debug, PartialEq)]
enum Between {
    /// From the surroundings to what was computed for each place.
    Power,
    /// Of the whole board, °C.
    Both([f64; 2]),
}

/// What comes back so often a year; a course of temperatures has several
/// cycles.
#[derive(Clone, Debug, PartialEq)]
struct Event {
    name: String,
    times: f64,
    /// With the minutes at an end.
    cycles: Vec<(Between, f64)>,
}

/// A place that can fail, and what it bears of each event.
struct Place {
    name: String,
    way: &'static str,
    /// Per event the largest strain and the share of the life one of it uses.
    bears: Vec<[f64; 2]>,
    wear: Wear,
}

fn chamber(name: &str, s: &Settings) -> Result<Between, AnalysisError> {
    let [low, high] = ["low", "high"].map(|id| s.get(id) - ZERO_CELSIUS);
    if high <= low {
        return Err(why(format!(
            "{name}: the hot end of the cycle must be warmer than the cold one"
        )));
    }
    Ok(Between::Both([low, high]))
}

/// What happens to the board in a year.
fn events(job: &Job, s: &Settings) -> Result<Vec<Event>, AnalysisError> {
    let one = |name: &str, own: &Settings, is: &str, times: f64| -> Result<Event, AnalysisError> {
        let between = match is {
            "chamber" => chamber(name, own)?,
            _ => Between::Power,
        };
        Ok(Event {
            name: name.to_owned(),
            times,
            cycles: vec![(between, own.get("dwell"))],
        })
    };
    match s.chosen("cycle") {
        "chamber" => {
            return Ok(vec![one(
                "Cold and hot",
                s,
                "chamber",
                DAYS * s.get("per_day"),
            )?])
        }
        "events" => {}
        _ => {
            return Ok(vec![one(
                "Switched on and off",
                s,
                "power",
                DAYS * s.get("per_day"),
            )?])
        }
    }
    let mut out = Vec::new();
    for (name, own) in all_of(job, &BOARD_EVENT) {
        out.push(one(name, &own, own.chosen("is"), own.get("times"))?);
    }
    if s.chosen("course") == "table" {
        let found = cycles(job.study.course("course"), LEAST_SWING).map_err(refused)?;
        if !found.is_empty() {
            out.push(Event {
                name: format!("Course, {} cycles", found.len()),
                times: s.get("course_times"),
                cycles: (found.iter())
                    .map(|c| (Between::Both([c.low, c.high]), c.dwell))
                    .collect(),
            });
        }
    }
    if out.is_empty() {
        return Err(why(
            "nothing happens to the board in its year: add Board Events, or give a course of \
             temperatures that swings",
        ));
    }
    Ok(out)
}

/// `one`: strain and cycles until half have failed, for the temperatures of
/// the part and of the board at both ends and the minutes there; `hot`: what
/// was computed for this place, °C.
fn place_of(
    name: &str,
    way: &'static str,
    slope: f64,
    all: &[Event],
    [off, part, board]: [f64; 3],
    one: &dyn Fn(&Cycle) -> Result<[f64; 2], AnalysisError>,
) -> Result<Place, AnalysisError> {
    let mut bears = Vec::new();
    for e in all {
        let mut own = [0.0, 0.0];
        for (between, dwell) in &e.cycles {
            let [part, board] = match *between {
                Between::Power => [[off, part], [off, board]],
                Between::Both(ends) => [ends; 2],
            };
            let [strain, half] = one(&Cycle {
                part,
                board,
                dwell: *dwell,
            })?;
            own = [kangal_field::larger(own[0], strain), own[1] + 1.0 / half];
        }
        bears.push(own);
    }
    let yearly = all.iter().zip(&bears);
    Ok(Place {
        name: name.to_owned(),
        way,
        wear: Wear {
            yearly: yearly.map(|(e, b)| e.times * b[1]).sum(),
            slope,
        },
        bears,
    })
}

/// The mean temperature of the board under a group of holes, K.
fn under(grid: &Grid, name: &str, s: &Settings, found: &Cooled) -> Result<f64, AnalysisError> {
    let cells = grid.under(&place(s));
    if cells.is_empty() {
        return Err(why(format!("{name} do not stand on the board")));
    }
    let sum: f64 = cells.iter().map(|n| found.top[*n] + found.bottom[*n]).sum();
    Ok(sum / (2.0 * cells.len() as f64))
}

/// A number, or a line where there is none.
fn cell(v: f64) -> FormCell {
    match v.is_finite() {
        true => v.into(),
        false => "-".to_owned().into(),
    }
}

/// The board as its life sees it.
pub(super) struct Lived<'a, 'j> {
    pub job: &'a Job<'j>,
    pub s: &'a Settings,
    pub parts: &'a [(Settings, &'a str)],
    pub found: &'a Cooled,
    pub grid: &'a Grid,
    /// mm.
    pub thickness: f64,
    /// Of the board along itself, 1/K.
    pub expands: f64,
}

impl Lived<'_, '_> {
    fn places(&self, all: &[Event]) -> Result<Vec<Place>, AnalysisError> {
        let s = self.s;
        let off = s.get("around") - ZERO_CELSIUS;
        let mut out = Vec::new();
        for ((own, name), heat) in self.parts.iter().zip(&self.found.parts) {
            // Pins in holes have no formula.
            let Some((joint, slope)) = soldered(s, own, self.expands) else {
                continue;
            };
            let bears = |c: &Cycle| -> Result<[f64; 2], AnalysisError> {
                let life = joint.life(c).map_err(refused)?;
                Ok([life.strain, life.half])
            };
            let hot = [heat.case, heat.board].map(|t| t - ZERO_CELSIUS);
            out.push(place_of(
                name,
                "Solder",
                slope,
                all,
                [off, hot[0], hot[1]],
                &bears,
            )?);
        }
        if s.is_on("holes") {
            let laminate = Laminate {
                grows: [PPM * s.get("swells"), PPM * s.get("swells_hot")],
                soft: s.get("soft") - ZERO_CELSIUS,
                young: s.get("through"),
            };
            for (name, own) in all_of(self.job, &BOARD_VIAS) {
                let hole = Hole {
                    height: self.thickness,
                    drill: own.get("drill"),
                    plating: own.get("plating"),
                    pitch: (place(&own).area() / own.get("count")).sqrt(),
                };
                let hot = under(self.grid, name, &own, self.found)? - ZERO_CELSIUS;
                let bears = |c: &Cycle| -> Result<[f64; 2], AnalysisError> {
                    let life = hole.life(&laminate, c.board, s.get("gathers"));
                    let life = life.map_err(refused)?;
                    Ok([life.strain, life.half])
                };
                out.push(place_of(
                    name,
                    "Copper of the holes",
                    s.get("scatter"),
                    all,
                    [off, hot, hot],
                    &bears,
                )?);
            }
        }
        Ok(out)
    }

    /// `values` with the life of the board; the solder over one kind of cycle
    /// has been told already.
    pub(super) fn told(&self, mut values: FormValues) -> Result<FormValues, AnalysisError> {
        let s = self.s;
        let all = events(self.job, s)?;
        let mut places = self.places(&all)?;
        places.sort_by(|a, b| a.wear.until(FIRST).total_cmp(&b.wear.until(FIRST)));
        let row = |p: &Place| {
            let each = all.iter().zip(&p.bears);
            each.map(|(e, [strain, worn])| {
                vec![
                    p.name.clone().into(),
                    e.name.clone().into(),
                    e.times.into(),
                    (*strain).into(),
                    cell(1.0 / worn),
                    (100.0 * e.times * worn).into(),
                ]
            })
            .collect::<Vec<Vec<FormCell>>>()
        };
        let lasts = |p: &Place| {
            vec![
                p.name.clone().into(),
                p.way.to_owned().into(),
                (100.0 * p.wear.yearly).into(),
                cell(p.wear.until(FIRST)),
                cell(p.wear.until(0.5)),
            ]
        };
        values = values
            .table("events", places.iter().flat_map(row).collect())
            .table("lasts", places.iter().map(lasts).collect());
        if s.chosen("cycle") == "events" {
            values = self.weakest(values, &places);
        } else {
            values = self.weakest_hole(values, &places);
        }
        Ok(curve(values, &places))
    }

    /// The place that fails first, over all events.
    fn weakest(&self, mut values: FormValues, places: &[Place]) -> FormValues {
        let solder = places.iter().find(|p| p.way == "Solder");
        let years = solder.map(|p| p.wear.until(FIRST));
        if let Some(years) = years.filter(|y| y.is_finite()) {
            values = values.number("years", years);
        }
        if let Some(p) = places.first() {
            values = self.against(values, p);
        }
        let pins = |s: &Settings| soldered(self.s, s, self.expands).is_none();
        let left_out: Vec<&str> = (self.parts.iter())
            .filter(|(s, _)| pins(s))
            .map(|(_, name)| *name)
            .collect();
        if left_out.is_empty() {
            return values;
        }
        let text = format!(
            "The formula for solder is not made for pins in holes; not judged: {}.",
            left_out.join(", ")
        );
        values.say(Weight::Note, text)
    }

    /// The holes alone: `solder.rs` has told of the joints.
    fn weakest_hole(&self, values: FormValues, places: &[Place]) -> FormValues {
        match places.iter().find(|p| p.way != "Solder") {
            Some(p) => self.against(values, p),
            None => values,
        }
    }

    fn against(&self, values: FormValues, p: &Place) -> FormValues {
        let (years, wanted) = (p.wear.until(FIRST), self.s.get("years"));
        let what = match p.way {
            "Solder" => format!("the solder of {}", p.name),
            _ => format!(
                "the copper of the holes {} (with its strain gathered {} times)",
                p.name,
                self.s.get("gathers")
            ),
        };
        if !years.is_finite() {
            return values.say(Weight::Good, format!("Nothing of the year wears {what}."));
        }
        if years < wanted {
            let text = format!(
                "Weakest is {what}: 1 of 100 has failed after {years:.1} years, and {wanted:.0} \
                 are wanted."
            );
            return values.say(Weight::Critical, text);
        }
        if wanted <= 0.0 {
            let text = format!(
                "Weakest is {what}: 1 of 100 has failed after {years:.1} years. Type the years \
                 wanted to have that judged."
            );
            return values.say(Weight::Note, text);
        }
        let text = format!(
            "Weakest is {what}: 1 of 100 has failed after {years:.0} years, more than the \
             {wanted:.0} wanted."
        );
        values.say(Weight::Good, text)
    }
}

/// How many boards have failed over the years.
fn curve(values: FormValues, places: &[Place]) -> FormValues {
    let wears: Vec<Wear> = places.iter().map(|p| p.wear).collect();
    let [first, last] = DRAWN.map(|q| until(&wears, q));
    if !(first.is_finite() && first > 0.0 && last > first) {
        return values;
    }
    let line = |own: &[Wear]| -> Vec<[f64; 2]> {
        let at = |i: usize| first * (last / first).powf(i as f64 / (POINTS - 1) as f64);
        let point = |y: f64| [y, 100.0 * failed(own, y)];
        (0..POINTS).map(at).map(point).collect()
    };
    let mut lines = vec![("Whole board".to_owned(), line(&wears))];
    if places.len() > 1 {
        let own = places.iter().take(WEAKEST);
        lines.extend(own.map(|p| (format!("{}, {}", p.name, p.way), line(&[p.wear]))));
    }
    let years = [0.01, 0.1, 0.5].map(|q| until(&wears, q));
    let [one, ten, half] = years.map(rounded);
    let text = format!(
        "A first failure on 1 of 100 boards after {one} years, on 10 after {ten}, on half after \
         {half}: good to a factor of two either way. The places are taken as independent; \
         parts of one bad batch are not."
    );
    values
        .number("years_one", years[0])
        .number("years_ten", years[1])
        .number("years_half", years[2])
        .chart("failures", lines)
        .say(Weight::Note, text)
}

/// Two digits: no more of a life is known.
fn rounded(v: f64) -> String {
    if v <= 0.0 || !v.is_finite() {
        return "-".to_owned();
    }
    let unit = 10f64.powf(v.log10().floor() - 1.0);
    let digits = (-unit.log10().round()).max(0.0) as usize;
    format!("{:.*}", digits, (v / unit).round() * unit)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_life_has_two_digits() {
        let all = [0.012_34, 2.69, 7.751, 31.4, 1234.0, 0.0].map(rounded);
        assert_eq!(all, ["0.012", "2.7", "7.8", "31", "1200", "-"]);
    }

    /// Two events on one place, by hand: 365 of 3133.9 and 50 of 3984.2.
    #[test]
    fn events_add_up_on_a_place() {
        let of = |times, dwell| Event {
            name: String::new(),
            times,
            cycles: vec![(Between::Both([20.0, 80.0]), dwell)],
        };
        let half = |c: &Cycle| Ok([0.01, if c.dwell > 200.0 { 3133.9 } else { 3984.2 }]);
        let all = [of(365.0, 480.0), of(50.0, 120.0)];
        let p = place_of("U1", "Solder", 4.0, &all, [20.0; 3], &half).unwrap();
        assert!((p.wear.yearly - 0.129_016).abs() < 1e-5);
        assert!((p.wear.until(0.01) - 2.690).abs() < 2e-3);
        let v = curve(FormValues::of(&crate::analysis::BOARD), &[p]);
        assert!(v.fits(&crate::analysis::BOARD));
        assert_eq!(v.charts["failures"].len(), 1);
        assert!((v.numbers["years_half"][0] - 7.751).abs() < 5e-3);
        assert!(v.said[0].text.contains("2.7 years"), "{}", v.said[0].text);
    }
}

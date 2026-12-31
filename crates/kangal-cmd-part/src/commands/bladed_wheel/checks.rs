// SPDX-License-Identifier: AGPL-3.0-or-later
//! The checks beside the shape in the Bladed Wheel dialog: throat, area along
//! the passages, speeds on both sides of a blade at the duty
//! (docs/design/bladed-wheel.md, "Checks beside the shape").

use super::report::{rounded, sizing_error};
use super::rows::{choice, flag};
use super::BladedWheelCommand;
use crate::bladed_wheel::turbo::blade::flank::cuts_in;
use crate::bladed_wheel::turbo::checks::{areas, speeds, throat, Speeds, Stream, Throat};
use crate::bladed_wheel::turbo::throughflow::single::{of_fan, NotTold, Through};
use crate::bladed_wheel::turbo::throughflow::{Place, Refused};
use crate::bladed_wheel::turbo::{Duty, Fibres, WheelKind, WheelSpec};
use crate::command::{Axis, Chart, Field, FieldValue, Series, Unit};
use crate::units::Quantity;

const ON: &str = "f_bw_checks";
const SHOW: &str = "f_bw_checks_show";
pub(super) const CHART: &str = "f_bw_checks_chart";
pub(super) const NOTE: &str = "f_bw_checks_note";
const SHOWS: &[&str] = &["bw_checks_speeds", "bw_checks_areas"];
/// Only a fan has a flow from hub to tip here.
const SHOWS_FAN: &[&str] = &["bw_checks_speeds", "bw_checks_areas", "bw_checks_span"];
const CUTTER: &str = "f_bw_cutter";
/// Radius of a cutter to begin with, mm.
const CUTTER_USUAL: f64 = 3.0;
const FACTORS: [&str; 3] = [
    "f_bw_diffusion_hub",
    "f_bw_diffusion_mean",
    "f_bw_diffusion_tip",
];
const INCIDENCES: [&str; 3] = [
    "f_bw_incidence_hub",
    "f_bw_incidence_mean",
    "f_bw_incidence_tip",
];

/// What the rows show, kept while the wheel and its duty stay the same.
pub(super) struct Checks {
    on: bool,
    show: Show,
    /// Radius of the cutter whose side mills the blades, mm.
    cutter: f64,
    found: Option<Found>,
}

impl Default for Checks {
    fn default() -> Checks {
        Checks {
            on: false,
            show: Show::Speeds,
            cutter: CUTTER_USUAL,
            found: None,
        }
    }
}

/// In the order of the choice.
#[derive(Clone, Copy, PartialEq)]
enum Show {
    Speeds,
    Areas,
    Span,
}

struct Found {
    of: (WheelSpec, Option<Duty>),
    areas: Vec<[f64; 2]>,
    throat: Option<Throat>,
    speeds: Result<Speeds, &'static str>,
    /// Of a fan, from hub to tip.
    span: Option<Result<Through, &'static str>>,
    /// The largest turn of a flank of straight lines, rad.
    turn: Option<f64>,
}

fn not_told(why: NotTold) -> &'static str {
    match why {
        NotTold::OtherKind => "bw_checks_no_duty",
        NotTold::Duty(e) => sizing_error(e),
        NotTold::Flow(Refused::RunsBack(..)) => "bw_checks_span_back",
        NotTold::Flow(Refused::Choked(..)) => "err_bw_choked",
        NotTold::Flow(_) => "bw_checks_span_none",
    }
}

impl Found {
    /// `duty`: none for vanes behind another wheel.
    fn new(spec: &WheelSpec, duty: Option<&Duty>) -> Option<Found> {
        let wheel = spec.wheel().ok()?;
        let flow = |duty: &Duty| {
            let stream = Stream::of(duty, spec).map_err(sizing_error)?;
            speeds(&wheel, &stream, spec.clockwise).map_err(sizing_error)
        };
        Some(Found {
            of: (spec.clone(), duty.copied()),
            areas: areas(&wheel),
            throat: throat(&wheel),
            speeds: duty.map_or(Err("bw_checks_no_duty"), flow),
            span: (duty.filter(|_| spec.kind == WheelKind::AxialFan))
                .map(|d| of_fan(d, spec).map_err(not_told)),
            turn: (spec.fibres == Fibres::Straight)
                .then(|| spec.flank_turn().ok())
                .flatten(),
        })
    }
}

fn reading(key: &'static str, value: f64, unit: Unit) -> Field {
    Field {
        key,
        value: FieldValue::Reading {
            value: rounded(value, 3),
            unit,
            approx: true,
        },
    }
}

fn speed_rows(v: &Speeds) -> Vec<Field> {
    let plain = Unit::Of(Quantity::Real);
    let mut rows = vec![
        reading("f_bw_slowed", v.slowing, plain),
        reading("f_bw_peak", v.peak, plain),
    ];
    rows.extend(v.choking.map(|c| reading("f_bw_choking", c, plain)));
    let angles = v.incidence.into_iter().flatten();
    let named = INCIDENCES.into_iter().zip(angles);
    rows.extend(named.map(|(k, i)| reading(k, i, Unit::Angle)));
    rows
}

fn axis(title: &str) -> Axis {
    Axis {
        title: title.into(),
        logarithmic: false,
    }
}

/// The work, and the numbers of the row at the hub, half way and at the tip.
fn span_rows(t: &Through) -> Vec<Field> {
    let plain = Unit::Of(Quantity::Real);
    let mut rows = vec![reading("f_bw_span_work", t.row.work, plain)];
    let factors = t.row.diffusion.into_iter().flatten();
    rows.extend((FACTORS.into_iter().zip(factors)).map(|(k, v)| reading(k, v, plain)));
    rows
}

/// The speeds from the hub to the tip before and behind the blades.
fn span_chart(t: Option<&Through>) -> Chart {
    let Some(t) = t else {
        return Chart::default();
    };
    let [front, back] = t.sides();
    let series = |name: &str, side: &[Place], of: fn(&Place) -> f64| {
        let (hub, tip) = (side[0].at.x, side[side.len() - 1].at.x);
        let part = |p: &Place| 100.0 * (p.at.x - hub) / (tip - hub);
        Series {
            name: name.into(),
            points: side.iter().map(|p| [part(p), of(p)]).collect(),
        }
    };
    Chart {
        x: axis("From the hub to the tip, %"),
        y: axis("Speed, m/s"),
        series: vec![
            series("Through, before", front, |p| p.through),
            series("Through, behind", back, |p| p.through),
            series("Round the axis, behind", back, |p| p.around),
        ],
    }
}

impl BladedWheelCommand {
    /// Brings the checks up to date while they are shown.
    pub(super) fn check(&mut self) {
        let spec = &self.data.spec;
        let duty = self.before.is_none().then_some(&self.duty);
        if !self.checks.on || self.data.of.is_some() {
            self.checks.found = None;
            return;
        }
        let same = |f: &Found| f.of.0 == *spec && f.of.1.as_ref() == duty;
        if !self.checks.found.as_ref().is_some_and(same) {
            self.checks.found = Found::new(spec, duty);
        }
    }

    pub(super) fn check_rows(&self) -> Vec<Field> {
        let mut rows = vec![flag(ON, self.checks.on)];
        let Some(found) = &self.checks.found else {
            return rows;
        };
        let shows = match found.span {
            Some(_) => SHOWS_FAN,
            None => SHOWS,
        };
        rows.push(choice(SHOW, shows, Some(self.shown_check() as usize)));
        rows.push(Field {
            key: CHART,
            value: FieldValue::Chart,
        });
        let throat = found.throat.map(|t| t.area);
        rows.extend(throat.map(|a| reading("f_bw_throat", a, Unit::Area)));
        if let Some(turn) = found.turn {
            let cutter = self.checks.cutter;
            rows.extend([
                Field {
                    key: CUTTER,
                    value: FieldValue::Length(cutter),
                },
                reading("f_bw_flank_turn", turn, Unit::Angle),
                reading("f_bw_cuts_in", cuts_in(cutter, turn), Unit::Length),
            ]);
        }
        let note = |rows: &mut Vec<Field>| {
            rows.push(Field {
                key: NOTE,
                value: FieldValue::Text,
            });
        };
        if let (Show::Span, Some(span)) = (self.shown_check(), &found.span) {
            match span {
                Ok(t) => rows.extend(span_rows(t)),
                Err(_) => note(&mut rows),
            }
            return rows;
        }
        match &found.speeds {
            Ok(v) => rows.extend(speed_rows(v)),
            Err(_) => note(&mut rows),
        }
        rows
    }

    /// What is shown; a wheel that is no fan any more has no flow from hub to tip.
    fn shown_check(&self) -> Show {
        let span = (self.checks.found.as_ref()).is_some_and(|f| f.span.is_some());
        match self.checks.show {
            Show::Span if !span => Show::Speeds,
            show => show,
        }
    }

    /// Takes one of these rows; false: not its own.
    pub(super) fn set_checks(&mut self, key: &str, value: &FieldValue) -> bool {
        match (key, value) {
            (ON, FieldValue::Bool(on)) => self.checks.on = *on,
            (SHOW, FieldValue::Choice { selected, .. }) => {
                self.checks.show = match selected {
                    0 => Show::Speeds,
                    1 => Show::Areas,
                    _ => Show::Span,
                };
            }
            (CUTTER, FieldValue::Length(v)) => {
                if *v > 0.0 {
                    self.checks.cutter = *v;
                }
            }
            _ => return false,
        }
        self.check();
        true
    }

    /// Why there are no speeds.
    pub(super) fn check_note(&self) -> Option<&'static str> {
        let found = self.checks.found.as_ref()?;
        match (self.shown_check(), &found.span) {
            (Show::Span, Some(span)) => span.as_ref().err().copied(),
            _ => found.speeds.as_ref().err().copied(),
        }
    }

    pub(super) fn check_chart(&self) -> Chart {
        let Some(found) = &self.checks.found else {
            return Chart::default();
        };
        let series = |name: &str, points: &[[f64; 2]]| Series {
            name: name.into(),
            points: points.iter().map(|p| [100.0 * p[0], p[1]]).collect(),
        };
        if self.shown_check() == Show::Span {
            return span_chart(found.span.as_ref().and_then(|s| s.as_ref().ok()));
        }
        let areas = self.shown_check() == Show::Areas;
        let (title, all) = match (&found.speeds, areas) {
            (Ok(v), false) => (
                "Relative speed, m/s",
                vec![
                    series("Suction side", &v.suction),
                    series("Between", &v.mean),
                    series("Pressure side", &v.pressure),
                ],
            ),
            (Err(_), false) => ("Relative speed, m/s", Vec::new()),
            (_, true) => (
                "Area of all passages, mm\u{b2}",
                vec![series("Area", &found.areas)],
            ),
        };
        Chart {
            x: axis("Along the blade, front to back, %"),
            y: axis(title),
            series: all,
        }
    }
}

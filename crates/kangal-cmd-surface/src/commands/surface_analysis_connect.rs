// SPDX-License-Identifier: AGPL-3.0-or-later
//! The Connect Checker's part of the surface analyses: what counts as a joint,
//! the limits it is held against, and what of it is shown
//! (docs/design/gsd-offset-extrapolate-blend.md §5).

use super::surface_analysis::{ramp, AnalysisCommand, Found, RED};
use crate::command::{number_text, Field, FieldValue, Unit};
use kangal_kernel::brep::Solid;
use kangal_kernel::gsd_ops::joints::{connections, joints, Connection, Gap, Open};

/// What the Connect Checker colours and labels the connections by.
pub(super) const CONNECT_READINGS: &[&str] = &["opt_an_distance", "opt_an_angle", "opt_an_jump"];

/// The angle drawn red without a limit: Join's limit for tangent (radians).
const RED_ANGLE: f64 = 0.5 * std::f64::consts::PI / 180.0;

/// So many readings along an edge at the least.
const SAMPLES: usize = 25;

/// The colour of a stretch out of reach, no colour of the scale.
const OPEN: [u8; 3] = [230, 60, 200];

/// The settings. Three values are distance (mm), angle (radians) and jump of
/// curvature (a part of 1).
pub(super) struct Joints {
    /// The largest gap a connection may have, mm.
    pub max_gap: f64,
    /// The edges faces of one element share, too.
    pub internal: bool,
    /// What it colours by.
    pub reading: usize,
    /// Connections whose largest reading is below this are not shown.
    pub from: [f64; 3],
    /// Is a joint held against `limits`?
    pub limited: bool,
    pub limits: [f64; 3],
}

impl Default for Joints {
    fn default() -> Joints {
        let kept = crate::surface_check::SurfaceCheck::default();
        Joints {
            max_gap: kept.max_gap,
            internal: false,
            reading: 0,
            from: [0.0; 3],
            limited: false,
            limits: [
                kept.limit_distance,
                kept.limit_angle,
                kept.limit_jump / 100.0,
            ],
        }
    }
}

/// What was met.
#[derive(Default)]
pub(super) struct Met {
    /// Connections shown.
    count: usize,
    /// The largest of each reading among them; `None`: there are none.
    largest: Option<[f64; 3]>,
    /// Of all connections: those a limit is broken at, and those where one
    /// sheet lies back on the other.
    failed: usize,
    folded: usize,
    /// The stretches out of reach: how many, their length, the widest gap.
    open: usize,
    open_length: f64,
    open_width: f64,
}

impl Met {
    /// The text of a row.
    pub fn text(&self, key: &str) -> String {
        match (key, self.largest) {
            ("f_an_jump_max", Some(l)) => number_text(100.0 * l[2], 1),
            _ => "-".into(),
        }
    }
}

/// The three readings of `g`.
fn values(g: &Gap) -> [f64; 3] {
    [g.distance, g.angle, g.curvature]
}

impl Joints {
    /// Is a joint worse than a limit allows? One with a stretch out of reach
    /// always is.
    fn fails(&self, c: &Connection) -> bool {
        let (distance, angle, jump) = c.worst();
        let over = |value: f64, k: usize| value > self.limits[k] + 1e-9;
        !c.open.is_empty() || over(distance, 0) || over(angle, 1) || over(jump, 2)
    }

    /// What counts as all red.
    fn full(&self) -> f64 {
        if self.limited {
            return self.limits[self.reading].max(1e-12);
        }
        match self.reading {
            0 => self.max_gap.max(1e-12),
            1 => RED_ANGLE,
            _ => 1.0,
        }
    }

    /// Reads the joints of `solids` and draws them.
    pub fn read(&self, solids: &[&Solid], found: &mut Found) {
        let mut all = Vec::new();
        match solids {
            [one] => all.extend(connections(one, None, self.max_gap, SAMPLES)),
            many => {
                for (i, a) in many.iter().enumerate() {
                    for b in &many[i + 1..] {
                        all.extend(connections(a, Some(*b), self.max_gap, SAMPLES));
                    }
                }
            }
        }
        if self.internal {
            all.extend(solids.iter().flat_map(|s| joints(s, SAMPLES)));
        }
        for c in &all {
            self.show(c, found);
        }
    }

    fn show(&self, c: &Connection, found: &mut Found) {
        let met = &mut found.met;
        let fails = self.limited && self.fails(c);
        met.failed += usize::from(fails);
        met.folded += usize::from(c.is_folded());
        for open in &c.open {
            met.open += 1;
            met.open_length += open.length;
            met.open_width = met.open_width.max(open.width());
        }
        let (distance, angle, jump) = c.worst();
        let worst = [distance, angle, jump];
        // What is wrong is shown whatever is left out as small.
        let is_small = worst[self.reading] < self.from[self.reading];
        if is_small && !fails && c.open.is_empty() && !c.is_folded() {
            return;
        }
        met.count += 1;
        let before = met.largest.unwrap_or([0.0; 3]);
        met.largest = Some([0, 1, 2].map(|k| before[k].max(worst[k])));

        let full = self.full();
        let value = |g: &Gap| values(g)[self.reading];
        let overlay = &mut found.overlay;
        for w in c.stretches.iter().flat_map(|s| s.windows(2)) {
            let v = value(&w[0]).max(value(&w[1]));
            overlay.coloured.push(([w[0].at, w[1].at], ramp(v / full)));
        }
        if let Some(g) = c.gaps().max_by(|a, b| value(a).total_cmp(&value(b))) {
            overlay.lines.push([g.at, g.other]);
            let text = match self.reading {
                0 => format!("{:.4} mm", g.distance),
                1 => format!("{:.3}°", g.angle.to_degrees()),
                _ => format!("{:.1} %", 100.0 * g.curvature),
            };
            overlay.labels.push((g.at, text));
        }
        for open in &c.open {
            let Open { points, widest, .. } = open;
            for w in points.windows(2) {
                overlay.coloured.push(([w[0], w[1]], OPEN));
            }
            overlay.coloured.push((*widest, RED));
            let text = format!("{:.2} mm: {:.4} mm", open.length, open.width());
            overlay.labels.push((widest[0], text));
        }
    }

    /// The rows of the dialog.
    pub fn rows(&self, met: &Met) -> Vec<Field> {
        let row = |key, value| Field { key, value };
        let mut rows = vec![
            row("f_an_max_gap", FieldValue::Length(self.max_gap)),
            row("f_an_internal", FieldValue::Bool(self.internal)),
            row(
                "f_an_show",
                FieldValue::Choice {
                    options: CONNECT_READINGS,
                    selected: self.reading,
                },
            ),
        ];
        let from = self.from[self.reading];
        rows.push(match self.reading {
            0 => row("f_an_from_distance", FieldValue::Length(from)),
            1 => row("f_an_from_angle", FieldValue::Angle(from)),
            _ => row("f_an_from_jump", FieldValue::Number(100.0 * from)),
        });
        rows.push(row("f_an_limited", FieldValue::Bool(self.limited)));
        if self.limited {
            let [distance, angle, jump] = self.limits;
            rows.push(row("f_an_limit_distance", FieldValue::Length(distance)));
            rows.push(row("f_an_limit_angle", FieldValue::Angle(angle)));
            rows.push(row("f_an_limit_jump", FieldValue::Number(100.0 * jump)));
        }
        rows.push(row("f_an_connections", FieldValue::Count(met.count)));
        if self.limited {
            rows.push(row("f_an_failed", FieldValue::Count(met.failed)));
        }
        let reading = AnalysisCommand::reading;
        let largest = |k: usize| met.largest.map(|l| l[k]);
        rows.push(row("f_an_gap_max", reading(largest(0), Unit::Length)));
        rows.push(row("f_an_angle_max", reading(largest(1), Unit::Angle)));
        rows.push(row("f_an_jump_max", FieldValue::Text));
        // Only what is there: most joints have none of these.
        if met.folded > 0 {
            rows.push(row("f_an_folded", FieldValue::Count(met.folded)));
        }
        if met.open > 0 {
            rows.push(row("f_an_open", FieldValue::Count(met.open)));
            let length = reading(Some(met.open_length), Unit::Length);
            rows.push(row("f_an_open_length", length));
            let width = reading(Some(met.open_width), Unit::Length);
            rows.push(row("f_an_open_width", width));
        }
        rows
    }

    /// Takes the value of a row of [`Joints::rows`].
    pub fn set(&mut self, key: &str, value: &FieldValue) {
        match (key, value) {
            ("f_an_internal", FieldValue::Bool(b)) => self.internal = *b,
            ("f_an_limited", FieldValue::Bool(b)) => self.limited = *b,
            ("f_an_show", FieldValue::Choice { selected, .. }) => {
                self.reading = (*selected).min(CONNECT_READINGS.len() - 1)
            }
            ("f_an_max_gap", FieldValue::Length(v)) if v.is_finite() && *v > 0.0 => {
                self.max_gap = *v
            }
            (_, FieldValue::Length(v) | FieldValue::Angle(v) | FieldValue::Number(v))
                if v.is_finite() && *v >= 0.0 =>
            {
                match key {
                    "f_an_from_distance" => self.from[0] = *v,
                    "f_an_from_angle" => self.from[1] = *v,
                    "f_an_from_jump" => self.from[2] = *v / 100.0,
                    "f_an_limit_distance" => self.limits[0] = *v,
                    "f_an_limit_angle" => self.limits[1] = *v,
                    "f_an_limit_jump" => self.limits[2] = *v / 100.0,
                    _ => {}
                }
            }
            _ => {}
        }
    }
}

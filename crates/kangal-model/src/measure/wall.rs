// SPDX-License-Identifier: AGPL-3.0-or-later
//! The wall behind a clicked place of a face, as Measure Item shows it
//! (docs/design/measure.md, "Wall thickness").

use super::{info, point, reading, Element, Report};
use crate::command::{Field, Unit};
use crate::units::NumberFormat;
use glam::DVec3;
use kangal_kernel::measure::{Wall, Walls};

/// Ball and way across tell apart from here on, mm.
const SAME: f64 = 1e-4;

/// The walls of the body measured last, and what was read of them.
#[derive(Default)]
pub struct WallReading {
    walls: Option<Walls>,
    /// What [`WallReading::here`] and `least` belong to.
    of: Option<(usize, DVec3)>,
    here: Option<Wall>,
    /// Of the face; the inner `None`: it has no wall.
    least: Option<(usize, Option<Wall>)>,
}

impl WallReading {
    /// Reads the wall at `at` of the face `e`, and with `least` the thinnest
    /// one behind the face. What is known already is not worked out again.
    /// `false`: stopped, to be asked again.
    pub fn read(&mut self, e: &Element, at: DVec3, least: bool) -> bool {
        let Element::Face { solid, face } = e else {
            *self = WallReading::default();
            return true;
        };
        let stopped = kangal_kernel::interrupt::stopped;
        if !self.walls.as_ref().is_some_and(|w| w.of(solid)) {
            *self = WallReading::default();
            if stopped() {
                return false;
            }
            self.walls = Walls::new(solid);
        }
        let Some(walls) = &self.walls else {
            return !stopped();
        };
        if self.of != Some((*face, at)) {
            let here = walls.at(*face, at);
            if stopped() {
                return false;
            }
            (self.of, self.here) = (Some((*face, at)), here);
        }
        if least && self.least.is_none_or(|l| l.0 != *face) {
            let thinnest = walls.least(*face);
            if stopped() {
                return false;
            }
            self.least = Some((*face, thinnest));
        }
        true
    }

    /// The rows of the clicked place, and its wall drawn in the view.
    pub fn add_to(&self, r: &mut Report, d: NumberFormat) {
        let Some(w) = self.here else {
            return;
        };
        let across = reading("f_m_wall", w.across, Unit::Length, w.exact);
        // Before the accuracy row.
        let end = r.rows.len().saturating_sub(1);
        r.rows.insert(end, across);
        if w.across - w.ball > SAME {
            let ball = reading("f_m_wall_ball", w.ball, Unit::Length, false);
            r.rows.insert(end + 1, ball);
        }
        draw(r, &w, d);
    }

    /// The rows of the thinnest wall of the face, and the wall drawn.
    pub fn add_least(&self, r: &mut Report, d: NumberFormat) -> Vec<Field> {
        match self.least {
            None => Vec::new(),
            Some((_, None)) => vec![info("f_m_wall_least", "m_no_wall")],
            Some((_, Some(w))) => {
                draw(r, &w, d);
                vec![
                    reading("f_m_wall_least", w.across, Unit::Length, false),
                    point("f_m_wall_least_at", w.from, false),
                ]
            }
        }
    }
}

fn draw(r: &mut Report, w: &Wall, d: NumberFormat) {
    let text = reading("f_m_wall", w.across, Unit::Length, w.exact);
    let text = text.value.reading_text_in(&d).unwrap_or_default();
    r.overlay.points.extend([w.from, w.to]);
    r.overlay.lines.push([w.from, w.to]);
    r.overlay.labels.push((0.5 * (w.from + w.to), text));
}

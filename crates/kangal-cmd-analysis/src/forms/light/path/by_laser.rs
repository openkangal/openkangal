// SPDX-License-Identifier: AGPL-3.0-or-later
//! A laser beam through the same lens: its new waist and what the rims take.

use super::outcome::{cell, text, Told};
use crate::analysis::{FormCell, FormValues, Weight};
use kangal_optics::lens::Laser;
use kangal_optics::OpticsError;

/// Less light than this through the narrowest rim is told of: the beam then
/// gets rings.
const CLEAN: f64 = 0.99;
/// A beam wider than this part of a face, against the clear radius, meets the
/// errors of the lens, which are not counted for a laser.
const NARROW: f64 = 0.2;

impl Told<'_> {
    pub(super) fn by_laser(&self, mut out: FormValues) -> Result<FormValues, OpticsError> {
        if !self.s.is_on("laser") {
            return Ok(out);
        }
        let laser = Laser {
            nm: self.asked.nm[0],
            waist: self.s.get("waist"),
            before: self.s.get("waist_before"),
            quality: self.s.get("quality"),
        };
        let system = &self.found.system;
        let made = laser.through(system)?;
        let ahead = if self.found.comes_out_ahead() {
            1.0
        } else {
            -1.0
        };
        let last = self.found.behind(0.0);
        let faces = system.surfaces.iter().zip(&self.found.met);
        let rows = faces.clone().zip(&made.radii).map(|((s, met), r)| {
            let row: Vec<FormCell> = vec![text(&met.name), cell(*r), cell(2.0 * s.clear)];
            row
        });
        out = out
            .table("laser", rows.collect())
            .number("laser_waist", made.waist)
            .number("laser_place", ahead * (made.place - last))
            .number("laser_spread", made.spread)
            .number("laser_through", 100.0 * made.through);
        if made.through < CLEAN {
            let name = &self.found.met[made.narrowest].name;
            out = out.say(
                Weight::Warning,
                format!(
                    "The rim of {name} lets {:.1} % of the laser beam through: what is cut off makes rings around it.",
                    100.0 * made.through
                ),
            );
        }
        let wide = faces
            .zip(&made.radii)
            .find(|((s, _), r)| **r > NARROW * s.clear);
        if let Some(((_, met), _)) = wide {
            out = out.say(
                Weight::Note,
                format!(
                    "The laser beam fills more than a fifth of {}: the errors of the lens, which are not in these numbers, may widen its waist.",
                    met.name
                ),
            );
        }
        Ok(out)
    }
}

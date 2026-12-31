// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the value shown adds up to (docs/design/looking-inside.md): on the
//! plane of the section, in the bodies, against another study, and how the
//! part moved as a whole; and the plane that a flat face gives.

use super::super::analysis_cut::Cut;
use super::Results;
use crate::analysis::{AgainstHow, Shown, Support};
use crate::analysis_state::face_of;
use crate::i18n::tr;
use crate::picture::{apart, sums, turned, Solved};
use crate::table::{Cell, Table};
use crate::units::Quantity as Q;
use kangal_analysis::Summed;

pub(super) const INSIDE: &str = "f_ana_inside";

/// The rows as they are gathered.
struct Rows<'a> {
    of: &'a Results,
    /// What the value measures; one's own has its unit beside it.
    what: Q,
    unit: String,
    out: Vec<Vec<Cell>>,
}

impl Rows<'_> {
    fn text(&mut self, key: &str, said: String) {
        self.out
            .push(vec![Cell::text(tr(self.of.lang, key)), Cell::text(said)]);
    }

    fn told(&self, v: f64) -> String {
        format!("{}{}", self.of.format.result(self.what, v), self.unit)
    }

    fn value(&mut self, key: &str, v: Option<f64>) {
        let said = match v.filter(|v| v.is_finite()) {
            Some(v) => self.told(v),
            None => tr(self.of.lang, "ana_mean_no_value").to_owned(),
        };
        self.text(key, said);
    }

    fn of(&mut self, key: &str, q: Q, v: f64) {
        let said = self.of.format.result(q, v);
        self.text(key, said);
    }

    fn percent(&mut self, key: &str, part: f64) {
        self.text(key, format!("{:.2} %", 100.0 * part));
    }

    /// How much of `s` is without a value, when that is not nothing.
    fn missing(&mut self, s: &Summed) {
        if s.known > 0.0 && s.missing() > 1e-9 {
            self.percent("ana_sum_without", s.missing());
        }
    }

    fn range(&mut self, s: &Summed) {
        if s.range[0] <= s.range[1] {
            self.value("ana_sum_least", Some(s.range[0]));
            self.value("ana_sum_most", Some(s.range[1]));
        }
    }
}

impl Results {
    /// The table under the section; empty when nothing adds up.
    pub(super) fn inside_table(&self, other: Option<&Solved>) -> Table {
        let Some(solved) = &self.solved else {
            return Table::default();
        };
        let seen = self.still.as_ref().unwrap_or(solved);
        let own = self.picture.own.as_ref();
        let own = own.filter(|_| self.picture.shown == Shown::Own);
        let step = solved.fields.steps.get(self.picture.step);
        let what = self.picture.shown.quantity().zip(step);
        let mut rows = Rows {
            of: self,
            what: what.map_or(Q::Real, |(q, step)| q.measures(step)),
            unit: own.map_or_else(String::new, |o| match o.unit.trim() {
                "" => String::new(),
                unit => format!(" {unit}"),
            }),
            out: Vec::new(),
        };
        // Without a section or a limit the sums of a whole part say little and
        // take their time.
        let asked = self.picture.cut.is_some() || self.picture.beyond.is_some() || own.is_some();
        let in_room = step.is_some_and(|s| s.room.is_some());
        if (asked || in_room) && self.picture.shown.has_values() {
            self.sum_rows(seen, &mut rows);
        }
        self.apart_rows(seen, other, &mut rows);
        self.whole_rows(solved, &mut rows);
        let heads = ["ana_sum_what", "ana_sum_value"];
        let heads = heads.map(|k| tr(self.lang, k).to_owned()).to_vec();
        match rows.out.is_empty() {
            true => Table::default(),
            false => Table {
                heads,
                rows: rows.out,
            },
        }
    }

    fn sum_rows(&self, seen: &Solved, rows: &mut Rows) {
        let Some(s) = sums(seen, &self.picture) else {
            return;
        };
        if let Some(on) = &s.on_plane {
            rows.of("ana_sum_area", Q::Area, on.size);
            // On the walls of a flow alone there is no value on the plane.
            if on.known > 0.0 {
                rows.value("ana_sum_by_area", on.mean());
                rows.missing(on);
                rows.range(on);
            }
        }
        if let Some(f) = &s.flowing {
            let litres = self.format.result_number(Q::Real, 6e4 * f.volume);
            rows.text("ana_sum_flow", format!("{litres} l/min"));
            let known = s.on_plane.is_some_and(|on| on.known > 0.0);
            match f.mean {
                Ok(v) if known => rows.value("ana_sum_by_flow", Some(v)),
                Err(why) if known => {
                    let said = tr(self.lang, why).to_owned();
                    rows.text("ana_sum_by_flow", said);
                }
                _ => {}
            }
        }
        if let Some(all) = &s.inside {
            rows.of("ana_sum_volume", Q::Volume, all.size);
            rows.value("ana_sum_by_volume", all.mean());
            rows.missing(all);
            if let Some(beyond) = &s.beyond {
                rows.of("ana_sum_beyond", Q::Volume, beyond.size);
                rows.percent("ana_sum_beyond_part", beyond.size / all.size);
            }
        }
    }

    /// How far it is from the study it is held against.
    fn apart_rows(&self, seen: &Solved, other: Option<&Solved>, rows: &mut Rows) {
        let held = self.picture.against;
        let Some((held, other)) = held.zip(other) else {
            return;
        };
        if held.how != AgainstHow::Difference {
            return;
        }
        let other_still = self.picture.still.then(|| other.still(held.step)).flatten();
        let other = other_still.as_ref().unwrap_or(other);
        let Some(a) = apart(seen, &self.picture, other) else {
            return;
        };
        let at = a.at.to_array().map(|v| self.format.result(Q::Length, v));
        let largest = format!("{} ({})", rows.told(a.largest), at.join(", "));
        rows.text("ana_apart_largest", largest);
        rows.value("ana_apart_rms", Some(a.rms));
        if let Some(part) = a.share {
            rows.percent("ana_apart_share", part);
        }
        if a.without > 0 {
            rows.text("ana_apart_without", a.without.to_string());
        }
        if a.other_mesh {
            let said = tr(self.lang, "ana_note_other_mesh").to_owned();
            rows.text("ana_apart_how", said);
        }
    }

    /// The movement that was taken away.
    fn whole_rows(&self, solved: &Solved, rows: &mut Rows) {
        if !self.picture.still {
            return;
        }
        let Some(whole) = solved.whole_move(self.picture.step) else {
            rows.text(
                "ana_whole_moved",
                tr(self.lang, "ana_whole_none").to_owned(),
            );
            return;
        };
        let nodes = &solved.fields.skin.nodes;
        let middle = nodes.iter().sum::<glam::DVec3>() / nodes.len().max(1) as f64;
        // How far the middle went: the shift alone is that of the origin.
        let went = whole.turn * middle + whole.shift - middle;
        let went = went.to_array().map(|v| self.format.result(Q::Length, v));
        rows.text("ana_whole_moved", went.join(", "));
        let (angle, axis) = turned(&whole);
        let axis = axis.to_array().map(|v| format!("{v:.3}")).join(", ");
        let angle = self.format.result(Q::Angle, angle.to_radians());
        let said = tr(self.lang, "ana_whole_about")
            .replacen("{}", &angle, 1)
            .replacen("{}", &axis, 1);
        rows.text("ana_whole_turned", said);
    }

    /// The plane a flat face lies in.
    pub(super) fn plane_of(&self, on: &Support) -> Option<Cut> {
        let solid = self.solved.as_ref()?.solid_of(on)?;
        let face = solid.solid.faces.get(face_of(solid, on)?)?;
        let plane = face.plane()?;
        Cut::through(plane.origin, plane.normal())
    }
}

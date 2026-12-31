// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is known about the chosen part, as a table: dimensions, strength,
//! holes, tightening, load ratings, mass.

use crate::command::ListRow;
use crate::standard_part::library::part::{Groove, Reach};
use crate::standard_part::library::{self, Choice, Data};
use crate::units::{NumberFormat, Quantity};

pub(super) const COLUMNS: [&str; 3] = ["", "Value", "Remark"];
const TO_CHECK: &str = "to be checked";
const ESTIMATE: &str = "estimate";

/// How the part is ordered; empty if there is no such part.
pub fn designation(choice: &Choice) -> String {
    library::data(choice).map_or(String::new(), |d| d.designation)
}

pub(super) fn rows(choice: &Choice, data: &Data, f: &NumberFormat) -> Vec<ListRow> {
    let mut table = Table {
        format: f,
        rows: Vec::new(),
    };
    table.origin(choice);
    table.dimensions(choice, data);
    table.strength(data);
    table.holes(data);
    for r in &data.ratings {
        let remark = if r.estimated { ESTIMATE } else { "" };
        table.force(r.name, r.force, remark);
    }
    for note in &data.notes {
        table.row("Note", "", note);
    }
    table.row("Material", data.material.name, "");
    if let Ok(mass) = library::mass(choice) {
        table.row("Mass", format!("{mass:.4} kg"), "");
    }
    table.rows
}

struct Table<'a> {
    format: &'a NumberFormat,
    rows: Vec<ListRow>,
}

impl Table<'_> {
    fn row(&mut self, name: &str, value: impl AsRef<str>, remark: &str) {
        let text = format!("{name}\t{}\t{remark}", value.as_ref());
        self.rows.push(ListRow::plain(text));
    }

    fn length(&mut self, name: &str, value: f64, remark: &str) {
        self.row(name, self.format.text(Quantity::Length, value), remark);
    }

    fn force(&mut self, name: &str, value: f64, remark: &str) {
        let text = match value {
            small if small < 1000.0 => format!("{small:.0} N"),
            large => format!("{:.1} kN", large / 1000.0),
        };
        self.row(name, text, remark);
    }

    fn stress(&mut self, name: &str, value: f64, remark: &str) {
        self.row(name, format!("{value:.0} MPa"), remark);
    }

    /// A part without a standard is made in more sizes than these.
    fn origin(&mut self, choice: &Choice) {
        let family = library::catalogue::family(&choice.family);
        if family.is_some_and(|f| f.about().standard.is_empty()) {
            self.row("Standard", "none", "usual sizes: set those of your part");
        }
    }

    fn dimensions(&mut self, choice: &Choice, data: &Data) {
        let family = library::catalogue::family(&choice.family);
        let open = family.map_or(&[][..], |f| f.about().source.to_check);
        for d in &data.dimensions {
            let mut remarks = Vec::new();
            if let Some([up, low]) = d.limits {
                remarks.push(format!("{up:+.3} / {low:+.3} mm"));
            }
            if open.contains(&d.symbol) {
                remarks.push(TO_CHECK.into());
            }
            let name = format!("{} ({})", d.name, d.symbol);
            let remark = remarks.join(", ");
            match d.unit {
                "" => self.length(&name, d.value, &remark),
                _ => {
                    let value = self.format.result_number(Quantity::Real, d.value);
                    self.row(
                        &name,
                        format!("{value} {}", d.unit_text()).trim_end(),
                        &remark,
                    );
                }
            }
        }
    }

    fn strength(&mut self, data: &Data) {
        if let Some(class) = &data.class {
            let remark = class.doubt;
            self.stress("Tensile strength", class.tensile, remark);
            self.stress("Yield strength", class.yielding, remark);
            if let Some(proof) = class.proof {
                self.stress("Proof stress", proof, remark);
            }
        }
        if let Some(t) = &data.tightening {
            self.row(
                "Tightening torque",
                format!("{:.3} N m", t.torque),
                ESTIMATE,
            );
            self.force("Preload", t.preload, ESTIMATE);
        }
    }

    fn holes(&mut self, data: &Data) {
        if let Reach::Grip([least, most]) = data.reach {
            self.length("Holds sheets from", least, "");
            self.length("Holds sheets up to", most, "");
        }
        if let Some(t) = &data.thread {
            let remark = if t.clearance_to_check { TO_CHECK } else { "" };
            if let Some([fine, medium, coarse]) = t.clearance {
                self.length("Clearance hole, fine", fine, "");
                self.length("Clearance hole, medium", medium, remark);
                self.length("Clearance hole, coarse", coarse, remark);
            }
            self.length("Tapping drill", t.tap_drill, "");
        }
        for groove in &data.grooves {
            match *groove {
                Groove::Round {
                    floor,
                    width,
                    to_end,
                } => {
                    self.length("Groove, diameter of the floor", floor, "");
                    self.length("Groove, width", width, "");
                    self.length("Groove, to the end at least", to_end, "");
                }
                Groove::Keyway { width, shaft, hub } => {
                    self.length("Keyway, width", width, "");
                    self.length("Keyway, depth in the shaft", shaft, "");
                    self.length("Keyway, depth in the hub", hub, "");
                }
            }
        }
    }
}

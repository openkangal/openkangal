// SPDX-License-Identifier: AGPL-3.0-or-later
//! The range of a command that Trace, Distance in Motion and Swept Volume go
//! through: which command, in how many steps, and its rows in their windows.

use super::{joint_in_use, mechanism_in_use, motion_text};
use crate::asm_flexible::AsBuilt;
use crate::command::{Cx, Field, FieldValue, ListRow, Unit};
use crate::kinematics::machine::Machine;
use crate::kinematics::range::{positions, Position};
use crate::kinematics::Motion;
use crate::units::{NumberFormat, Quantity};

pub(super) struct Range {
    machine: Option<Machine>,
    /// The commands: the names of their joints and their limits.
    rows: Vec<ListRow>,
    chosen: usize,
    steps: i64,
    most: i64,
}

impl Range {
    /// Goes in `steps` until told otherwise, in `most` at most.
    pub fn new(steps: i64, most: i64) -> Self {
        Range {
            machine: None,
            rows: Vec::new(),
            chosen: 0,
            steps,
            most,
        }
    }

    /// Takes the mechanism in use, and its command that is selected.
    pub fn begin(&mut self, cx: &Cx) -> Result<(), &'static str> {
        let id = mechanism_in_use(cx).ok_or("err_kin_no_mechanism")?;
        let (Some(p), Some(built)) = (cx.doc.product(), AsBuilt::of(cx)) else {
            return Err("err_asm_not_product");
        };
        let m = p.mechanism(id).ok_or("err_kin_no_mechanism")?;
        let machine = Machine::new(p, &built, m);
        if machine.commands.is_empty() {
            return Err("err_kin_not_ready");
        }
        let at = joint_in_use(cx, m);
        let row = |c: &crate::kinematics::machine::Command| {
            let name = m.joint(c.joint).map_or("", |j| j.name.as_str());
            let [lower, upper] = [c.lower, c.upper].map(|v| motion_text(cx, c.motion, v));
            ListRow {
                key: "",
                items: Vec::new(),
                text: Some(format!("{name}: {lower} .. {upper}")),
            }
        };
        self.rows = machine.commands.iter().map(row).collect();
        let selected = machine.commands.iter().position(|c| Some(c.joint) == at);
        // One that follows another command goes with that one.
        self.chosen = machine.leader(selected.unwrap_or(0));
        self.machine = Some(machine);
        Ok(())
    }

    pub fn machine(&self) -> Option<&Machine> {
        self.machine.as_ref()
    }

    pub fn chosen(&self) -> usize {
        self.chosen
    }

    pub fn steps(&self) -> usize {
        self.steps as usize
    }

    pub fn positions(&self) -> Vec<Position> {
        let machine = self.machine.as_ref();
        machine.map_or_else(Vec::new, |m| positions(m, self.chosen, self.steps()))
    }

    pub fn motion(&self) -> Option<Motion> {
        Some(self.machine.as_ref()?.commands.get(self.chosen)?.motion)
    }

    pub fn unit(&self) -> Unit {
        match self.motion() {
            Some(Motion::Length) => Unit::Length,
            _ => Unit::Angle,
        }
    }

    /// The head of a table's first column and what its values are
    /// divided by, in the units of `f`.
    pub fn column(&self, f: &NumberFormat) -> (String, f64) {
        let (name, quantity) = match self.motion() {
            Some(Motion::Length) => ("length", Quantity::Length),
            _ => ("angle", Quantity::Angle),
        };
        let (unit, factor) = f.column(quantity);
        (format!("{name} ({unit})"), factor)
    }

    /// The rows of the window, the steps under the key `steps`.
    pub fn fields(&self, steps: &'static str) -> [Field; 2] {
        [
            Field {
                key: "f_kin_commands",
                value: FieldValue::List {
                    rows: self.rows.len(),
                    selected: Some(self.chosen),
                },
            },
            Field {
                key: steps,
                value: FieldValue::Integer {
                    value: self.steps,
                    min: 1,
                    max: self.most,
                },
            },
        ]
    }

    pub fn rows(&self) -> Vec<ListRow> {
        self.rows.clone()
    }

    /// Chooses the command of `row`; false when there is none.
    pub fn choose(&mut self, row: Option<usize>) -> bool {
        let row = row.filter(|r| *r < self.rows.len());
        if let Some(row) = row {
            self.chosen = self.machine.as_ref().map_or(row, |m| m.leader(row));
        }
        row.is_some()
    }

    pub fn set_steps(&mut self, value: i64) {
        self.steps = value.clamp(1, self.most);
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! The tip clearance from the running wheel: the gap wanted when it is hot
//! and turns, and the one to make it with (docs/design/bladed-wheel.md
//! section 6).

use super::report;
use super::rows::{row, As, Row};
use super::BladedWheelCommand;
use crate::bladed_wheel::turbo::duty::Figure;
use crate::bladed_wheel::turbo::running::{Gap, Metal, Running, WORKSHOP};
use crate::bladed_wheel::turbo::WheelKind;
use crate::command::{Field, FieldValue, Unit};

const ON: &str = "f_bw_running";
const COLD: &str = "f_bw_gap_cold";
const WHOLE: &str = "f_bw_run_whole";

const ROWS: [Row<Running>; 8] = [
    row("f_bw_gap", As::Length, |r| &mut r.gap),
    row("f_bw_run_speed", As::Number, |r| &mut r.speed),
    row("f_bw_run_wheel", As::Number, |r| &mut r.wheel_temperature),
    row("f_bw_run_housing", As::Number, |r| {
        &mut r.housing_temperature
    }),
    row("f_bw_expansion", As::Number, |r| &mut r.wheel.expansion),
    row("f_bw_modulus", As::Number, |r| &mut r.wheel.modulus),
    row("f_bw_metal_density", As::Number, |r| &mut r.wheel.density),
    row("f_bw_housing_expansion", As::Number, |r| {
        &mut r.housing_expansion
    }),
];

impl BladedWheelCommand {
    /// Whether the wheel turns with free tips below a housing.
    fn has_gap(&self) -> bool {
        let spec = &self.data.spec;
        let stands = matches!(spec.kind, WheelKind::GuideVanes | WheelKind::Diffuser);
        !stands && spec.ring <= 0.0
    }

    pub(super) fn running_rows(&self) -> Vec<Field> {
        if !self.has_gap() {
            return Vec::new();
        }
        let running = self.data.running;
        let value = FieldValue::Bool(running.is_some());
        let mut rows = vec![Field { key: ON, value }];
        if let (Some(running), Some(gap)) = (running, self.gap()) {
            rows.extend(ROWS.iter().map(|r| r.field(&running)));
            let read = |key, value| Field {
                key,
                value: FieldValue::Reading {
                    value: report::rounded(value, 3),
                    unit: Unit::Length,
                    approx: true,
                },
            };
            rows.extend([
                read("f_bw_by_heat", gap.by_heat),
                read("f_bw_by_spin", gap.by_spin),
                read("f_bw_housing_growth", gap.housing),
                read(COLD, gap.cold),
            ]);
            rows.push(Field {
                key: WHOLE,
                value: FieldValue::Bool(running.whole),
            });
            if running.whole {
                let made = running.wheel_made(&self.data.spec);
                rows.push(read(
                    "f_bw_made_diameter",
                    made.front_tip.max(made.back_tip),
                ));
            }
        }
        rows
    }

    /// Takes one of these rows; false: not its own.
    pub(super) fn set_running(&mut self, key: &str, value: &FieldValue) -> bool {
        if let (ON, FieldValue::Bool(on)) = (key, value) {
            self.data.running = on.then(|| self.usual_running());
            return true;
        }
        if let (WHOLE, FieldValue::Bool(on)) = (key, value) {
            if let Some(running) = &mut self.data.running {
                running.whole = *on;
            }
            return true;
        }
        let Some(row) = ROWS.iter().find(|r| r.key == key) else {
            return false;
        };
        if let Some(running) = &mut self.data.running {
            row.take(running, value.clone());
        }
        true
    }

    fn gap(&self) -> Option<Gap> {
        let spec = &self.data.spec;
        let running = self.data.running.as_ref()?;
        Some(running.gap(spec.front_tip.max(spec.back_tip), spec.bore))
    }

    /// The clearance of the wheel follows the running state.
    pub(super) fn follow_running(&mut self) -> Result<(), &'static str> {
        if !self.has_gap() {
            self.data.running = None;
        }
        let Some(gap) = self.gap() else {
            return Ok(());
        };
        if !(gap.cold.is_finite() && gap.cold > 0.0) {
            return Err("err_bw_running");
        }
        // With the whole wheel as it runs, its gap is the running one.
        self.data.spec.clearance = match &self.data.running {
            Some(r) if r.whole => r.gap,
            _ => gap.cold,
        };
        Ok(())
    }

    /// A state to start from: the gap as it is, the speed of the sizing, the
    /// metal and the heat usual for the kind.
    fn usual_running(&self) -> Running {
        let spec = &self.data.spec;
        let hot = matches!(
            spec.kind,
            WheelKind::AxialTurbine | WheelKind::RadialTurbine
        );
        let sized = self.sized.iter().flatten().flat_map(|s| &s.figures);
        let speed = sized.filter(|f| f.0 == Figure::Speed).map(|f| f.1).next();
        // The mean of a wheel lies below the gas that drives it and above
        // the air it takes in.
        let wheel_temperature = match spec.kind {
            WheelKind::RadialCompressor => self.duty.temperature + 60.0,
            _ if hot => self.duty.temperature - 120.0,
            _ => WORKSHOP,
        };
        let metal = if hot { Metal::NICKEL } else { Metal::ALUMINIUM };
        Running {
            gap: spec.clearance,
            speed: speed.unwrap_or(self.duty.speed),
            wheel_temperature,
            housing_temperature: wheel_temperature - if hot { 100.0 } else { 0.0 },
            wheel: metal,
            housing_expansion: metal.expansion,
            whole: false,
        }
    }
}

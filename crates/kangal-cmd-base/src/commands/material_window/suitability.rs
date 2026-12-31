// SPDX-License-Identifier: AGPL-3.0-or-later
//! The right column of the material window: what each kind of study needs of
//! the material at a temperature, and what is missing.

use crate::command::{Cell, Sheet, SheetRow};
use kangal_matdata::{Material, Needs, Readiness, StudyKind, TemperatureRange, TemperatureUnit};

const KINDS: [(StudyKind, &str); 14] = [
    (StudyKind::Static, "Static"),
    (StudyKind::Frequency, "Frequency"),
    (StudyKind::Buckling, "Buckling"),
    (StudyKind::Response, "Dynamic response"),
    (StudyKind::Plastic, "Static with yielding"),
    (StudyKind::Fatigue, "Fatigue"),
    (StudyKind::ThermalSteady, "Heat, steady"),
    (StudyKind::ThermalTransient, "Heat over time"),
    (StudyKind::StrainFatigue, "Fatigue by strain"),
    (StudyKind::Creep, "Creep of hot parts"),
    (StudyKind::Crack, "Cracks"),
    (StudyKind::Rubber, "Rubber"),
    (StudyKind::Flow, "Flow"),
    (StudyKind::FlowHeat, "Flow with heat"),
];

fn check(m: &Material, kind: StudyKind, celsius: f64) -> Option<Readiness> {
    let range = TemperatureRange::at(TemperatureUnit::Celsius.to_kelvin(celsius)).ok()?;
    Some(m.check_for(&Needs::of(kind), range))
}

/// One line for each kind of study.
pub(super) fn sheet(m: &Material, celsius: f64) -> Sheet {
    let row = |(kind, name): (StudyKind, &str)| {
        let state = match check(m, kind, celsius) {
            None => String::new(),
            Some(r) if r.is_ready() => "Ready".to_owned(),
            Some(r) => {
                let missing: Vec<&str> = r.missing.iter().map(|e| e.property.label()).collect();
                format!("Missing: {}", missing.join(", "))
            }
        };
        SheetRow::of(vec![Cell::text(name), Cell::text(state)])
    };
    Sheet {
        columns: vec!["Study".into(), "Material".into()],
        rows: KINDS.map(row).to_vec(),
    }
}

/// Everything there is to say about the study of row `at`: why values cannot
/// be used, and what to know of those that can.
pub(super) fn details(m: &Material, celsius: f64, at: Option<usize>) -> String {
    let (kind, _) = KINDS[at.unwrap_or(0).min(KINDS.len() - 1)];
    let Some(r) = check(m, kind, celsius) else {
        return String::new();
    };
    let mut lines: Vec<String> = r.missing.iter().map(ToString::to_string).collect();
    lines.extend(r.notes.iter().map(ToString::to_string));
    if kind == StudyKind::Static && m.is_directional(kangal_matdata::Property::Elasticity) {
        lines
            .push("Elasticity: a linear study takes the values along x for every direction".into());
    }
    if kind == StudyKind::Static && m.has(kangal_matdata::Property::StrengthByDirection) {
        lines.push(
            "Strength by direction: the plies of a layup are judged by it, a solid by the yield strength alone".into(),
        );
    }
    lines.join("\n")
}

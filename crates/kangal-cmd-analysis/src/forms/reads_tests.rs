// SPDX-License-Identifier: AGPL-3.0-or-later
//! Whatever a described kind of study reads of a material it has to name
//! (`Kind::needing`): only then is its solution out of date when that changes. This
//! walks through the files that compute them and looks for the words such values are read
//! by.

use crate::analysis::{self as an, Filled, StudyForm, StudyKind};
use kangal_matdata::Property;
use std::fs;
use std::path::Path;

/// How a value is read, and which it is.
const READ_BY: &[(&str, Property)] = &[
    ("conductivity_at(", Property::Conductivity),
    ("conductivity(m", Property::Conductivity),
    ("heat_material(", Property::Conductivity),
    ("heat_capacity_at(", Property::HeatCapacity),
    ("melting_range(", Property::MeltingTemperature),
    (".yield_strength", Property::YieldStrength),
    ("tensile_strength_at(", Property::TensileStrength),
    ("hardening_at(", Property::StressStrain),
    ("behaviour(", Property::StressStrain),
    ("behaviour(", Property::SpecialLaw),
    ("behaviour(", Property::Rubber),
    (".thermal_expansion", Property::Expansion),
    ("thermal_strain_at(", Property::Expansion),
    ("breaking_strain(", Property::BreakingStrain),
    ("SnCurve::of(", Property::SnCurve),
    ("StressLife::of(", Property::SnCurve),
    ("Laws::of(", Property::CreepRate),
    ("isotropic_at(", Property::Elasticity),
    ("stiffness_at(", Property::Elasticity),
    ("fracture_toughness_at(", Property::FractureToughness),
    ("crack_growth_at(", Property::CrackGrowth),
    ("resistivity_at(", Property::Resistivity),
    ("permittivity_at(", Property::Permittivity),
    ("loss_tangent_at(", Property::LossTangent),
    ("dielectric_strength_at(", Property::DielectricStrength),
    ("permeability_at(", Property::Permeability),
    ("magnetization_at(", Property::Magnetization),
    ("remanence_at(", Property::Remanence),
    ("coercivity_at(", Property::Coercivity),
    ("melt_flow_at(", Property::MeltFlow),
    ("melt_volume_at(", Property::MeltVolume),
    ("conducts_at(", Property::Resistivity),
];

/// The kinds each folder or file computes, with the settings that make them read most.
fn computed_in(place: &str) -> Option<Vec<StudyKind>> {
    let with = |form: &'static StudyForm, set: &[(&str, f64)]| {
        let own = Filled::usual(form);
        let own = set.iter().fold(own, |own, (id, v)| {
            let next = own.with(id, *v);
            next.unwrap_or_else(|| panic!("{} takes no {id} of {v}", form.id))
        });
        StudyKind::Form(own)
    };
    let usual = |form| vec![with(form, &[])];
    Some(match place {
        // The values it changes one by one; those of the studies it looks at are in
        // their stamps, which go into its own.
        "adjoint" => Vec::new(),
        // Loads of all kinds: a stamp has the expansion where one warms a body.
        "conditions.rs" => Vec::new(),
        "boards" => usual(&an::BOARD),
        "bulk" => usual(&an::BULK_FLOW),
        "burst" => usual(&an::BURST),
        "cell" => usual(&an::CELL),
        "crack" => vec![
            with(&an::CRACK_CASE, &[("metal", 1.0)]),
            with(&an::CRACK_CASE, &[("repeats", 1.0)]),
        ],
        // By the stress of its cycles.
        "creep_life" => vec![with(&an::CREEP_LIFE, &[("cycles", 1.0)])],
        "electric" => usual(&an::ELECTRIC),
        "forming" => vec![with(&an::FORMING, &[]), with(&an::BLANK_ESTIMATE, &[])],
        "heat_path" => usual(&an::HEAT_PATH),
        "machine" => usual(&an::MACHINE),
        "magnetic" => usual(&an::MAGNETIC),
        "melting" => usual(&an::MELTING),
        "mixture" => usual(&an::MIXTURE),
        "moulding" => vec![with(&an::MOULDING, &[("packs", 1.0)])],
        "nonlinear_motion" => usual(&an::NONLINEAR_MOTION),
        "printing" => usual(&an::PRINTING),
        "random_life" => usual(&an::RANDOM_LIFE),
        "running_gap" => usual(&an::RUNNING_GAP),
        "sought.rs" => vec![with(&an::FRAME, &[]), with(&an::THIN, &[])],
        // The metal of a wall yields only where it is followed as it bends far.
        "thin" => vec![with(&an::THIN, &[("far", 1.0), ("yields", 1.0)])],
        "thin_blow" => vec![with(&an::THIN_BLOW, &[("yields", 1.0)])],
        "waves" => vec![with(&an::RESONATOR, &[]), with(&an::ANTENNA_ON_BODY, &[])],
        "wheel_response" => usual(&an::WHEEL_RESPONSE),
        "wheel_strength" => usual(&an::WHEEL_STRENGTH),
        _ => return None,
    })
}

/// The code of `at` and what lies in it, without comments and tests.
fn code_of(at: &Path, out: &mut String) {
    if at.is_dir() {
        for entry in fs::read_dir(at).unwrap() {
            code_of(&entry.unwrap().path(), out);
        }
        return;
    }
    let name = at.file_name().unwrap().to_string_lossy();
    if !name.ends_with(".rs") || name.ends_with("tests.rs") {
        return;
    }
    let text = fs::read_to_string(at).unwrap();
    let own = text.split("#[cfg(test)]").next().unwrap_or_default();
    let lines = own.lines().filter(|l| !l.trim_start().starts_with("//"));
    lines.for_each(|l| out.extend([l, "\n"]));
}

#[test]
fn what_is_read_of_a_material_counts_in_the_stamp() {
    let forms = Path::new(env!("CARGO_MANIFEST_DIR")).join("src/forms");
    let mut lacks = Vec::new();
    let mut seen = 0;
    for entry in fs::read_dir(forms).unwrap() {
        let at = entry.unwrap().path();
        let place = at.file_name().unwrap().to_string_lossy().into_owned();
        let mut code = String::new();
        code_of(&at, &mut code);
        let read = READ_BY.iter().filter(|(word, _)| code.contains(word));
        let read: Vec<_> = read.collect();
        if read.is_empty() {
            continue;
        }
        let Some(kinds) = computed_in(&place) else {
            lacks.push(format!(
                "{place}: say here which kinds of study it computes"
            ));
            continue;
        };
        for (word, property) in read.iter().filter(|_| !kinds.is_empty()) {
            seen += 1;
            let names = |k: &StudyKind| {
                let own = (k.about().needing)(*k);
                own.is_some_and(|needs| needs.reads(*property))
            };
            if !kinds.iter().any(names) {
                lacks.push(format!("{place} reads {property:?} by {word}"));
            }
        }
    }
    assert!(seen > 30, "{seen}");
    assert!(lacks.is_empty(), "{lacks:#?}");
}

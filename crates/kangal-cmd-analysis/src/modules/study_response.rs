// SPDX-License-Identifier: AGPL-3.0-or-later
//! The response cases (docs/design/response-cases.md). A part of module
//! `analysis`.

use super::study_response_text::TEXT;
use crate::analysis::{Following, Shaking, StudyKind, Sweep};
use crate::commands::analysis_studies::StudySetup;
use crate::registry::{Cmd, Factory, Registrar};
use crate::workbench::WorkbenchId::Analysis as ANA;

pub(super) fn register(r: &mut Registrar) {
    let made: &[(&'static str, Factory)] = &[
        ("ana_case_harmonic", |_| {
            Box::new(StudySetup::new(StudyKind::Harmonic(Sweep::USUAL)))
        }),
        ("ana_case_random", |_| {
            Box::new(StudySetup::new(StudyKind::Random(Shaking::USUAL)))
        }),
        ("ana_case_shock", |_| {
            Box::new(StudySetup::new(StudyKind::Shock(Shaking::USUAL)))
        }),
        ("ana_case_motion", |_| {
            let usual = StudyKind::MotionOverTime(Following::USUAL);
            Box::new(StudySetup::new(usual))
        }),
    ];
    for (n, (id, create)) in made.iter().enumerate() {
        r.command(Cmd::new(id).on(ANA).create(*create));
        r.item("tb_ana_cases", 122 + n as u32, id);
    }
    r.help(crate::help::study_response::ENTRIES);
    r.strings(TEXT);
}

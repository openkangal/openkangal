// SPDX-License-Identifier: AGPL-3.0-or-later
//! Rotor Dynamics study and what stands in it (docs/design/study-kinds.md,
//! "Rotors"). A part of module `analysis`.

use super::study_rotor_text::TEXT;
use crate::analysis::{
    Filled, Load, LoadForm, Restraint, Speeds, StudyKind, COUPLED_MACHINE, SWINGING_TORQUE,
};
use crate::command::Command;
use crate::commands::analysis_studies::StudySetup;
use crate::commands::analysis_supports::OnFaces;
use crate::commands::analysis_values::What;
use crate::registry::{Cmd, Factory, Group, Place, Registrar};
use crate::workbench::WorkbenchId::Analysis as ANA;

fn on_faces(r: Restraint) -> Box<dyn Command> {
    Box::new(OnFaces::new(What::Restraint(r)))
}

fn load(form: &'static LoadForm) -> Box<dyn Command> {
    Box::new(OnFaces::new(What::Load(Load::Form(Filled::usual(form)))))
}

pub(super) fn register(r: &mut Registrar, tab: &'static str) {
    let made: &[(&'static str, Factory)] = &[
        ("ana_case_rotor", |_| {
            Box::new(StudySetup::new(StudyKind::Rotor(Speeds::USUAL)))
        }),
        // A small ball bearing.
        ("ana_shaft_bearing", |_| {
            on_faces(Restraint::ShaftBearing {
                stiffness: 20_000.0,
                damping: 0.0,
                faster: None,
                uneven: None,
            })
        }),
        ("ana_wheel", |_| on_faces(Restraint::Wheel)),
        ("ana_coupled_machine", |_| load(&COUPLED_MACHINE)),
        ("ana_swinging_torque", |_| load(&SWINGING_TORQUE)),
    ];
    for (id, create) in made {
        r.command(Cmd::new(id).on(ANA).create(*create));
    }
    r.item("tb_ana_cases", 120, "ana_case_rotor");
    let small: &[&str] = &["ana_wheel", "ana_coupled_machine", "ana_swinging_torque"];
    r.group(Group {
        name: "tb_ana_rotor",
        place: Place::Ribbon(ANA, tab),
        order: 56,
        large: &["ana_shaft_bearing"],
        small,
    });
    r.item("tb_ana_rotor", 10, "ana_shaft_bearing");
    r.item("tb_ana_rotor", 20, "ana_wheel");
    r.item("tb_ana_rotor", 30, "ana_coupled_machine");
    r.item("tb_ana_rotor", 40, "ana_swinging_torque");
    r.help(crate::help::study_rotor::ENTRIES);
    r.strings(TEXT);
}

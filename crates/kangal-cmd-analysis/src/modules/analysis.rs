// SPDX-License-Identifier: AGPL-3.0-or-later
//! Module `analysis`: Analysis (docs/design/
//! analysis-document.md, docs/design/analysis-options.md): the analysis
//! document, its workbench, File > New Analysis, and its commands: the
//! part, mesh, local mesh size, mesh quality and material; the cases; the
//! restraints; the loads; Compute, Results, Values at Points and along a
//! Path, Sensor and Report; Definition of what is selected in the tree. The texts are in
//! analysis_text.rs and analysis_results_text.rs.

use super::analysis_place_text::TEXT as PLACE_TEXT;
use super::analysis_point_text::TEXT as POINT_TEXT;
use super::analysis_results_text::TEXT as RESULTS_TEXT;
use super::analysis_standing_text::TEXT as STANDING_TEXT;
use super::analysis_text::TEXT;
use super::looking_inside_text::TEXT as INSIDE_TEXT;
use super::study_links_text::TEXT as LINKS_TEXT;
use crate::analysis::{
    Filled, HoleRings, Join, Load, LoadForm, LocalSize, PointAxes, Restraint, StudyKind,
    SupportAxes, SweptLayers, BARS_INSIDE, CARRIED_MASS, CLOSED_ROOM, FACE_COAT, FORCE_PAIR,
    FREE_PART, PLIES_IN_BODY, PRESSURE_ALONG,
};
use crate::command::Command;
use crate::commands::analysis_combine::CombinedCase;
use crate::commands::analysis_compute::Compute;
use crate::commands::analysis_detail::DetailAway;
use crate::commands::analysis_mesh::MeshSetup;
use crate::commands::analysis_region::SizeRegion;
use crate::commands::analysis_report::Report;
use crate::commands::analysis_sensor::SensorSetup;
use crate::commands::analysis_setup::{AnalysisMaterial, ChoosePart};
use crate::commands::analysis_studies::StudySetup;
use crate::commands::analysis_supports::OnFaces;
use crate::commands::analysis_values::{What, LAYERS};
use crate::commands::results::{Along, Points, Results};
use crate::commands::study_from::StudyFrom;
use crate::commands::wall_mesh::mesh_dialog;
use crate::registry::{Cmd, Factory, Group, Menu, Place, Registrar};
use crate::ribbon::MAX_SMALL;
use crate::workbench::Family;
use crate::workbench::WorkbenchId::Analysis as ANA;

const TAB: &str = "tab_analysis";
/// Pressures that change over their faces, one button.
const PRESSURES: &[&str] = &[
    "ana_pressure_along",
    "ana_bearing",
    "ana_liquid",
    "ana_closed_room",
];
/// What bodies are made of beside their material, one button.
const MADE_OF: &[&str] = &["ana_bars_inside", "ana_face_coat", "ana_plies_in_body"];

const NONE: [f64; 3] = [0.0; 3];
const UP: [f64; 3] = [0.0, 0.0, 1.0];

/// The dialog of a restraint that starts as `r`.
fn hold(r: Restraint) -> Box<dyn Command> {
    Box::new(OnFaces::new(What::Restraint(r)))
}

/// The dialog of a load that starts as `l`.
fn act(l: Load) -> Box<dyn Command> {
    Box::new(OnFaces::new(What::Load(l)))
}

fn described(form: &'static LoadForm) -> Box<dyn Command> {
    act(Load::Form(Filled::usual(form)))
}

pub fn register(r: &mut Registrar) {
    r.settings(crate::settings::ROWS);
    r.strings(crate::settings::TEXTS);
    r.strings(crate::apart::TEXTS);
    r.strings(crate::told_before::TEXTS);
    r.strings(crate::doubts::TEXTS);
    r.strings(crate::wished_error::TEXT);
    r.workbench(ANA, "wb_analysis", None, 50);
    // New Analysis makes a document: the workspace runs it
    // (workspace_analysis.rs), then opens the part dialog on it.
    r.command(Cmd::new("new_analysis").without_document());
    let made: [(&'static str, Factory); 44] = [
        ("ana_part", |_| Box::new(ChoosePart::default())),
        ("ana_small_detail", |cx| Box::new(DetailAway::new(cx))),
        ("ana_mesh", |_| Box::new(MeshSetup::default())),
        ("ana_local_size", |_| {
            Box::new(OnFaces::new(What::Size(LocalSize::of(1.0))))
        }),
        ("ana_size_region", |_| Box::new(SizeRegion::default())),
        ("ana_layers", |_| {
            Box::new(OnFaces::new(What::Size(LocalSize {
                layers: Some(LAYERS),
                ..LocalSize::of(1.0)
            })))
        }),
        ("ana_join_faces", |_| {
            Box::new(OnFaces::new(What::Size(LocalSize {
                joined: Some(Join::Together),
                ..LocalSize::of(1.0)
            })))
        }),
        ("ana_swept_layers", |_| {
            Box::new(OnFaces::new(What::Size(LocalSize {
                swept: Some(SweptLayers::default()),
                ..LocalSize::of(1.0)
            })))
        }),
        ("ana_hole_rings", |_| {
            Box::new(OnFaces::new(What::Size(LocalSize {
                rings: Some(HoleRings::default()),
                ..LocalSize::of(1.0)
            })))
        }),
        ("ana_material", |cx| Box::new(AnalysisMaterial::new(cx))),
        ("ana_make_mesh", |cx| mesh_dialog(cx, true)),
        ("ana_quality", |cx| mesh_dialog(cx, false)),
        ("ana_clamp", |_| hold(Restraint::Clamp)),
        ("ana_slider", |_| hold(Restraint::SurfaceSlider)),
        ("ana_displacement", |_| {
            hold(Restraint::Directions {
                axes: SupportAxes::Part,
                values: [Some(0.0), None, None],
            })
        }),
        ("ana_elastic", |_| {
            hold(Restraint::Elastic {
                across: 100.0,
                along: 0.0,
            })
        }),
        ("ana_cut_held", |_| hold(Restraint::AsInStudy)),
        ("ana_carried_mass", |_| described(&CARRIED_MASS)),
        ("ana_free_part", |_| described(&FREE_PART)),
        ("ana_plies_in_body", |_| described(&PLIES_IN_BODY)),
        ("ana_bars_inside", |_| described(&BARS_INSIDE)),
        ("ana_face_coat", |_| described(&FACE_COAT)),
        ("ana_pressure", |_| act(Load::Pressure(0.0))),
        ("ana_pressure_along", |_| described(&PRESSURE_ALONG)),
        ("ana_closed_room", |_| described(&CLOSED_ROOM)),
        ("ana_force", |_| act(Load::DistributedForce(NONE))),
        ("ana_remote", |_| {
            act(Load::Remote {
                force: NONE,
                moment: NONE,
                at: None,
                axes: PointAxes::Part,
                follows: false,
            })
        }),
        ("ana_force_pair", |_| described(&FORCE_PAIR)),
        ("ana_bearing", |_| act(Load::Bearing(NONE))),
        ("ana_liquid", |_| {
            act(Load::Liquid {
                density: 1000.0,
                level: 0.0,
                up: UP,
            })
        }),
        ("ana_acceleration", |_| {
            act(Load::Acceleration([0.0, 0.0, -Load::GRAVITY]))
        }),
        ("ana_rotation", |_| {
            act(Load::Rotation {
                speed: 0.0,
                spin_up: 0.0,
                point: NONE,
                direction: UP,
            })
        }),
        ("ana_temperature", |_| act(Load::Temperature(0.0))),
        ("ana_compute", |_| Box::new(Compute::default())),
        ("ana_results", |_| Box::new(Results::default())),
        ("ana_points", |_| Box::new(Points::default())),
        ("ana_path", |_| Box::new(Along::default())),
        ("ana_case_static", |_| {
            Box::new(StudySetup::new(StudyKind::Static))
        }),
        ("ana_case_frequency", |_| {
            let modes = StudyKind::MODES;
            Box::new(StudySetup::new(StudyKind::Frequency { modes }))
        }),
        ("ana_case_combined", |_| Box::new(CombinedCase::default())),
        ("ana_case_buckling", |_| {
            Box::new(StudySetup::new(StudyKind::Buckling {
                factors: StudyKind::FACTORS,
                turned: false,
            }))
        }),
        ("ana_study_from", |_| Box::new(StudyFrom::default())),
        ("ana_sensor", |_| Box::new(SensorSetup::default())),
        ("ana_report", |_| Box::new(Report::default())),
    ];
    for (id, create) in made {
        r.command(Cmd::new(id).on(ANA).create(create));
    }
    // The session runs it: it opens the dialog of what is selected.
    r.command(Cmd::new("ana_edit").on(ANA));
    r.command(Cmd::new("ana_switch").on(ANA));

    let groups: [(
        &'static str,
        &'static [&'static str],
        &'static [&'static str],
    ); 6] = [
        (
            "tb_ana_model",
            &["ana_part", "ana_material"],
            &["ana_small_detail", "ana_edit", "ana_switch"],
        ),
        (
            "tb_ana_mesh",
            &["ana_mesh", "ana_make_mesh"],
            &[
                "ana_local_size",
                "ana_size_region",
                "ana_layers",
                "ana_hole_rings",
                "ana_join_faces",
                "ana_quality",
                // Beyond the room: in the list of the group.
                "ana_swept_layers",
            ],
        ),
        (
            "tb_ana_cases",
            &["ana_case_static", "ana_case_frequency"],
            &[
                "ana_case_combined",
                "ana_case_buckling",
                "ana_study_from",
                "ana_template_insert",
                "ana_template_save",
                "ana_compare_studies",
            ],
        ),
        (
            "tb_ana_restraints",
            &["ana_clamp", "ana_slider"],
            &[
                "ana_displacement",
                "ana_elastic",
                "ana_cut_held",
                "ana_carried_mass",
                "ana_free_part",
                "fam_made_of",
            ],
        ),
        (
            "tb_ana_loads",
            &["ana_pressure", "ana_force"],
            &[
                "ana_remote",
                "ana_force_pair",
                "fam_uneven_pressures",
                "ana_acceleration",
                "ana_rotation",
                "ana_temperature",
            ],
        ),
        (
            "tb_ana_solution",
            &["ana_compute", "ana_results"],
            &[
                "ana_run_list",
                "ana_computers",
                "ana_points",
                "ana_path",
                "ana_sensor",
                "ana_report",
            ],
        ),
    ];
    for (n, (name, large, small)) in groups.into_iter().enumerate() {
        r.group(Group {
            name,
            place: Place::Ribbon(ANA, TAB),
            order: 10 * (n as u32 + 1),
            large,
            small: &small[..small.len().min(MAX_SMALL)],
        });
        let mut order = 0;
        for id in large.iter().chain(small) {
            // A family stands for its members, which lie side by side.
            let members = match *id {
                "fam_uneven_pressures" => PRESSURES,
                "fam_made_of" => MADE_OF,
                _ => std::slice::from_ref(id),
            };
            for id in members {
                order += 10;
                r.item(name, order, id);
            }
        }
    }
    r.family(
        "tb_ana_loads",
        Family {
            name: "fam_uneven_pressures",
            commands: PRESSURES,
        },
    );
    r.family(
        "tb_ana_restraints",
        Family {
            name: "fam_made_of",
            commands: MADE_OF,
        },
    );
    super::analysis_structure::register(r, TAB);
    super::analysis_detail::register(r);
    super::study_map::register(r);
    super::study_heat::register(r, TAB);
    super::study_fatigue::register(r, TAB);
    super::study_nonlinear::register(r);
    super::study_flow::register(r, TAB);
    super::study_impact::register(r);
    super::study_response::register(r);
    super::study_rotor::register(r, TAB);
    crate::forms::register(r, TAB);
    super::shape_to_part::register(r);
    super::lines::register(r);
    super::sizes_to_part::register(r);
    super::cell_material::register(r);
    super::give_out::register(r);
    super::test_strip::register(r);
    super::join_conductors::register(r);
    super::analysis_checks::register(r, TAB);
    super::run_list::register(r);
    super::wall_limits::register(r);
    super::study_projects::register(r);
    super::computers::register(r);
    r.menu(Menu::File, 17, "new_analysis");
    r.item("tb_no_document", 17, "new_analysis");
    r.help(crate::help::analysis::ENTRIES);
    r.help(crate::help::analysis_standing::ENTRIES);
    r.help(crate::help::study_links::ENTRIES);
    r.strings(TEXT);
    r.strings(STANDING_TEXT);
    r.strings(PLACE_TEXT);
    r.strings(POINT_TEXT);
    r.strings(LINKS_TEXT);
    r.strings(RESULTS_TEXT);
    r.strings(crate::commands::study_slice::TEXT);
    r.strings(INSIDE_TEXT);
}

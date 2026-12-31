// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flow through a Part and Flow around a Part, and what stands at their
//! openings and walls (docs/design/flow-case.md). A part of module
//! `analysis`.

use super::study_flow_air_text as air_text;
use super::study_flow_text::TEXT;
use crate::analysis::{
    Amount, Filled, FlowZone, Load, StreamAround, StudyKind, ThroughFlow, BLADED_DISC, BLOWING,
    GASES_IN, GRAIN_WALL, ICE_HEATER, MOVED_PART, SHINING_WALL, SPRAY_NOZZLE,
};
use crate::command::Command;
use crate::commands::analysis_studies::StudySetup;
use crate::commands::analysis_supports::OnFaces;
use crate::commands::analysis_values::What;
use crate::registry::icon::{Ink::*, Stroke};
use crate::registry::{Cmd, Factory, Group, Place, Registrar};
use crate::workbench::WorkbenchId::Analysis as ANA;

/// A block and the way it goes through the flow.
const MOVED: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.06, 0.14), (0.94, 0.14)]),
    Stroke::Line(Plain, &[(0.06, 0.86), (0.94, 0.86)]),
    Stroke::Closed(
        Plain,
        &[(0.14, 0.32), (0.44, 0.32), (0.44, 0.68), (0.14, 0.68)],
    ),
    Stroke::Arrow(Accent, (0.5, 0.5), (0.9, 0.5)),
];

/// A wall that sends out light.
const SHINING: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.06, 0.84), (0.94, 0.84)]),
    Stroke::Arrow(Accent, (0.5, 0.74), (0.5, 0.2)),
    Stroke::Arrow(Accent, (0.38, 0.74), (0.12, 0.36)),
    Stroke::Arrow(Accent, (0.62, 0.74), (0.88, 0.36)),
];

/// A disc seen from the side with two blades, and the stream it makes.
const DISC: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.36, 0.08), (0.48, 0.08), (0.48, 0.92), (0.36, 0.92)],
    ),
    Stroke::Line(Plain, &[(0.36, 0.42), (0.48, 0.12)]),
    Stroke::Line(Plain, &[(0.36, 0.88), (0.48, 0.58)]),
    Stroke::Arrow(Accent, (0.56, 0.3), (0.92, 0.3)),
    Stroke::Arrow(Accent, (0.56, 0.7), (0.92, 0.7)),
];

/// Grains that hit a wall and come back.
const GRAINS: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.06, 0.8), (0.94, 0.8)]),
    Stroke::Line(Accent, &[(0.12, 0.24), (0.44, 0.74)]),
    Stroke::Arrow(Accent, (0.44, 0.74), (0.84, 0.36)),
    Stroke::Closed(
        Plain,
        &[(0.66, 0.12), (0.76, 0.12), (0.76, 0.22), (0.66, 0.22)],
    ),
];

/// A nozzle and the cone of its drops.
const NOZZLE: &[Stroke] = &[
    Stroke::Closed(
        Plain,
        &[(0.06, 0.36), (0.3, 0.42), (0.3, 0.58), (0.06, 0.64)],
    ),
    Stroke::Arrow(Accent, (0.38, 0.46), (0.9, 0.18)),
    Stroke::Arrow(Accent, (0.38, 0.5), (0.94, 0.5)),
    Stroke::Arrow(Accent, (0.38, 0.54), (0.9, 0.82)),
];

/// A round nose with a wavy wire of heat in it, and the cloud before it.
const HEATER: &[Stroke] = &[
    Stroke::Line(
        Plain,
        &[
            (0.94, 0.16),
            (0.6, 0.2),
            (0.42, 0.36),
            (0.36, 0.5),
            (0.42, 0.64),
            (0.6, 0.8),
            (0.94, 0.84),
        ],
    ),
    Stroke::Line(
        Accent,
        &[
            (0.9, 0.34),
            (0.6, 0.38),
            (0.86, 0.46),
            (0.54, 0.5),
            (0.86, 0.56),
            (0.6, 0.62),
            (0.9, 0.68),
        ],
    ),
    Stroke::Line(Plain, &[(0.06, 0.34), (0.2, 0.34)]),
    Stroke::Line(Plain, &[(0.06, 0.5), (0.2, 0.5)]),
    Stroke::Line(Plain, &[(0.06, 0.66), (0.2, 0.66)]),
];

/// Small drops of one gas among those of another, and the way in.
const GASES: &[Stroke] = &[
    Stroke::Line(Plain, &[(0.1, 0.1), (0.1, 0.34)]),
    Stroke::Line(Plain, &[(0.1, 0.66), (0.1, 0.9)]),
    Stroke::Arrow(Accent, (0.04, 0.5), (0.4, 0.5)),
    Stroke::Closed(
        Accent,
        &[(0.5, 0.26), (0.6, 0.26), (0.6, 0.36), (0.5, 0.36)],
    ),
    Stroke::Closed(Plain, &[(0.72, 0.4), (0.82, 0.4), (0.82, 0.5), (0.72, 0.5)]),
    Stroke::Closed(Plain, &[(0.5, 0.64), (0.6, 0.64), (0.6, 0.74), (0.5, 0.74)]),
    Stroke::Closed(Accent, &[(0.8, 0.7), (0.9, 0.7), (0.9, 0.8), (0.8, 0.8)]),
];

/// What enters, °C.
const ROOM: f64 = 20.0;

fn act(l: Load) -> Box<dyn Command> {
    Box::new(OnFaces::new(What::Load(l)))
}

pub(super) fn register(r: &mut Registrar, tab: &'static str) {
    let made: &[(&'static str, Factory)] = &[
        ("ana_case_flow_through", |_| {
            let kind = StudyKind::FlowThrough(ThroughFlow::USUAL);
            Box::new(StudySetup::new(kind))
        }),
        ("ana_case_flow_around", |_| {
            let kind = StudyKind::FlowAround(StreamAround::USUAL);
            Box::new(StudySetup::new(kind))
        }),
        ("ana_inlet", |_| {
            act(Load::Inlet {
                amount: Amount::Speed(1.0),
                temperature: ROOM,
                share: 0.0,
                stir: None,
                swirl: 0.0,
            })
        }),
        ("ana_open_end", |_| {
            act(Load::OpenEnd {
                pressure: 0.0,
                temperature: ROOM,
                share: 0.0,
                loss: 0.0,
                even: false,
            })
        }),
        ("ana_moving_wall", |_| {
            act(Load::MovingWall {
                slides: [0.0; 3],
                turns: 0.0,
                roughness: 0.0,
                slips: false,
            })
        }),
        ("ana_flow_zone", |_| act(Load::Zone(FlowZone::USUAL))),
        ("ana_blowing_wall", |_| {
            act(Load::Form(Filled::usual(&BLOWING)))
        }),
        ("ana_shining_wall", |_| {
            act(Load::Form(Filled::usual(&SHINING_WALL)))
        }),
        ("ana_gases_in", |_| {
            act(Load::Form(Filled::usual(&GASES_IN)))
        }),
        ("ana_grain_wall", |_| {
            act(Load::Form(Filled::usual(&GRAIN_WALL)))
        }),
        ("ana_spray_nozzle", |_| {
            act(Load::Form(Filled::usual(&SPRAY_NOZZLE)))
        }),
        ("ana_ice_heater", |_| {
            act(Load::Form(Filled::usual(&ICE_HEATER)))
        }),
        ("ana_bladed_disc", |_| {
            act(Load::Form(Filled::usual(&BLADED_DISC)))
        }),
        ("ana_moved_part", |_| {
            act(Load::Form(Filled::usual(&MOVED_PART)))
        }),
    ];
    for (id, create) in made {
        r.command(Cmd::new(id).on(ANA).create(*create));
    }
    for (n, (id, _)) in made.iter().take(2).enumerate() {
        r.item("tb_ana_cases", 121 + n as u32, id);
    }
    let large: &[&str] = &["ana_inlet", "ana_open_end"];
    let small: &[&str] = &[
        "ana_moving_wall",
        "ana_blowing_wall",
        "ana_shining_wall",
        "ana_gases_in",
        "ana_flow_zone",
        "ana_bladed_disc",
    ];
    // Only in the list of the group.
    let listed: &[&str] = &[
        "ana_moved_part",
        "ana_grain_wall",
        "ana_spray_nozzle",
        "ana_ice_heater",
    ];
    r.group(Group {
        name: "tb_ana_flow",
        place: Place::Ribbon(ANA, tab),
        order: 56,
        large,
        small,
    });
    for (i, id) in large.iter().chain(small).chain(listed).enumerate() {
        r.item("tb_ana_flow", 10 * (i as u32 + 1), id);
    }
    r.help(crate::help::study_flow::ENTRIES);
    r.help(crate::help::study_flow_air::ENTRIES);
    r.strings(TEXT);
    r.strings(super::study_flow_sprays_text::TEXT);
    r.strings(super::study_flow_ice_text::TEXT);
    r.strings(air_text::TEXT);
    r.icons(&[
        ("ana_bladed_disc", DISC),
        ("ana_moved_part", MOVED),
        ("ana_grain_wall", GRAINS),
        ("ana_spray_nozzle", NOZZLE),
        ("ana_ice_heater", HEATER),
        ("ana_gases_in", GASES),
        ("ana_shining_wall", SHINING),
    ]);
}

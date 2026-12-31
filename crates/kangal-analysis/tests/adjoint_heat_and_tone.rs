// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the adjoint says of the temperature, the warm static case and the
//! frequency of a bar, through its solid and its mesh, against closed forms
//! (docs/design/adjoint.md, "Proof").

#[path = "../../kangal-volmesh/tests/common/mod.rs"]
mod common;

use common::*;
use glam::DVec3;
use kangal_analysis::adjoint::{follow, follow_frequency, follow_heat, Followed, HeatedBy, Warmth};
use kangal_analysis::heat::{
    FaceAction, HeatCondition, HeatMaterial, HeatPart, HeatStructure, ZERO_CELSIUS,
};
use kangal_analysis::structure::BodyFace;
use kangal_analysis::*;
use kangal_field::Sensitivity;
use kangal_geom::brep::Solid;

const STEEL: Material = Material {
    young: 210_000.0,
    poisson: 0.3,
};
const EXPANSION: f64 = 1.2e-5;
/// mW/(mm·K).
const CONDUCTS: f64 = 50.0;
/// Length, width, height.
const BAR: [f64; 3] = [60.0, 8.0, 6.0];
/// Through the end, mW, and the temperature of the root, °C.
const HEAT: f64 = 24_000.0;
const ROOT: f64 = 20.0;

fn watched<T>(run: impl FnOnce(&mut Watch) -> T) -> T {
    run(&mut Watch {
        stage: &mut |_| true,
        stopped: || false,
    })
}

fn face(solid: &Solid, at: [f64; 3], out: [f64; 3]) -> usize {
    plane_face(solid, at, out)
}

fn root(solid: &Solid) -> usize {
    face(solid, [0.0; 3], [-1.0, 0.0, 0.0])
}

fn end(solid: &Solid) -> usize {
    face(solid, [BAR[0], 0.0, 0.0], [1.0, 0.0, 0.0])
}

/// The change when a face goes outward by 1 mm.
fn outward(s: &Sensitivity, face: usize) -> f64 {
    s.change(|i| f64::from(u8::from(s.pieces[i].face == face as u32)))
}

/// Held at a temperature at the root, heated at the end.
fn heated(solid: &Solid) -> HeatStructure<'_> {
    let on = |name: &str, face, action| HeatCondition {
        name: name.into(),
        faces: vec![BodyFace { body: 0, face }],
        action,
    };
    HeatStructure {
        bodies: vec![HeatPart {
            name: "Bar".into(),
            solid,
            material: HeatMaterial::new(CONDUCTS),
        }],
        conditions: vec![
            on(
                "Root",
                root(solid),
                FaceAction::Temperature((ROOT + ZERO_CELSIUS).into()),
            ),
            on("End", end(solid), FaceAction::Flow(HEAT.into())),
        ],
        ..HeatStructure::default()
    }
}

fn near(a: f64, b: f64, part: f64) {
    assert!((a - b).abs() <= part * b.abs(), "{a} is not {b}");
}

#[test]
fn the_end_of_a_heated_bar_follows_length_and_height() {
    let [length, width, height] = BAR;
    let solid = block(length, width, height);
    let structure = heated(&solid);
    let top = face(&solid, [0.0, 0.0, height], [0.0, 0.0, 1.0]);
    let rise = HEAT * length / (CONDUCTS * width * height);
    for what in [
        Warmth::At(Some(DVec3::new(length, 0.0, 0.0))),
        Warmth::At(None),
        Warmth::Highest,
    ] {
        let s = watched(|w| {
            let meshed = mesh(&solid, &MeshSpec::of_size(3.0), w)?;
            follow_heat(&meshed, &structure, what, w)
        })
        .unwrap();
        near(s.value, ROOT + rise, 1e-6);
        near(outward(&s, end(&solid)), rise / length, 1e-2);
        near(outward(&s, top), -rise / height, 1e-2);
        assert_eq!(s.remarks.len(), 1);
    }
    let given = watched(|w| {
        let meshed = mesh(&solid, &MeshSpec::of_size(3.0), w)?;
        follow_heat(&meshed, &structure, Warmth::At(Some(DVec3::ZERO)), w)
    });
    assert!(matches!(given, Err(AnalysisError::Condition(_))));
}

/// Warmer by `g` for each mm, the bar moves by `α g (x² - y² - z²) / 2` along
/// itself: its sections bulge. The root is held flat, so all of it goes on by
/// the mean of the bulge there, `α g (w² + h²) / 6`, and that is what the edge
/// at y = z = 0 grows beyond the mean of the temperatures.
#[test]
fn the_growth_of_a_heated_bar_follows_its_temperatures() {
    let [length, width, height] = BAR;
    let solid = block(length, width, height);
    let structure = heated(&solid);
    let slides = [
        root(&solid),
        face(&solid, [0.0; 3], [0.0, -1.0, 0.0]),
        face(&solid, [0.0; 3], [0.0, 0.0, -1.0]),
    ];
    let case = StaticCase {
        solid: &solid,
        material: STEEL,
        mesh: MeshSpec::of_size(3.0),
        restraints: slides
            .map(|f| Restraint {
                hold: Hold::Slide,
                faces: vec![f],
                narrow: Vec::new(),
            })
            .into(),
        loads: Vec::new(),
    };
    let strain = |t: f64| Ok((t - ROOT - ZERO_CELSIUS) * EXPANSION);
    let heat = HeatedBy {
        structure: &structure,
        strain: &strain,
    };
    let what = Followed::Displacement(Some(DVec3::new(length, 0.0, 0.0)));
    let s = watched(|w| {
        let meshed = mesh(&solid, &case.mesh, w)?;
        follow(&meshed, &case, Some(heat), what, w)
    })
    .unwrap();
    let bend = EXPANSION * HEAT / (CONDUCTS * width * height);
    let growth = bend * (0.5 * length * length + (width * width + height * height) / 6.0);
    near(s.value, growth, 1e-6);
    near(outward(&s, end(&solid)), bend * length, 2e-2);
    let top = face(&solid, [0.0, 0.0, height], [0.0, 0.0, 1.0]);
    near(
        outward(&s, top),
        bend * height / 3.0 - growth / height,
        2e-2,
    );
}

fn tone(width: f64) -> (Sensitivity, [f64; 2]) {
    let [length, _, height] = BAR;
    let solid = block(length, width, height);
    let case = FrequencyCase {
        solid: &solid,
        material: STEEL,
        density: 7850.0,
        mesh: MeshSpec::of_size(3.0),
        restraints: vec![Restraint {
            hold: Hold::Clamp,
            faces: vec![root(&solid)],
            narrow: Vec::new(),
        }],
        modes: 1,
    };
    let s = watched(|w| {
        let meshed = mesh(&solid, &case.mesh, w)?;
        follow_frequency(&meshed, &case, 1, w)
    })
    .unwrap();
    let top = face(&solid, [0.0, 0.0, height], [0.0, 0.0, 1.0]);
    let by = [top, end(&solid)].map(|f| outward(&s, f));
    (s, by)
}

#[test]
fn a_frequency_follows_beam_theory() {
    let [length, _, height] = BAR;
    let (s, [higher, longer]) = tone(12.0);
    // The lowest mode bends the thin way.
    near(higher, s.value / height, 0.05);
    near(longer, -2.0 * s.value / length, 0.05);
    // Two modes at once: half of what one of them has alone.
    let (s, [higher, _]) = tone(height);
    near(higher, 0.5 * s.value / height, 0.05);
    assert!(s.remarks[0].contains("mean"), "{:?}", s.remarks);
}

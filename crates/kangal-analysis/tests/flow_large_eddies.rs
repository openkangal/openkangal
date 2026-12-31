// SPDX-License-Identifier: AGPL-3.0-or-later
//! Large eddies followed in a case on a solid (docs/design/flow-large-eddies.md): that it goes
//! from end to end, and what it says. The numbers are held in `kangal-flow`.

use glam::DVec3;
use kangal_analysis::flow::{
    compute_flow, Cells, End, FlowCase, FlowOutcome, FlowTime, Fluid, FluidPlace, Followed, Matter,
    Passes, Runs, Stirred, Turbulence, Warmth,
};
use kangal_analysis::structure::BodyFace;
use kangal_analysis::{AnalysisError, Watch};
use kangal_geom::brep::Solid;
use kangal_geom::geom::Frame;
use kangal_geom::primitive::make_box;

fn computed(case: &FlowCase) -> Result<FlowOutcome, AnalysisError> {
    let mut watch = Watch {
        stage: &mut |_| true,
        stopped: || false,
    };
    compute_flow(case, &mut watch)
}

/// The end of `solid` that looks along `look`.
fn end(solid: &Solid, look: DVec3, passes: Passes) -> End {
    let along = |f: &usize| {
        let plane = solid.faces[*f].plane();
        plane.is_some_and(|p| p.x.cross(p.y).normalize().dot(look) > 0.999)
    };
    let face = (0..solid.faces.len()).find(along).unwrap();
    End {
        faces: vec![BodyFace { body: 0, face }],
        passes,
        temperature: 20.0,
        share: 0.0,
        gases: [0.0; 3],
        more: Default::default(),
    }
}

/// Air at 5 m/s in a duct of 20 by 20 mm.
fn duct(solid: &Solid) -> FlowCase<'_> {
    let mut runs = Runs::default();
    runs.eddies.by = Turbulence::Followed(Followed::USUAL);
    FlowCase {
        bodies: vec![solid],
        fluid: Fluid::AIR,
        matter: Matter::default(),
        gas: None,
        fire: None,
        place: FluidPlace::Body,
        ends: vec![
            end(solid, -DVec3::X, Passes::Speed(5.0)),
            end(solid, DVec3::X, Passes::Open(0.0)),
        ],
        walls: Vec::new(),
        turbulence: Stirred::Always,
        warmth: Warmth::None,
        cells: Cells {
            size: Some(2.0),
            ..Cells::default()
        },
        rounds: 300,
        runs,
        zones: Vec::new(),
        time: Some(FlowTime {
            runs: 2e-3,
            steps: 40,
            kept: 4,
            ..FlowTime::USUAL
        }),
        carried: None,
        air: Default::default(),
        grains: None,
        ice: None,
    }
}

#[test]
fn a_duct_is_followed_from_end_to_end() {
    let frame = Frame::new(DVec3::ZERO, DVec3::Z, DVec3::X).unwrap();
    let solid = make_box(&frame, 60.0, 20.0, 20.0).unwrap();
    let mut c = duct(&solid);
    let out = computed(&c).unwrap();
    let told = |what: &str| out.notes.iter().any(|n| n.contains(what));
    assert!(told("The large eddies were followed in time"));
    // Cells of 2 mm are far too large here, and it says so.
    assert!(told("cells in a large one"), "{:?}", out.notes);
    assert!(told("of the energy of the eddies was followed"));
    let enters = out.ends[0].volume;
    assert!((out.ends[1].volume / enters + 1.0).abs() < 1e-3);
    assert_eq!(out.course.unwrap().points.len(), 40);

    // From rest nothing tells the size of what enters, unless it is typed.
    c.time = c.time.map(|t| FlowTime {
        from_rest: true,
        steps: 4,
        ..t
    });
    let why = computed(&c).unwrap_err().to_string();
    assert!(why.contains("type it"), "{why}");
    c.runs.eddies.by = Turbulence::Followed(Followed {
        enters: Some(3e-3),
        ..Followed::USUAL
    });
    computed(&c).unwrap();
    c.time = None;
    let why = computed(&c).unwrap_err().to_string();
    assert!(why.contains("over time"), "{why}");
}

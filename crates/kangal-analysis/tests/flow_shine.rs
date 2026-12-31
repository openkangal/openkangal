// SPDX-License-Identifier: AGPL-3.0-or-later
//! Walls that shine beside a flow, on solids (docs/design/flow-shine.md).

use glam::DVec3;
use kangal_analysis::flow::{
    AtWall, Cells, Does, FlowCase, FlowRoom, Fluid, FluidPlace, Heating, Matter, Runs, Shines,
    Stirred, Stream, SunOn, Warmth,
};
use kangal_analysis::structure::BodyFace;
use kangal_analysis::{AnalysisError, Watch};
use kangal_flow::Flow;
use kangal_geom::boolean::{subtract, BooleanResult};
use kangal_geom::brep::Solid;
use kangal_geom::geom::Frame;
use kangal_geom::primitive::{make_box, make_cylinder};
use kangal_geom::surface::Surface;

fn case(solid: &Solid, place: FluidPlace, shines: Shines) -> FlowCase<'_> {
    FlowCase {
        bodies: vec![solid],
        fluid: Fluid::AIR,
        matter: Matter::default(),
        gas: None,
        fire: None,
        place,
        ends: Vec::new(),
        walls: Vec::new(),
        turbulence: Stirred::Told,
        warmth: Warmth::Carried(Heating {
            shines: Some(shines),
            ..Heating::default()
        }),
        cells: Cells::default(),
        rounds: 1500,
        runs: Runs::default(),
        zones: Vec::new(),
        time: None,
        carried: None,
        air: Default::default(),
        grains: None,
        ice: None,
    }
}

fn computed(case: &FlowCase) -> Result<Flow, AnalysisError> {
    let mut watch = Watch {
        stage: &mut |_| true,
        stopped: || false,
    };
    let room = FlowRoom::new(case, &mut watch)?;
    let flow = room.solve(None, None, &mut watch)?;
    println!("{} cells, {:?}", flow.velocity.len(), flow.shone);
    Ok(flow)
}

/// Air at rest between two long tubes of 50 and 100 mm, 400 and 300 K, 0.8 and 0.5: each square
/// metre of the inner one gives `s (T1⁴ - T2⁴) / (1/e1 + r1/r2 (1/e2 - 1))`, 567.04 W. The ends
/// are planes of symmetry, so a short piece stands for all of it.
#[test]
fn a_tube_shines_at_the_one_around_it() {
    let frame = Frame::new(DVec3::ZERO, DVec3::Z, DVec3::X).unwrap();
    let whole = make_cylinder(&frame, 100.0, 40.0).unwrap();
    let below = Frame::new(-DVec3::Z, DVec3::Z, DVec3::X).unwrap();
    let hole = make_cylinder(&below, 50.0, 42.0).unwrap();
    let ring = match subtract(&whole, &hole).unwrap() {
        BooleanResult::Solid { solid, .. } => solid,
        BooleanResult::Empty => panic!("nothing is left"),
    };
    let on = |is: &dyn Fn(&Surface) -> bool| -> Vec<BodyFace> {
        let faces = (0..ring.faces.len()).filter(|f| is(&ring.faces[*f].surface));
        faces.map(|face| BodyFace { body: 0, face }).collect()
    };
    let round =
        |r: f64| on(&move |s| matches!(s, Surface::Cylinder(c) if (c.radius - r).abs() < 1e-6));
    let mut c = case(&ring, FluidPlace::Body, Shines::USUAL);
    c.cells.size = Some(5.0);
    let wall = |faces: &[BodyFace], does| AtWall {
        faces: faces.to_vec(),
        does,
    };
    let (inner, outer) = (round(50.0), round(100.0));
    let ends = on(&|s| !matches!(s, Surface::Cylinder(_)));
    let shines = |gives| Does::Shines { gives, takes: None };
    c.walls = vec![
        wall(&inner, Does::Temperature(400.0 - 273.15)),
        wall(&outer, Does::Temperature(300.0 - 273.15)),
        wall(&inner, shines(0.8)),
        wall(&outer, shines(0.5)),
        wall(&ends, Does::Slips),
    ];
    let f = computed(&c).unwrap();
    let (mut heat, mut area) = (0.0, 0.0);
    for w in &f.walls {
        // Not the ends: they reach to half way between the tubes and take up nothing.
        let is_round = w.area.z.abs() < 0.5 * w.area.length();
        if is_round && w.centre.truncate().length() < 0.075 {
            heat -= w.shine * w.area.length();
            area += w.area.length();
        }
    }
    assert!((heat / area / 567.04 - 1.0).abs() < 0.02, "{}", heat / area);
    assert!(f.shone.unwrap().off < 1e-3);
}

/// The sun at a slant on a flat block: it takes up its share of what stands in its way.
#[test]
fn a_block_takes_up_the_sun_it_stands_in() {
    let frame = Frame::new(DVec3::ZERO, DVec3::Z, DVec3::X).unwrap();
    let block = make_box(&frame, 100.0, 100.0, 10.0).unwrap();
    let around = FluidPlace::Around(Stream {
        velocity: DVec3::X * 0.2,
        temperature: 20.0,
        ground: None,
        mirror: None,
    });
    let sun = SunOn {
        towards: DVec3::new(0.6, 0.0, 0.8),
        up: DVec3::Z,
        beam: 800.0,
        sky: 0.0,
        ground: 0.0,
        taken: 0.9,
    };
    let shines = Shines {
        sun: Some(sun),
        ..Shines::USUAL
    };
    let mut c = case(&block, around, shines);
    c.rounds = 60;
    let f = computed(&c).unwrap();
    // The top and one side, m².
    let stands = 0.8 * 0.01 + 0.6 * 0.001;
    let takes = 0.9 * 800.0 * stands;
    let shone = f.shone.unwrap();
    assert!((shone.sun / takes - 1.0).abs() < 0.03, "{shone:?} {takes}");
    // Smoke hides the sun, and a wall says something only where walls shine.
    let smoky = Shines {
        swallows: 10.0,
        ..shines
    };
    let why = computed(&case(&block, around, smoky)).unwrap_err();
    assert!(why.to_string().contains("clear air"), "{why}");
    c.warmth = Warmth::Carried(Heating::default());
    c.walls = vec![AtWall {
        faces: vec![BodyFace { body: 0, face: 0 }],
        does: Does::Shines {
            gives: 0.1,
            takes: None,
        },
    }];
    let why = computed(&c).unwrap_err().to_string();
    assert!(why.contains("Shining Wall"), "{why}");
}

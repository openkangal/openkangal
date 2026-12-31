// SPDX-License-Identifier: AGPL-3.0-or-later
//! Flow and bodies that bend in it (docs/design/flow-structure.md).

use glam::DVec3;
use kangal_analysis::flow::{
    compute_flow, Cells, End, FlowCase, Fluid, FluidPlace, Matter, Passes, Runs, Stirred, Stream,
    Warmth,
};
use kangal_analysis::flow_structure::{steady, Bent, FlowStructure};
use kangal_analysis::structure::{mesh_structure, Body, BodyFace, Restraint, Structure};
use kangal_analysis::{Hold, Material, MeshSpec, Meshed, Watch};
use kangal_geom::boolean::{subtract, BooleanResult};
use kangal_geom::brep::Solid;
use kangal_geom::geom::Frame;
use kangal_geom::primitive::make_box;

const OIL: Fluid = Fluid {
    density: 870.0,
    viscosity: 0.05,
    ..Fluid::WATER
};
const POISSON: f64 = 0.3;

fn block(low: [f64; 3], high: [f64; 3]) -> Solid {
    let (low, high) = (DVec3::from(low), DVec3::from(high));
    let size = high - low;
    let frame = Frame::new(low, DVec3::Z, DVec3::X).unwrap();
    make_box(&frame, size.x, size.y, size.z).unwrap()
}

/// The flat face through `at` that looks along `look`.
fn flat(s: &Solid, at: [f64; 3], look: DVec3) -> BodyFace {
    let own = |f: &usize| {
        s.faces[*f].plane().is_some_and(|p| {
            p.x.cross(p.y).normalize().dot(look) > 0.999
                && (DVec3::from(at) - p.origin).dot(look).abs() < 1e-6
        })
    };
    let face = (0..s.faces.len()).find(own).unwrap();
    BodyFace { body: 0, face }
}

fn flow<'a>(solid: &'a Solid, place: FluidPlace, ends: Vec<End>, cell: f64) -> FlowCase<'a> {
    FlowCase {
        bodies: vec![solid],
        fluid: OIL,
        matter: Matter::default(),
        gas: None,
        fire: None,
        place,
        ends,
        walls: Vec::new(),
        turbulence: Stirred::Never,
        warmth: Warmth::None,
        cells: Cells {
            size: Some(cell),
            at_walls: 0,
            ..Cells::default()
        },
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

fn structure(solid: &Solid, young: f64, size: f64, held: Vec<BodyFace>) -> Structure<'_> {
    Structure {
        bodies: vec![Body {
            name: "Wall".into(),
            solid,
            material: Material {
                young,
                poisson: POISSON,
            },
            by_place: None,
            density: Some(1200.0),
            expansion: None,
            mesh: MeshSpec::of_size(size),
        }],
        restraints: vec![Restraint {
            hold: Hold::Clamp,
            faces: held,
            narrow: Vec::new(),
        }],
        ..Structure::default()
    }
}

fn bent(flow: FlowCase, s: &Structure) -> Bent {
    let mut watch = Watch {
        stage: &mut |_| true,
        stopped: || false,
    };
    let made = mesh_structure(s, &mut watch).unwrap();
    let case = FlowStructure {
        flow,
        structure: s,
        meshed: made.iter().collect::<Vec<&Meshed>>(),
        loads: Vec::new(),
        rounds: 20,
    };
    let b = steady(&case, &mut watch).unwrap_or_else(|e| panic!("{e}"));
    println!("{:#?}", b.rounds);
    println!("{:?} against {:?}", b.bends, b.stiff);
    println!("{:?}, {:?}", b.pushed, b.turned);
    assert!(b.settled);
    let [pushed, arrived] = b.pushed;
    assert!((pushed - arrived).length() < 1e-9 * pushed.length());
    b
}

/// Of the passage, mm.
const LONG: f64 = 40.0;
const WIDE: f64 = 10.0;
const HIGH: f64 = 2.0;
const THIN: f64 = 0.4;
/// m/s.
const SPEED: f64 = 0.5;

/// A flat passage along x under a thin wall.
fn passage() -> Solid {
    let outside = block([0.0, -3.0, -2.0], [LONG, WIDE + 3.0, HIGH + THIN]);
    let inside = block([-1.0, 0.0, 0.0], [LONG + 1.0, WIDE, HIGH]);
    match subtract(&outside, &inside).unwrap() {
        BooleanResult::Solid { solid, .. } => solid,
        BooleanResult::Empty => panic!("nothing is left"),
    }
}

fn through(solid: &Solid, young: f64, cell: f64) -> Bent {
    let end = |at: f64, look: DVec3, passes: Passes| End {
        faces: vec![flat(solid, [at, 0.0, 0.0], look)],
        passes,
        temperature: 20.0,
        share: 0.0,
        gases: [0.0; 3],
        more: Default::default(),
    };
    let volume = SPEED * WIDE * HIGH * 1e-6;
    let ends = vec![
        end(0.0, -DVec3::X, Passes::Volume(volume)),
        end(LONG, DVec3::X, Passes::Open(0.0)),
    ];
    let held = vec![
        flat(solid, [0.0, 0.0, -2.0], -DVec3::Z),
        flat(solid, [0.0, -3.0, 0.0], -DVec3::Y),
        flat(solid, [0.0, WIDE + 3.0, 0.0], DVec3::Y),
    ];
    let s = structure(solid, young, 1.0, held);
    bent(flow(solid, FluidPlace::Inside, ends, cell), &s)
}

/// The pressure at the inlet, Pa, by the theory of thin films for a strip that bends by
/// `soft` mm at its middle for each Pa, as a wall held at both sides does.
fn film(soft: f64) -> f64 {
    const PARTS: usize = 400;
    let volume = SPEED * WIDE * HIGH * 1e-6;
    let mut p = 0.0;
    let step = 1e-3 * LONG / PARTS as f64;
    for _ in 0..PARTS {
        let slope = |p: f64| {
            // The third power of the height, over the width, m⁴.
            let of = |i: usize| {
                let s = (i as f64 + 0.5) / 200.0;
                let high = HIGH + soft * p * 16.0 * (s * (1.0 - s)).powi(2);
                (1e-3 * high).powi(3) * 1e-3 * WIDE / 200.0
            };
            let whole: f64 = (0..200).map(of).sum();
            // The side walls hold it back.
            12.0 * OIL.viscosity * volume / (whole * (1.0 - 0.63 * HIGH / WIDE))
        };
        let half = p + 0.5 * step * slope(p);
        p += step * slope(half);
    }
    p
}

/// A thin wall over a flat passage bulges where the pressure is, and the wider passage
/// takes less pressure.
#[test]
#[ignore = "long: several steady flows of 50 000 cells"]
fn a_thin_wall_over_a_passage() {
    let solid = passage();
    // Mm at the middle for each Pa, of a strip held at both sides.
    let young = 80.0;
    let stiff = young * THIN.powi(3) / (12.0 * (1.0 - POISSON * POISSON));
    let soft = 1e-6 * WIDE.powi(4) / (384.0 * stiff);
    let b = through(&solid, young, 0.25);
    let (before, after) = (film(0.0), film(soft));
    println!("by hand {before} and {after} Pa, {} mm", soft * after);
    let loss =
        |e: &kangal_analysis::flow_structure::Against| e.ends[0].pressure - e.ends[1].pressure;
    let near = |what: &str, got: f64, want: f64, within: f64| {
        println!("{what}: {got} for {want}");
        assert!((got / want - 1.0).abs() < within, "{what}: {got} {want}");
    };
    near("loss, stiff", loss(&b.stiff), before, 0.06);
    let part = loss(&b.bends) / loss(&b.stiff);
    near("what is left of it", part, after / before, 0.03);
    let highest = b.structure.field.max_displacement.value;
    near("displacement", highest, soft * after, 0.12);
    assert!(b.one_way > 1.05 * highest);
}

/// Of steel it is the plain flow.
#[test]
fn a_stiff_wall_changes_nothing() {
    let solid = passage();
    let b = through(&solid, 210_000.0, 0.5);
    let part = b.bends.ends[0].pressure / b.stiff.ends[0].pressure;
    assert!((part - 1.0).abs() < 1e-3, "{part}");
    assert!(b.rounds.len() <= 2);
}

/// A leaf that stands in a stream gives way, and is pushed less.
#[test]
fn a_leaf_in_a_stream() {
    let solid = block([0.0, 0.0, 0.0], [1.0, 6.0, 10.0]);
    let stream = Stream {
        velocity: DVec3::X * 0.5,
        temperature: 20.0,
        ground: Some(kangal_analysis::flow::Ground {
            side: 4,
            moves: false,
        }),
        mirror: None,
    };
    let foot = vec![flat(&solid, [0.0; 3], -DVec3::Z)];
    let case = flow(&solid, FluidPlace::Around(stream), Vec::new(), 0.8);
    let plain = {
        let mut watch = Watch {
            stage: &mut |_| true,
            stopped: || false,
        };
        compute_flow(&case, &mut watch).unwrap()
    };
    let s = structure(&solid, 2.0, 0.7, foot);
    let b = bent(case, &s);
    // The first flow is that of the plain study.
    let off = (b.stiff.force - plain.force).length() / plain.force.length();
    assert!(off < 5e-3, "{off}");
    let tip = b.structure.field.max_displacement.value;
    // Bent as a beam under an even push: F L³ / (8 E I); the push is stronger at the tip,
    // the foot is short.
    let hand = b.bends.force.x * 1000.0 / (8.0 * 2.0 * 6.0 / 12.0);
    println!("{tip} for {hand}");
    assert!(tip > 0.9 * hand && tip < 1.5 * hand);
    assert!(tip > 0.3, "{tip}");
}

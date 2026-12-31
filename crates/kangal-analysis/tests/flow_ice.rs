// SPDX-License-Identifier: AGPL-3.0-or-later
//! Ice on a rod across a stream with a cloud (docs/design/flow-ice.md), the whole way from the
//! solid to numbers.

use glam::DVec3;
use kangal_analysis::flow::{
    compute_flow, Cells, Eddies, FlowCase, FlowOutcome, Fluid, FluidPlace, Grown, Heating,
    IceFound, IceHeater, Icing, Matter, Runs, Stirred, Stream, Warms, Warmth,
};
use kangal_analysis::structure::BodyFace;
use kangal_analysis::{AnalysisError, Watch};
use kangal_geom::brep::Solid;
use kangal_geom::geom::Frame;
use kangal_geom::primitive::make_cylinder;
use kangal_ice::{Air, Nose};

const RADIUS: f64 = 10.0;
const LONG: f64 = 60.0;
const SPEED: f64 = 20.0;
const SIZE: f64 = 40.0;
const NORMAL: f64 = 101_325.0;

fn rod() -> Solid {
    let frame = Frame::new(DVec3::ZERO, DVec3::Z, DVec3::X).unwrap();
    make_cylinder(&frame, RADIUS, LONG).unwrap()
}

/// 0.5 g/m³ of drops of 40 µm for a minute, in air of `t` °C.
fn case(body: &Solid, t: f64) -> FlowCase<'_> {
    let air = Air::at(t, NORMAL);
    FlowCase {
        bodies: vec![body],
        fluid: Fluid {
            density: air.density,
            viscosity: air.viscosity,
            conductivity: air.conductivity,
            heat_capacity: 1005.0,
            expansion: 0.0,
        },
        matter: Matter::default(),
        gas: None,
        fire: None,
        place: FluidPlace::Around(Stream {
            velocity: DVec3::X * SPEED,
            temperature: t,
            ground: None,
            mirror: None,
        }),
        ends: Vec::new(),
        walls: Vec::new(),
        turbulence: Stirred::Told,
        warmth: Warmth::Carried(Heating::default()),
        cells: Cells::default(),
        rounds: 400,
        runs: Runs {
            eddies: Eddies::default(),
            ..Runs::default()
        },
        zones: Vec::new(),
        time: None,
        carried: None,
        air: Default::default(),
        grains: None,
        ice: Some(Icing {
            diameter: SIZE,
            evenness: None,
            water: 0.5e-3,
            moist: 1.0,
            time: 60.0,
            shots: 1,
            pressure: NORMAL,
            nose: Some(2.0 * RADIUS),
            body_at: None,
            heaters: Vec::new(),
            grown: Grown::default(),
        }),
    }
}

fn computed(case: &FlowCase) -> Result<FlowOutcome, AnalysisError> {
    let mut watch = Watch {
        stage: &mut |_| true,
        stopped: || false,
    };
    compute_flow(case, &mut watch)
}

fn balanced(i: &IceFound) {
    let told = i.ice + i.dries + i.gathers + i.circles;
    assert!((told / i.lands - 1.0).abs() < 1e-9, "{i:?}");
}

/// In cold air all freezes where it strikes: the ice is the catch, and the front line catches as
/// the formula for a round nose says, which lies up to 12 % below followed drops.
#[test]
fn white_ice_is_what_strikes() {
    let body = rod();
    let out = computed(&case(&body, -20.0)).unwrap();
    let i = out.ice.as_ref().unwrap();
    println!("{} {} {} mm", i.share, i.largest_share, i.thickest);
    balanced(i);
    assert!(i.dries < 0.1 * i.lands && i.gathers == 0.0, "{i:?}");
    let nose = Nose {
        diameter: 2e-3 * RADIUS,
        speed: SPEED,
    };
    let formula = nose.catches(1e-6 * SIZE, &Air::at(-20.0, NORMAL));
    let off = i.largest_share / formula;
    assert!((0.92..1.2).contains(&off), "{} {formula}", i.largest_share);
    assert!(i.share > 0.6 * formula && i.share < i.largest_share);
    // A little less than as a sheet, on a rod that thick.
    let sheet = i.largest_share * 0.5e-3 * SPEED * 60.0 / 880.0 * 1e3;
    assert!(i.thickest < sheet && i.thickest > 0.85 * sheet, "{sheet}");
    assert!(i.at.x < -0.8 * RADIUS, "{}", i.at);
    assert_eq!(i.ice_on.len(), out.skins.nodes.len());
    let told = |what: &str| out.notes.iter().any(|n| n.contains(what));
    // Slivers of cut cells once had shares of 44.
    assert!(!told("Warning"), "{:?}", out.notes);
    assert!(told("White ice") && told("Not computed: horns") && !told("Clear ice"));
}

/// Two shots leave about the ice of one, the mass that struck whole in both.
#[test]
fn shots_keep_the_water() {
    let body = rod();
    let mut c = case(&body, -20.0);
    c.ice.as_mut().unwrap().time = 300.0;
    let one = computed(&c).unwrap().ice.unwrap();
    c.ice.as_mut().unwrap().shots = 2;
    let two = computed(&c).unwrap().ice.unwrap();
    println!("{} {} kg", one.ice, two.ice);
    balanced(&two);
    assert!((two.ice / one.ice - 1.0).abs() < 0.1);
    assert!(one.force_on_ice.is_none() && two.force_on_ice.is_some());
}

/// A heated front stays free of ice; its water freezes or dries behind it, or leaves its edge.
#[test]
fn a_heated_rod_carries_no_ice() {
    let body = rod();
    let round = body.faces.iter().position(|f| f.plane().is_none()).unwrap();
    let mut c = case(&body, -10.0);
    let bare = computed(&c).unwrap().ice.unwrap();
    assert!(bare.heat.is_none() && bare.ice > 0.0);
    c.ice.as_mut().unwrap().heaters = vec![IceHeater {
        faces: vec![BodyFace {
            body: 0,
            face: round,
        }],
        gives: Warms::Keeps(2.0),
    }];
    let warm = computed(&c).unwrap().ice.unwrap();
    println!("{warm:?}");
    balanced(&warm);
    assert!(warm.heat.unwrap() > 0.0 && warm.coldest_heated == Some(2.0));
    assert!(warm.ice < 0.2 * bare.ice, "{} {}", warm.ice, bare.ice);
    assert!((warm.lands / bare.lands - 1.0).abs() < 1e-9);
}

#[test]
fn what_brings_no_ice_is_refused() {
    let body = rod();
    let why = |c: &FlowCase| computed(c).unwrap_err().to_string();
    let warm = case(&body, 5.0);
    assert!(why(&warm).contains("between -50 and 0"));
    let mut c = case(&body, -10.0);
    c.warmth = Warmth::None;
    assert!(why(&c).contains("carry heat"));
    let mut c = case(&body, -10.0);
    c.place = FluidPlace::Inside;
    assert!(why(&c).contains("in a stream"));
}

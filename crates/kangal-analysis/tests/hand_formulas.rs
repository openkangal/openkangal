// SPDX-License-Identifier: AGPL-3.0-or-later
//! The formulas of a hand calculation against computed parts that meet what
//! they assume (docs/design/hand-calculation.md, "Checks"). How far apart
//! both may be is what the formula itself calls usual.

#[path = "../../kangal-volmesh/tests/common/mod.rs"]
mod common;

use common::*;
use glam::DVec3;
use kangal_analysis::*;
use kangal_geom::brep::Solid;
use kangal_geom::geom::Frame;
use kangal_geom::primitive::{make_box, make_cylinder};
use kangal_handcalc::formula;
use std::f64::consts::TAU;

const STEEL: Material = Material {
    young: 210_000.0,
    poisson: 0.3,
};
const DENSITY: f64 = 7850.0;

/// A formula with the inputs of a case, the others as usual.
struct ByHand {
    out: Vec<f64>,
    usual: f64,
}

fn by_hand(id: &str, given: &[(&str, f64)]) -> ByHand {
    let f = formula(id).expect(id);
    let mut values = f.usual();
    for (input, v) in given {
        let at = f.inputs.iter().position(|i| i.id == *input);
        values[at.unwrap_or_else(|| panic!("{id} has no {input}"))] = *v;
    }
    assert!(f.doubts(&values).is_empty(), "{:?}", f.doubts(&values));
    ByHand {
        out: f.solve(&values).expect("a usable case"),
        usual: f.usual_difference / 100.0,
    }
}

impl ByHand {
    #[track_caller]
    fn agrees(&self, output: usize, computed: f64) {
        let hand = self.out[output];
        let off = (computed - hand) / hand;
        println!(
            "computed {computed:.5}, by hand {hand:.5}: {:.2} %",
            off * 100.0
        );
        assert!(off.abs() < self.usual, "{computed}, by hand {hand}");
    }
}

fn watch(stage: &mut dyn FnMut(Stage) -> bool) -> Watch<'_> {
    Watch {
        stage,
        stopped: || false,
    }
}

fn solve(solid: &Solid, size: f64, restraints: Vec<Restraint>, load: Load) -> StaticResult {
    let case = StaticCase {
        solid,
        material: STEEL,
        mesh: MeshSpec::of_size(size),
        restraints,
        loads: vec![load],
    };
    compute(&case, &mut watch(&mut |_| true)).unwrap()
}

fn hold(hold: Hold, faces: Vec<usize>) -> Restraint {
    Restraint {
        hold,
        faces,
        narrow: Vec::new(),
    }
}

fn load(action: Action, faces: Vec<usize>) -> Load {
    Load { action, faces }
}

fn upright(z: f64) -> Frame {
    Frame::new(DVec3::Z * z, DVec3::Z, DVec3::X).unwrap()
}

/// The quarter of `whole` with positive x and y, `height` tall.
fn quarter(whole: &Solid, height: f64) -> Solid {
    let corner = make_box(&upright(-1.0), 500.0, 500.0, height + 2.0).unwrap();
    let cut = kangal_geom::boolean::intersect(whole, &corner).unwrap();
    cut.solid().expect("a quarter").clone()
}

fn ring(inner: f64, outer: f64, height: f64) -> Solid {
    let whole = make_cylinder(&upright(0.0), outer, height).unwrap();
    let bore = make_cylinder(&upright(-1.0), inner, height + 2.0).unwrap();
    quarter(&subtract(&whole, &bore), height)
}

/// Sliders on both cuts of a quarter, met at `r` from the middle.
fn on_cuts(s: &Solid, r: f64, z: f64) -> Vec<Restraint> {
    let x = plane_face(s, [0.0, r, z], [-1.0, 0.0, 0.0]);
    let y = plane_face(s, [r, 0.0, z], [0.0, -1.0, 0.0]);
    vec![hold(Hold::Slide, vec![x]), hold(Hold::Slide, vec![y])]
}

/// The mean over the nodes at `r` from the axis of the stress around it and
/// of the way outwards.
fn around(result: &StaticResult, r: f64) -> [f64; 2] {
    let (mut sum, mut count) = ([0.0; 2], 0.0);
    for ((p, u), s) in result
        .nodes
        .iter()
        .zip(&result.displacement)
        .zip(&result.stress)
    {
        let out = DVec3::new(p.x, p.y, 0.0);
        if (out.length() - r).abs() > 1e-6 {
            continue;
        }
        let n = out / r;
        sum[0] += s[0] * n.y * n.y + s[1] * n.x * n.x - 2.0 * s[5] * n.x * n.y;
        sum[1] += u.dot(n);
        count += 1.0;
    }
    assert!(count > 10.0);
    sum.map(|v| v / count)
}

/// The way along Z of the node nearest to `at`, and its stress along X.
fn at(result: &StaticResult, at: DVec3) -> [f64; 2] {
    let off = |i: &usize| result.nodes[*i].distance(at);
    let all = 0..result.nodes.len();
    let i = all.min_by(|a, b| off(a).total_cmp(&off(b))).unwrap();
    [result.displacement[i].z.abs(), result.stress[i][0].abs()]
}

#[test]
fn a_thick_cylinder_under_pressure() {
    let (ri, ro, l) = (25.0, 40.0, 20.0);
    let tube = ring(ri, ro, l);
    let mut holds = on_cuts(&tube, 32.0, 10.0);
    let foot = plane_face(&tube, [23.0, 23.0, 0.0], [0.0, 0.0, -1.0]);
    holds.push(hold(Hold::Slide, vec![foot]));
    let inside = cylinder_faces(&tube, ri);
    let r = solve(&tube, 3.0, holds, load(Action::Pressure(10.0), inside));
    let hand = by_hand(
        "cylinder",
        &[("pressure", 10.0), ("inner", 50.0), ("outer", 80.0)],
    );
    let [hoop, way] = around(&r, ri);
    hand.agrees(0, hoop);
    hand.agrees(3, way);
}

#[test]
fn a_spinning_disc_with_a_bore() {
    let (ri, ro, t, speed) = (20.0, 100.0, 5.0, 10_000.0);
    let disc = ring(ri, ro, t);
    let mut holds = on_cuts(&disc, 60.0, 2.5);
    let foot = plane_face(&disc, [40.0, 40.0, 0.0], [0.0, 0.0, -1.0]);
    holds.push(hold(Hold::Slide, vec![foot]));
    let spin = Action::Spin {
        point: DVec3::ZERO,
        direction: DVec3::Z,
        speed: speed * TAU / 60.0,
        spin_up: 0.0,
        density: DENSITY,
    };
    let r = solve(&disc, 4.0, holds, load(spin, Vec::new()));
    let given = [
        ("kind", 1.0),
        ("speed", speed),
        ("outer", 2.0 * ro),
        ("inner", 2.0 * ri),
        ("density", DENSITY),
    ];
    let hand = by_hand("spinning", &given);
    hand.agrees(0, around(&r, ri)[0]);
    hand.agrees(1, around(&r, ro)[1]);
}

#[test]
fn a_pulled_plate_with_a_hole() {
    let (width, t, l, force) = (50.0, 5.0, 75.0, 10_000.0);
    let whole = make_box(&upright(0.0), l, width / 2.0, t).unwrap();
    let hole = make_cylinder(&upright(-1.0), 5.0, t + 2.0).unwrap();
    let plate = subtract(&whole, &hole);
    let mut holds = on_cuts(&plate, 15.0, 2.5);
    let foot = plane_face(&plate, [30.0, 15.0, 0.0], [0.0, 0.0, -1.0]);
    holds.push(hold(Hold::Slide, vec![foot]));
    let end = plane_face(&plate, [l, 15.0, 2.5], [1.0, 0.0, 0.0]);
    let pull = Action::Force(DVec3::X * force / 2.0);
    let r = solve(&plate, 1.5, holds, load(pull, vec![end]));
    let given = [
        ("force", force),
        ("width", width),
        ("thickness", t),
        ("diameter", 10.0),
    ];
    let largest = r.stress.iter().map(|s| s[0]).fold(0.0, f64::max);
    by_hand("hole", &given).agrees(2, largest);
}

#[test]
fn a_round_plate_held_and_only_supported() {
    let (radius, t, p) = (50.0, 3.0, 0.1);
    let whole = make_cylinder(&upright(0.0), radius, t).unwrap();
    let plate = quarter(&whole, t);
    let top = plane_face(&plate, [20.0, 20.0, t], [0.0, 0.0, 1.0]);
    let rim = cylinder_faces(&plate, radius);
    let supported = Hold::Directions {
        axes: Axes::Part,
        values: [None, None, Some(0.0)],
    };
    for (edge, how) in [(0.0, Hold::Clamp), (1.0, supported)] {
        let mut holds = on_cuts(&plate, 25.0, 1.5);
        holds.push(hold(how, rim.clone()));
        let r = solve(&plate, 2.0, holds, load(Action::Pressure(p), vec![top]));
        let given = [
            ("edge", edge),
            ("pressure", p),
            ("diameter", 100.0),
            ("thickness", t),
        ];
        let hand = by_hand("round_plate", &given);
        let [way, stress] = at(&r, DVec3::ZERO);
        hand.agrees(1, way);
        if edge == 1.0 {
            // Largest in the middle; a held plate has it at its edge.
            hand.agrees(0, stress);
        }
    }
}

#[test]
fn rectangular_plates_held_and_only_supported() {
    let (a, b, t, p) = (150.0, 100.0, 4.0, 0.1);
    let plate = make_box(&upright(0.0), a / 2.0, b / 2.0, t).unwrap();
    let top = plane_face(&plate, [20.0, 20.0, t], [0.0, 0.0, 1.0]);
    let rim = vec![
        plane_face(&plate, [a / 2.0, 20.0, 2.0], [1.0, 0.0, 0.0]),
        plane_face(&plate, [20.0, b / 2.0, 2.0], [0.0, 1.0, 0.0]),
    ];
    // The edge of a supported one turns, but does not twist: the sine
    // series has no way along the edge either.
    let on = |along: usize| {
        let mut values = [None, None, Some(0.0)];
        values[along] = Some(0.0);
        Hold::Directions {
            axes: Axes::Part,
            values,
        }
    };
    for edge in [0.0, 1.0] {
        let mut holds = on_cuts(&plate, 25.0, 2.0);
        if edge == 0.0 {
            holds.push(hold(Hold::Clamp, rim.clone()));
        } else {
            holds.push(hold(on(1), vec![rim[0]]));
            holds.push(hold(on(0), vec![rim[1]]));
        }
        let r = solve(&plate, 2.5, holds, load(Action::Pressure(p), vec![top]));
        let given = [
            ("edge", edge),
            ("pressure", p),
            ("length", a),
            ("width", b),
            ("thickness", t),
        ];
        by_hand("rectangular_plate", &given).agrees(1, at(&r, DVec3::ZERO)[0]);
    }
}

#[test]
fn beams_with_every_support_and_load() {
    let (l, w, h, force) = (240.0, 20.0, 10.0, 600.0);
    // Half of the beam, cut in its middle at x = 0; the whole one where only
    // one end is held.
    let half = make_box(&upright(0.0), l / 2.0, w, h).unwrap();
    let cut = plane_face(&half, [0.0, 10.0, 5.0], [-1.0, 0.0, 0.0]);
    let end = plane_face(&half, [l / 2.0, 10.0, 5.0], [1.0, 0.0, 0.0]);
    let top = plane_face(&half, [60.0, 10.0, h], [0.0, 0.0, 1.0]);
    let side = plane_face(&half, [60.0, 0.0, 5.0], [0.0, -1.0, 0.0]);
    let whole = make_box(&upright(0.0), l, w, h).unwrap();
    let foot = plane_face(&whole, [0.0, 10.0, 5.0], [-1.0, 0.0, 0.0]);
    let tip = plane_face(&whole, [l, 10.0, 5.0], [1.0, 0.0, 0.0]);
    let over = plane_face(&whole, [60.0, 10.0, h], [0.0, 0.0, 1.0]);
    let lifted = Hold::Directions {
        axes: Axes::Part,
        values: [None, None, Some(0.0)],
    };
    let down = |part: f64| Action::Force(DVec3::NEG_Z * force * part);
    for supports in 0..6 {
        let r = if supports < 2 {
            let on = [tip, over][supports];
            let held = vec![hold(Hold::Clamp, vec![foot])];
            solve(&whole, 5.0, held, load(down(1.0), vec![on]))
        } else {
            let how = if supports < 4 { lifted } else { Hold::Clamp };
            let held = vec![
                hold(Hold::Slide, vec![cut]),
                hold(Hold::Slide, vec![side]),
                hold(how, vec![end]),
            ];
            // The force in the middle is the shear force of the cut.
            let on = [cut, top][supports % 2];
            solve(&half, 5.0, held, load(down(0.5), vec![on]))
        };
        let given = [
            ("supports", supports as f64),
            ("force", force),
            ("length", l),
            ("width", w),
            ("height", h),
        ];
        by_hand("beam", &given).agrees(1, r.max_displacement.value);
    }
}

#[test]
fn the_first_frequency_of_beams() {
    let (l, w, h) = (240.0, 20.0, 10.0);
    let beam = make_box(&upright(0.0), l, w, h).unwrap();
    let foot = plane_face(&beam, [0.0, 10.0, 5.0], [-1.0, 0.0, 0.0]);
    let tip = plane_face(&beam, [l, 10.0, 5.0], [1.0, 0.0, 0.0]);
    let clamp = |faces: Vec<usize>| vec![hold(Hold::Clamp, faces)];
    for (supports, held) in [
        (0.0, clamp(vec![foot])),
        (2.0, clamp(vec![foot, tip])),
        (3.0, Vec::new()),
    ] {
        let case = FrequencyCase {
            solid: &beam,
            material: STEEL,
            density: DENSITY,
            mesh: MeshSpec::of_size(5.0),
            restraints: held,
            modes: 2,
        };
        let mut go = |_| true;
        let mut watch = watch(&mut go);
        let meshed = mesh(&beam, &case.mesh, &mut watch).unwrap();
        let r = compute_frequency(&meshed, &case, &mut watch).unwrap();
        let given = [
            ("supports", supports),
            ("length", l),
            ("width", w),
            ("height", h),
            ("density", DENSITY),
        ];
        by_hand("beam_frequency", &given).agrees(0, r.modes[0].frequency);
    }
}

#[test]
fn a_twisted_shaft() {
    let (radius, l, moment) = (10.0, 100.0, 100_000.0);
    let shaft = make_cylinder(&upright(0.0), radius, l).unwrap();
    let foot = plane_face(&shaft, [0.0, 0.0, 0.0], [0.0, 0.0, -1.0]);
    let tip = plane_face(&shaft, [0.0, 0.0, l], [0.0, 0.0, 1.0]);
    let twist = Action::Remote {
        force: DVec3::ZERO,
        moment: DVec3::Z * moment,
        at: None,
        follows: false,
    };
    let held = vec![hold(Hold::Clamp, vec![foot])];
    let r = solve(&shaft, 3.0, held, load(twist, vec![tip]));
    let given = [
        ("moment", moment / 1000.0),
        ("length", l),
        ("outer", 2.0 * radius),
    ];
    let hand = by_hand("shaft", &given);
    // Away from both ends: the von Mises stress of the outside.
    let (mut sum, mut count) = (0.0, 0.0);
    for (p, s) in r.nodes.iter().zip(&r.von_mises) {
        let outside = (p.truncate().length() - radius).abs() < 1e-6;
        if outside && (30.0..70.0).contains(&p.z) {
            sum += s;
            count += 1.0;
        }
    }
    hand.agrees(1, sum / count);
    hand.agrees(3, r.max_displacement.value);
}

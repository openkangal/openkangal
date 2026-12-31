// SPDX-License-Identifier: AGPL-3.0-or-later
//! Welds, connectors, struts, glue and dampers between solids.

use crate::parts::*;
use glam::DVec3;
use kangal_analysis::fastening::weld::{
    judge_seam, seam_life, Seam, SeamClasses, SeamKind, SeamRule, SeamVerdict, Throat,
};
use kangal_analysis::fastening::{seam_forces, spot_forces};
use kangal_analysis::fatigue::Loading;
use kangal_analysis::structure::*;
use kangal_analysis::{Action, Axes, Hold};
use kangal_geom::brep::Solid;
use kangal_response::{Complex, Frame, Quantity};

const UP: [f64; 3] = [0.0, 0.0, 1.0];
const DOWN: [f64; 3] = [0.0, 0.0, -1.0];
const RIGHT: [f64; 3] = [1.0, 0.0, 0.0];
const LEFT: [f64; 3] = [-1.0, 0.0, 0.0];

fn named(name: &str, kind: JointKind) -> Joint {
    Joint {
        name: name.into(),
        kind,
    }
}

fn pull(faces: Vec<BodyFace>, force: DVec3) -> Load {
    Load::Faces {
        action: Action::Force(force),
        faces,
    }
}

/// A bracket: an upright plate on a ground plate with a fillet on both
/// sides, loaded across at its top.
pub fn bracket(solids: &[Solid; 2], size: f64) -> Structure<'_> {
    let mut s = Structure {
        bodies: vec![
            body("Ground", &solids[0], STEEL, size),
            body("Upright", &solids[1], STEEL, 0.8 * size),
        ],
        ..Structure::default()
    };
    let ground = flat(&s, 0, [-20.0, 30.0, 0.0], UP);
    for (name, x, n) in [("Weld left", -5.0, LEFT), ("Weld right", 5.0, RIGHT)] {
        let side = flat(&s, 1, [x, 30.0, 30.0], n);
        let weld = Weld {
            ends: [vec![ground], vec![side]],
            shape: WeldShape::Fillet {
                path: vec![DVec3::new(x, 0.0, 0.0), DVec3::new(x, 60.0, 0.0)],
                throat: 4.0,
            },
            material: STEEL,
        };
        s.joints.push(named(name, JointKind::Weld(weld)));
    }
    s.restraints = vec![hold(
        Hold::Clamp,
        vec![flat(&s, 0, [0.0, 30.0, -12.0], DOWN)],
    )];
    s
}

const FILLET: Seam = Seam {
    kind: SeamKind::Fillet,
    throat: 4.0,
};

pub fn bracket_solids() -> [Solid; 2] {
    [
        cuboid([-40.0, 0.0, -12.0], [40.0, 60.0, 0.0]),
        cuboid([-5.0, 0.0, 0.0], [5.0, 60.0, 60.0]),
    ]
}

/// The bracket with elements of this `size`, bent by a load at its top.
fn bent_bracket(solids: &[Solid; 2], load: DVec3, size: f64) -> StructureResult {
    let s = bracket(solids, size);
    let top = vec![flat(&s, 1, [0.0, 30.0, 60.0], UP)];
    run(&s, &[pull(top, load)]).unwrap()
}

/// Judges the 60 mm long seam `k` of a bracket.
fn judged(r: &StructureResult, k: usize) -> SeamVerdict {
    let weld = &r.fastened.welds[k];
    let (at, length) = seam_forces(weld).unwrap();
    near("the length", length, 60.0, 1e-9);
    let got = judge_seam(&FILLET, length, &at, &SeamRule::of_steel(360.0, 235.0)).unwrap();
    println!("on {:?}", got.demands);
    for (p, t) in weld.pieces.iter().zip(&got.throats) {
        println!(
            "on y {:.2}: across {:.2}, shear {:.2}, along {:.2}, bending {:.2} from {:.2} N",
            p.at.y, t.normal, t.across, t.along, t.bending, p.bending
        );
    }
    assert!(got.notes.is_empty(), "{:?}", got.notes);
    got
}

fn most(v: &SeamVerdict) -> f64 {
    v.utilisation[v.place]
}

/// Both seams of a bracket that is bent: one pulls and one pushes with the
/// moment over their distance, and all the load goes through them. Then the
/// seam is judged and its life computed.
#[test]
fn the_seams_of_a_bracket_carry_its_moment() {
    let load = DVec3::new(2_000.0, 0.0, 0.0);
    let r = bent_bracket(&bracket_solids(), load, 10.0);
    let [left, right] = [r.joints[0], r.joints[1]];
    same("the force of both", left.force + right.force, load, 1e-3);
    let arm = DVec3::new(0.0, 30.0, 60.0);
    let about = |j: &JointResult| j.moment + (j.at - arm).cross(j.force);
    same(
        "their moment",
        about(&left) + about(&right),
        DVec3::ZERO,
        0.2,
    );
    // The middle of each throat stands half of it, 2 mm, out of its corner
    // half way between the plates: √2 mm to the side and up.
    let out = 2f64.sqrt();
    let apart = right.at.x - left.at.x;
    near("the distance of the throats", apart, 10.0 + 2.0 * out, 1e-9);
    assert!(left.force.z > 0.0 && right.force.z < 0.0);
    // Bending of the seams themselves takes a little of the moment.
    near(
        "the pull of the left",
        left.force.z,
        2_000.0 * (60.0 - out) / apart,
        0.15,
    );

    let judged = [0, 1].map(|k| judged(&r, k));
    // By hand, from what each seam carries. The bracket is the same from both
    // sides, so its seams have the same stresses, one pulled and one pressed;
    // both paths run the same way, and that must not matter.
    let mean = |k: usize, of: fn(&Throat) -> f64| {
        let throats = &judged[k].throats;
        throats.iter().map(of).sum::<f64>() / throats.len() as f64
    };
    let area = 2f64.sqrt() * 4.0 * 60.0;
    for (k, side, f) in [(0, 1.0, left.force), (1, -1.0, right.force)] {
        let [across, shear] = [f.z + side * f.x, f.z - side * f.x].map(|f| f / area);
        near("the stress across", mean(k, |t| t.normal), across, 1e-6);
        near("the shear", mean(k, |t| t.across), shear, 1e-6);
    }
    let [got, other] = &judged;
    near("the use of both", most(other), most(got), 0.05);
    let life = seam_life(
        &got.throats,
        &SeamClasses::default(),
        &Loading::ZeroToMax,
        1e5,
    )
    .unwrap();
    assert!(life.life[life.place].is_finite(), "{life:?}");
}

/// The rating of a seam does not hang on the mesh: the bending of its pieces
/// jumps about on a coarse one and is averaged over the elements beside it.
/// What it adds up to is what the forces leave of the moment.
#[test]
fn the_use_of_a_seam_settles_with_the_mesh() {
    let solids = bracket_solids();
    let load = DVec3::new(2_000.0, 0.0, 0.0);
    let [coarse, fine] = [10.0, 5.0].map(|size| {
        let r = bent_bracket(&solids, load, size);
        let apart = r.joints[1].at.x - r.joints[0].at.x;
        let left = load.x * (60.0 - 2f64.sqrt()) - r.joints[0].force.z * apart;
        let turn = |w: &WeldResult| -> f64 {
            // About y, whichever way the pieces of the seam point.
            let own = w.pieces.iter().map(|p| p.bending * p.along.y * p.length);
            own.sum()
        };
        let sum: f64 = r.fastened.welds.iter().map(turn).sum();
        println!(
            "on size {size}: averaged over {:?}",
            r.fastened.welds[0].averaged_over
        );
        near("the bending of both", sum.abs(), left, 1e-3);
        assert!(r
            .notes
            .iter()
            .any(|n| n.contains("averaged along the seam")));
        [0, 1].map(|k| {
            let got = judged(&r, k);
            let bending = got.throats.iter().map(|t| t.bending).fold(0.0, f64::max);
            [most(&got), bending]
        })
    });
    for (a, b) in coarse.iter().zip(&fine) {
        near("the use", a[0], b[0], 0.03);
        near("the largest bending", a[1], b[1], 0.1);
    }
}

/// Two bars end to end with a butt weld pass the stress of the bar.
#[test]
fn a_butt_weld_passes_the_bending_of_a_bar() {
    let solids = [
        cuboid([0.0, 0.0, 0.0], [60.0, 20.0, 10.0]),
        cuboid([60.0, 0.0, 0.0], [120.0, 20.0, 10.0]),
    ];
    let mut s = Structure {
        bodies: vec![
            body("Held", &solids[0], STEEL, 5.0),
            body("Free", &solids[1], STEEL, 5.0),
        ],
        ..Structure::default()
    };
    let ends = [
        vec![flat(&s, 0, [60.0, 10.0, 5.0], RIGHT)],
        vec![flat(&s, 1, [60.0, 10.0, 5.0], LEFT)],
    ];
    let weld = Weld {
        ends,
        shape: WeldShape::Butt {
            path: vec![DVec3::new(60.0, 0.0, 5.0), DVec3::new(60.0, 20.0, 5.0)],
            throat: 10.0,
            out: vec![DVec3::Z; 2],
        },
        material: STEEL,
    };
    s.joints.push(named("Weld", JointKind::Weld(weld)));
    s.restraints = vec![hold(Hold::Clamp, vec![flat(&s, 0, [0.0, 10.0, 5.0], LEFT)])];
    let tip = vec![flat(&s, 1, [120.0, 10.0, 5.0], RIGHT)];
    let r = run(&s, &[pull(tip.clone(), DVec3::new(0.0, 0.0, 200.0))]).unwrap();
    let (at, _) = seam_forces(&r.fastened.welds[0]).unwrap();
    let seam = Seam {
        kind: SeamKind::Butt,
        throat: 10.0,
    };
    let throats: Vec<_> = (at.iter())
        .map(|(f, p)| seam.stress(f, p).unwrap())
        .collect();
    let count = throats.len() as f64;
    let bending = throats.iter().map(|t| t.bending).sum::<f64>() / count;
    near(
        "the bending",
        bending,
        200.0 * 60.0 / (20.0 * 100.0 / 6.0),
        1e-3,
    );
    let shear = throats.iter().map(|t| t.across.abs()).sum::<f64>() / count;
    near("the shear", shear, 1.0, 1e-3);
    // As stiff as the bar in one piece, nearly.
    let sinking = r.field.max_displacement.value;
    let whole = 200.0 * 120f64.powi(3) / (3.0 * STEEL.young * 20.0 * 1000.0 / 12.0);
    near("the sinking", sinking, whole, 0.05);
}

/// Two sheets that overlap with two spots one behind the other. With both
/// ends held flat a half turn takes the whole to itself, and the spots take
/// the same. An end that is free to bend changes that: the pull goes past the
/// middle of the sheets, and beams on stiff spots give the first one seven
/// eighths.
#[test]
fn spot_welds_share_a_shear() {
    let solids = [
        cuboid([0.0, 0.0, 0.0], [60.0, 30.0, 1.5]),
        cuboid([20.0, 0.0, 1.5], [80.0, 30.0, 3.0]),
    ];
    let mut s = Structure {
        bodies: vec![
            body("Lower", &solids[0], STEEL, 5.0),
            body("Upper", &solids[1], STEEL, 5.0),
        ],
        ..Structure::default()
    };
    let weld = Weld {
        ends: [
            vec![flat(&s, 0, [40.0, 15.0, 1.5], UP)],
            vec![flat(&s, 1, [40.0, 15.0, 1.5], DOWN)],
        ],
        shape: WeldShape::Spots {
            places: vec![DVec3::new(30.0, 15.0, 1.5), DVec3::new(50.0, 15.0, 1.5)],
            diameter: 6.0,
        },
        material: STEEL,
    };
    s.joints.push(named("Spots", JointKind::Weld(weld)));
    s.restraints = vec![hold(Hold::Clamp, vec![flat(&s, 0, [0.0, 15.0, 0.7], LEFT)])];
    let end = vec![flat(&s, 1, [80.0, 15.0, 2.2], RIGHT)];
    let shears = |r: &StructureResult| -> [f64; 2] {
        let spots = spot_forces(&r.fastened.welds[0]);
        assert_eq!(spots.len(), 2);
        [spots[0].shear, spots[1].shear]
    };
    let r = run(&s, &[pull(end.clone(), DVec3::new(1_500.0, 0.0, 0.0))]).unwrap();
    let [first, second] = shears(&r);
    near("the shear of both", first + second, 1_500.0, 1e-3);
    println!("on the first {first:.1}, between 750 and 1312.5");
    assert!(first > 750.0 && first < 1_500.0 * 7.0 / 8.0, "{first}");

    let drawn = Hold::Directions {
        axes: Axes::Part,
        values: [Some(0.01), Some(0.0), Some(0.0)],
    };
    s.restraints.push(hold(drawn, end));
    let [first, second] = shears(&run(&s, &[]).unwrap());
    near("the even shares", first, second, 0.02);
}

/// A lever on a hinge with a strut below its end: the strut carries the load
/// by the law of the lever, the hinge the rest.
#[test]
fn a_lever_on_a_hinge_and_a_strut() {
    let solids = [
        cuboid([0.0, 0.0, 0.0], [100.0, 10.0, 10.0]),
        cuboid([70.0, 0.0, -60.0], [90.0, 10.0, -50.0]),
        cuboid([-20.0, 0.0, 0.0], [-10.0, 10.0, 10.0]),
    ];
    let names = ["Lever", "Foot", "Wall"];
    let mut s = Structure {
        bodies: (names.iter().zip(&solids))
            .map(|(n, solid)| body(n, solid, STEEL, 5.0))
            .collect(),
        ..Structure::default()
    };
    let hinge = Connector {
        at: Some(DVec3::new(0.0, 5.0, 5.0)),
        ..Connector::hinge(
            [
                vec![flat(&s, 2, [-10.0, 5.0, 5.0], RIGHT)],
                vec![flat(&s, 0, [0.0, 5.0, 5.0], LEFT)],
            ],
            DVec3::Y,
        )
    };
    s.joints.push(named("Hinge", JointKind::Connector(hinge)));
    let strut = Strut {
        ends: [
            vec![flat(&s, 1, [80.0, 5.0, -50.0], UP)],
            vec![flat(&s, 0, [50.0, 5.0, 0.0], DOWN)],
        ],
        stiffness: 500.0,
        tension: 0.0,
    };
    s.joints.push(named("Strut", JointKind::Strut(strut)));
    s.restraints = vec![
        hold(Hold::Clamp, vec![flat(&s, 1, [80.0, 5.0, -60.0], DOWN)]),
        hold(Hold::Clamp, vec![flat(&s, 2, [-20.0, 5.0, 5.0], LEFT)]),
    ];
    let end = vec![flat(&s, 0, [100.0, 5.0, 5.0], RIGHT)];
    let load = DVec3::new(0.0, 0.0, -300.0);
    let r = run(&s, &[pull(end, load)]).unwrap();
    let [hinge, strut] = [r.fastened.connectors[0], r.fastened.connectors[1]];
    // The line of the strut runs from (80, -50) to the middle of the lever's
    // lower face, (50, 0): its arm about the hinge at (0, 5).
    let line = DVec3::new(-30.0, 0.0, 50.0).normalize();
    let arm = DVec3::new(50.0, 0.0, -5.0).cross(line).y;
    let pushed = 300.0 * 100.0 / arm.abs();
    near("the push of the strut", -strut.force[0], pushed, 2e-3);
    near("its shortening", -strut.motion[0], pushed / 500.0, 2e-3);
    let held: DVec3 = (0..3).map(|k| hinge.force[k] * hinge.axes[k]).sum();
    same("the hinge", held, load + pushed * line, 1.0);
    assert!(hinge.force[3].abs() < 1e-3 && hinge.motion[3].abs() > 1e-3);
}

/// Without the strut the lever falls, and the words say how.
#[test]
fn a_lever_that_nothing_stops_is_refused() {
    let solids = [
        cuboid([0.0, 0.0, 0.0], [100.0, 10.0, 10.0]),
        cuboid([-20.0, 0.0, 0.0], [-10.0, 10.0, 10.0]),
    ];
    let mut s = Structure {
        bodies: vec![
            body("Lever", &solids[0], STEEL, 5.0),
            body("Wall", &solids[1], STEEL, 5.0),
        ],
        ..Structure::default()
    };
    let hinge = Connector::hinge(
        [
            vec![flat(&s, 1, [-10.0, 5.0, 5.0], RIGHT)],
            vec![flat(&s, 0, [0.0, 5.0, 5.0], LEFT)],
        ],
        DVec3::Y,
    );
    s.joints.push(named("Hinge", JointKind::Connector(hinge)));
    s.restraints = vec![hold(
        Hold::Clamp,
        vec![flat(&s, 1, [-20.0, 5.0, 5.0], LEFT)],
    )];
    let end = vec![flat(&s, 0, [100.0, 5.0, 5.0], RIGHT)];
    let e = run(&s, &[pull(end, -DVec3::Z)]).unwrap_err().to_string();
    assert!(
        e.contains("Lever can turn about Y through (-5.0, 5.0, 5.0)"),
        "error: {e}"
    );
}

/// A block glued on a plate and pulled off: it holds below the strength of
/// the glue, and lets go above it.
#[test]
fn glue_lets_go_at_its_strength() {
    let solids = [
        cuboid([-20.0, -20.0, -10.0], [20.0, 20.0, 0.0]),
        cuboid([-10.0, -10.0, 0.0], [10.0, 10.0, 15.0]),
    ];
    let mut s = Structure {
        bodies: vec![
            body("Plate", &solids[0], STEEL, 6.0),
            body("Block", &solids[1], STEEL, 5.0),
        ],
        ..Structure::default()
    };
    let glue = Glue::layer(2_000.0, 0.4, 0.2, [20.0, 25.0]);
    let faces = [
        vec![flat(&s, 0, [0.0, 0.0, 0.0], UP)],
        vec![flat(&s, 1, [0.0, 0.0, 0.0], DOWN)],
    ];
    let [first, second] = faces;
    s.joints
        .push(joint("Glue", first, second, FaceJoint::Glued(glue)));
    s.restraints = vec![hold(
        Hold::Clamp,
        vec![flat(&s, 0, [0.0, 0.0, -10.0], DOWN)],
    )];
    let top = vec![flat(&s, 1, [0.0, 0.0, 15.0], UP)];
    let force = |mean: f64| DVec3::new(0.0, 0.0, 400.0 * mean);
    let r = run(&s, &[pull(top.clone(), force(10.0))]).unwrap();
    let layer = r.fastened.glue[0];
    near("the area that holds", layer.holds, 400.0, 1e-6);
    assert!(layer.used > 0.5 && layer.used < 1.0, "{layer:?}");
    same("the pull", r.joints[0].force, force(10.0), 1e-2);
    let e = run(&s, &[pull(top, force(25.0))]).unwrap_err().to_string();
    assert!(e.contains("Block does not stay in place"), "error: {e}");
}

/// A block of steel, 40 on each side, on a spring of 800 N/mm along Z and a
/// damper beside it.
fn sprung(solid: &Solid, coefficient: f64) -> (Structure<'_>, Damper) {
    let mut s = Structure {
        bodies: vec![body("Mass", solid, STEEL, 20.0)],
        ..Structure::default()
    };
    let under = vec![flat(&s, 0, [20.0, 20.0, 0.0], DOWN)];
    let spring = Connector {
        ends: [under.clone(), Vec::new()],
        at: None,
        axis: DVec3::Z,
        side: None,
        motions: [
            Motion::Elastic(800.0),
            Motion::Held,
            Motion::Held,
            Motion::Held,
            Motion::Held,
            Motion::Held,
        ],
        rigid: false,
        within: None,
    };
    s.joints.push(named("Spring", JointKind::Connector(spring)));
    let damper = Damper {
        name: "Damper".into(),
        ends: [under, Vec::new()],
        axis: Some(DVec3::Z),
        coefficient,
    };
    (s, damper)
}

/// t.
const BLOCK: f64 = 7850e-12 * 64_000.0;

/// A strong damper beside the spring, by the full equations: the swing is
/// `F / (k - m w² + i w c)`, and let go it dies out with `c / 2 m`.
#[test]
fn a_strong_damper_by_the_full_equations() {
    let solids = [cuboid([0.0, 0.0, 0.0], [40.0, 40.0, 40.0])];
    let (s, damper) = sprung(&solids[0], 1.0);
    let top = vec![flat(&s, 0, [20.0, 20.0, 40.0], UP)];
    let shake = Shake::Loads(vec![pull(top, DVec3::Z)]);
    let frequencies = [0.0, 60.0, 124.0, 200.0, 400.0];
    let found = watched(|w| {
        let meshed = mesh_structure(&s, w)?;
        let on: Vec<_> = meshed.iter().collect();
        let case = FullCase {
            structure: &s,
            meshed: &on,
            shake: &shake,
            state: None,
            dampers: std::slice::from_ref(&damper),
            groups: &[0],
        };
        let way = FullWay::new(&case, w)?;
        let (motions, _) = way.motions(&[[1.0, 0.0]; 2], 300.0, 4, w)?;
        let swing = way.swing(
            &frequencies,
            vec![vec![[1.0, 0.0]; 2]; frequencies.len()],
            w,
        )?;
        Ok::<_, kangal_analysis::AnalysisError>((motions, swing))
    });
    let (motions, swing) = found.unwrap();
    let rate = 1.0 / (2.0 * BLOCK);
    let swings = (800.0 / BLOCK - rate * rate).sqrt() / std::f64::consts::TAU;
    let own = motions
        .iter()
        .find(|m| m.frequency > 0.0)
        .expect("a motion");
    near("how often", own.frequency, swings, 1e-2);
    near("how fast it dies", own.rate, rate, 1e-2);
    for (i, f) in frequencies.into_iter().enumerate() {
        let omega = std::f64::consts::TAU * f;
        let weights = swing.weights(i, 1.0, Quantity::Displacement, Frame::Relative);
        let along_z = swing.displacement.iter().map(|p| p[2]);
        let mut got = Complex::ZERO;
        for (w, z) in weights.iter().zip(along_z) {
            got += *w * z;
        }
        let stiff = Complex::new(800.0 - BLOCK * omega * omega, omega);
        let wanted = Complex::ONE / stiff;
        let off = (got - wanted).amplitude() / wanted.amplitude();
        assert!(off < 0.02, "{f} Hz: {got:?} for {wanted:?}");
    }
}

/// A mass on a spring with a damper beside it: the ratio of one mass,
/// `c / (2 m omega)`.
#[test]
fn a_damper_beside_a_spring() {
    let solids = [cuboid([0.0, 0.0, 0.0], [40.0, 40.0, 40.0])];
    let (s, damper) = sprung(&solids[0], 0.2);
    let ratios = watched(|w| {
        let meshed = mesh_structure(&s, w)?;
        let on: Vec<_> = meshed.iter().collect();
        let basis = modal_basis_on(&s, &on, &[], 1, None, w)?;
        let found = damper_ratios(&s, &on, &basis, &[damper])?;
        Ok::<_, kangal_analysis::AnalysisError>((basis.frequencies[0], found[0]))
    });
    let (frequency, ratio) = ratios.unwrap();
    let mass = BLOCK;
    let omega = (800.0_f64 / mass).sqrt();
    near(
        "the frequency",
        frequency,
        omega / std::f64::consts::TAU,
        2e-3,
    );
    near("the ratio", ratio, 0.2 / (2.0 * mass * omega), 5e-3);
}

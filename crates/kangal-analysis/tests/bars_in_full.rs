// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bars that are bent, tapered, let go at their ends, or of two materials, against
//! formulas by hand (docs/design/frame-case.md).

#[path = "../../kangal-volmesh/tests/common/mod.rs"]
mod common;

use common::*;
use glam::{DVec2, DVec3};
use kangal_analysis::thin::bars::*;
use kangal_analysis::thin::Weld;
use kangal_analysis::*;
use kangal_geom::brep::Solid;
use kangal_geom::geom::Plane;
use kangal_geom::prism::prism;
use kangal_geom::profile::{find_loops, regions, Curve2};
use kangal_geom::transform::Transform;
use std::f64::consts::FRAC_PI_2;

const STEEL: Material = Material {
    young: 210_000.0,
    poisson: 0.3,
};
/// Of a bar 10 wide and 20 high, and of its shear.
const BENDING: f64 = 210_000.0 * 10.0 * 8000.0 / 12.0;
const SHEARING: f64 = 210_000.0 / 2.6 * 200.0 * 5.0 / 6.0;

fn watched<T>(run: impl FnOnce(&mut Watch) -> T) -> T {
    run(&mut Watch {
        stage: &mut |_| true,
        stopped: || false,
    })
}

#[track_caller]
fn near(what: &str, got: f64, want: f64, off: f64) {
    println!("on {what}: {got:.6e}, wanted {want:.6e}");
    assert!((got - want).abs() <= off * want.abs(), "error in {what}");
}

fn shape(s: &Solid) -> BarShape {
    bar_of(s, || false).unwrap()
}

fn solved(parts: &[BarPart], welds: &[Weld]) -> Result<BarsResult, AnalysisError> {
    watched(|w| compute_bars(parts, welds, FlatEnds::Clamped, w))
}

/// The end of the bar nearest to `x`.
fn end_at(shape: &BarShape, x: DVec3) -> usize {
    usize::from(shape.ends[1].distance(x) < shape.ends[0].distance(x))
}

fn clamp(shape: &BarShape, ends: &[usize]) -> Vec<Restraint> {
    let faces = ends.iter().flat_map(|e| shape.end_faces[*e].clone());
    vec![Restraint {
        hold: Hold::Clamp,
        faces: faces.collect(),
        narrow: Vec::new(),
    }]
}

fn part<'a>(solid: &'a Solid, shape: &'a BarShape, clamped: &[usize]) -> BarPart<'a> {
    BarPart {
        name: "bar",
        solid,
        shape,
        material: STEEL,
        density: 7850.0,
        restraints: clamp(shape, clamped),
        loads: Vec::new(),
        hinges: Vec::new(),
        waves: Vec::new(),
    }
}

fn force(shape: &BarShape, end: usize, force: DVec3) -> Vec<Load> {
    vec![Load {
        action: Action::Force(force),
        faces: shape.end_faces[end].clone(),
    }]
}

/// `curves` in x and z, 10 thick.
fn sheet(curves: &[Curve2]) -> Solid {
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Z,
    };
    prism(&plane, &regions(&find_loops(curves, 1e-9)), 0.0, 10.0).0
}

/// A quarter circle of radius 100, 10 by 10: it leaves the origin along x and ends at
/// (100, 0, 100) along z.
fn quarter() -> Solid {
    let at = DVec2::new;
    let arc = |radius: f64| Curve2::Arc {
        center: at(0.0, 100.0),
        start: at(0.0, 100.0 - radius),
        end: at(radius, 100.0),
    };
    let line = |a, b| Curve2::Line { a, b };
    sheet(&[
        arc(105.0),
        line(at(105.0, 100.0), at(95.0, 100.0)),
        arc(95.0),
        line(at(0.0, 5.0), at(0.0, -5.0)),
    ])
}

/// How the end at (100, 0, 100) moves, from the corners drawn there.
fn moved(r: &BarsResult) -> DVec3 {
    let all = r.field.nodes.iter().zip(&r.field.displacement);
    let own: Vec<DVec3> = all
        .filter(|(x, _)| (x.z - 100.0).abs() < 0.4)
        .map(|(_, u)| *u)
        .collect();
    assert!(!own.is_empty());
    own.iter().sum::<DVec3>() / own.len() as f64
}

#[test]
fn a_quarter_circle_is_a_bar() {
    let s = quarter();
    let b = shape(&s);
    assert!(!b.is_even());
    near("the length", b.length(), 100.0 * FRAC_PI_2, 1e-3);
    near("the area", b.section.area, 100.0, 1e-6);
    let far = end_at(&b, DVec3::new(100.0, -5.0, 100.0));
    let mut p = part(&s, &b, &[1 - far]);
    let mut pulled = |f: DVec3| {
        p.loads = force(&b, far, f * 100.0);
        solved(&[p.clone()], &[]).unwrap()
    };
    let r = pulled(DVec3::X);
    let u = moved(&r);
    near("x by a force along x", u.x, 0.450_339_8, 0.005);
    near("z by a force along x", u.z, -0.286_219, 0.005);
    // On the inside of the bend: 60 MPa times 1.0344, and 1 MPa of tension.
    let worst = r.bars[0].worst().unwrap().von_mises;
    near("the stress at the root", worst, 63.06, 0.01);
    near("z", moved(&pulled(DVec3::Z)).z, 0.205_080_6, 0.005);
    near("y", moved(&pulled(DVec3::Y)).y, 0.764_270_7, 0.005);
}

/// 10 wide, 40 high at the held end and 20 at the other.
#[test]
fn a_tapered_bar_bends_as_by_hand() {
    let s = sheet(&polyline(&[
        [0.0, -20.0],
        [1000.0, -10.0],
        [1000.0, 10.0],
        [0.0, 20.0],
    ]));
    let b = shape(&s);
    near("the length", b.length(), 1000.0, 1e-6);
    assert!(b.notes.iter().any(|n| n.contains("changes along it")));
    let far = end_at(&b, DVec3::X * 1000.0);
    let mut p = part(&s, &b, &[1 - far]);
    p.loads = force(&b, far, DVec3::NEG_Z * 100.0);
    let r = solved(&[p], &[]).unwrap();
    near(
        "the sag",
        r.field.max_displacement.value,
        4.872_804_85,
        0.003,
    );
}

/// Two bars of 500 one after the other, held at the far ends, 1000 N where they meet.
#[test]
fn a_hinge_between_two_bars() {
    let one = block(500.0, 10.0, 20.0);
    let two = one.transformed(&Transform::translation(DVec3::X * 500.0));
    let (a, b) = (shape(&one), shape(&two));
    let middle = DVec3::new(500.0, 5.0, 10.0);
    let (ea, eb) = (end_at(&a, middle), end_at(&b, middle));
    let weld = Weld {
        name: "weld".into(),
        bodies: [0, 1],
        faces: [a.end_faces[ea].clone(), b.end_faces[eb].clone()],
        gap: 0.0,
    };
    let mut first = part(&one, &a, &[1 - ea]);
    first.loads = force(&a, ea, DVec3::NEG_Z * 1000.0);
    let second = part(&two, &b, &[1 - eb]);
    let sag = |hinge: Option<(LetGo, f64)>| {
        let mut second = second.clone();
        second.hinges = hinge
            .into_iter()
            .map(|(lets, stiffness)| EndHinge {
                name: "End Hinge.1".into(),
                faces: b.end_faces[eb].clone(),
                lets,
                stiffness,
            })
            .collect();
        let parts = [first.clone(), second];
        let r = solved(&parts, std::slice::from_ref(&weld)).unwrap();
        r.field.max_displacement.value
    };
    near("the stiff joint", sag(None), 3.738_809_5, 0.002);
    let free = 14.899_523_8;
    near(
        "a pin",
        sag(Some((LetGo::About(DVec3::Y), 0.0))),
        free,
        0.002,
    );
    near(
        "bending let go",
        sag(Some((LetGo::Bends, 0.0))),
        free,
        0.002,
    );
    for (by, want) in [(0.1, 13.039_405), (1.0, 7.459_048), (10.0, 4.270_272)] {
        let soft = Some((LetGo::About(DVec3::Y), by * BENDING / 500.0));
        near("a soft joint", sag(soft), want, 0.002);
    }
}

/// Both ends of a held bar bend freely: it lies on two supports. With balls at both it
/// would spin.
#[test]
fn a_bar_on_two_pins() {
    let s = block(500.0, 10.0, 20.0);
    let b = shape(&s);
    let mut p = part(&s, &b, &[0, 1]);
    let top = plane_face(&s, [200.0, 5.0, 20.0], [0.0, 0.0, 1.0]);
    p.loads = vec![Load {
        action: Action::Pressure(0.1),
        faces: vec![top],
    }];
    let all = [0, 1].map(|e| b.end_faces[e].clone()).concat();
    let hinge = |lets, faces: &[usize]| EndHinge {
        name: "End Hinge.1".into(),
        faces: faces.to_vec(),
        lets,
        stiffness: 0.0,
    };
    p.hinges = vec![hinge(LetGo::Bends, &all)];
    let r = solved(&[p.clone()], &[]).unwrap();
    let l = 500.0f64;
    let want = 5.0 * l.powi(4) / (384.0 * BENDING) + l * l / (8.0 * SHEARING);
    near("the sag", r.field.max_displacement.value, want, 0.01);
    assert!(r.field.reactions[0].moment.length() < 1.0);
    p.hinges = vec![hinge(LetGo::Ball, &all)];
    let why = solved(&[p.clone()], &[]).unwrap_err().to_string();
    assert!(why.contains("its own line"), "{why}");
    // Not on a side, and not where nothing is.
    p.hinges = vec![hinge(LetGo::Ball, &[top])];
    assert!(solved(&[p.clone()], &[]).is_err());
    p.restraints = clamp(&b, &[0]);
    p.hinges = vec![hinge(LetGo::Ball, &b.end_faces[1])];
    let why = solved(&[p], &[]).unwrap_err().to_string();
    assert!(why.contains("neither joined nor held"), "{why}");
}

/// Two strips, 10 by 1, bonded over their whole length and heated by 100 K bow.
#[test]
fn two_metals_bow_when_heated() {
    let low = block(100.0, 10.0, 1.0);
    let high = low.transformed(&Transform::translation(DVec3::Z));
    let (a, b) = (shape(&low), shape(&high));
    let weld = Weld {
        name: "bond".into(),
        bodies: [0, 1],
        faces: [
            vec![plane_face(&low, [50.0, 5.0, 1.0], [0.0, 0.0, 1.0])],
            vec![plane_face(&high, [50.0, 5.0, 1.0], [0.0, 0.0, -1.0])],
        ],
        gap: 0.0,
    };
    fn strip<'a>(solid: &'a Solid, shape: &'a BarShape, young: f64, expansion: f64) -> BarPart<'a> {
        let mut p = part(solid, shape, &[end_at(shape, DVec3::ZERO)]);
        p.material.young = young;
        p.loads = vec![Load {
            action: Action::Heat {
                rise: 100.0,
                expansion,
            },
            faces: Vec::new(),
        }];
        p
    }
    let parts = [
        strip(&low, &a, 210_000.0, 12e-6),
        strip(&high, &b, 70_000.0, 23e-6),
    ];
    let r = solved(&parts, &[weld]).unwrap();
    let down = r.field.displacement.iter().map(|u| -u.z);
    // The side that grows more is outside: it bends down.
    near("the end", down.fold(0.0, f64::max), 3.807_692_3, 0.002);
}

/// An angle of 40 by 30 by 3 with sharp corners.
#[test]
fn an_angle_has_the_values_of_its_corners() {
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
    };
    let curves = polyline(&[
        [0.0, 0.0],
        [40.0, 0.0],
        [40.0, 3.0],
        [3.0, 3.0],
        [3.0, 30.0],
        [0.0, 30.0],
    ]);
    let s = prism(&plane, &regions(&find_loops(&curves, 1e-9)), 0.0, 400.0).0;
    let b = shape(&s);
    near("the area", b.section.area, 201.0, 1e-7);
    let [p, q] = b.section.second;
    near("the larger moment", p.max(q), 40_061.79, 1e-5);
    near("the smaller moment", p.min(q), 8_440.90, 1e-5);
    assert!((b.ends[0].x - 12.544_776_1).abs() < 1e-6);
    assert!((b.ends[0].y - 7.544_776_1).abs() < 1e-6);
}

/// The section given takes the place of the drawn one, turned and beside the line.
#[test]
fn a_given_section_counts() {
    use kangal_analysis::thin::frame::Profile;
    let s = block(500.0, 10.0, 20.0);
    let drawn = shape(&s);
    let flat = Profile::Bar {
        height: 20.0,
        width: 10.0,
    };
    let far = end_at(&drawn, DVec3::X * 500.0);
    let sag = |b: &BarShape| {
        let mut p = part(&s, b, &[1 - far]);
        p.loads = force(b, far, DVec3::NEG_Z * 100.0);
        solved(&[p], &[]).unwrap().field.max_displacement.value
    };
    let given = |turned| (drawn.clone()).given(flat.section().unwrap(), turned, [0.0; 2]);
    near("the same section", sag(&given(0.0)), sag(&drawn), 1e-3);
    let lying = 100.0 * 500f64.powi(3) / (3.0 * 0.25 * BENDING) + 100.0 * 500.0 / SHEARING;
    near(
        "the section on its side",
        sag(&given(FRAC_PI_2)),
        lying,
        0.003,
    );
}

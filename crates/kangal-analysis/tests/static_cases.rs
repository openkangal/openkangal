// SPDX-License-Identifier: AGPL-3.0-or-later
//! Static cases against closed-form values: a loaded L bracket held by
//! its screw holes, a tilted bar in tension, a tube under pressure; and
//! what is refused (docs/design/analysis-document.md, "Checks").

#[path = "../../kangal-volmesh/tests/common/mod.rs"]
mod common;

use common::*;
use glam::DVec3;
use kangal_analysis::*;
use kangal_geom::brep::Solid;
use kangal_geom::geom::Frame;
use std::cell::Cell;

const STEEL: Material = Material {
    young: 210_000.0,
    poisson: 0.3,
};

fn run(case: &StaticCase) -> Result<StaticResult, AnalysisError> {
    let mut stages = Vec::new();
    let out = compute(
        case,
        &mut Watch {
            stage: &mut |s| {
                stages.push(s);
                true
            },
            stopped: || false,
        },
    );
    if let Ok(r) = &out {
        assert_eq!(stages, Stage::ALL);
        println!(
            "{} nodes, {} elements, u {:.6e} at {}, von Mises {:.4} at {}, energy {:.6e}, applied {}, reaction {}",
            r.nodes.len(), r.elements, r.max_displacement.value, r.max_displacement.at,
            r.max_von_mises.value, r.max_von_mises.at, r.energy, r.applied, r.reaction
        );
        assert_eq!(r.nodes.len(), r.displacement.len());
        assert_eq!(r.nodes.len(), r.von_mises.len());
        assert!(!r.skin.is_empty());
    }
    out
}

fn case(solid: &Solid, size: f64) -> StaticCase<'_> {
    StaticCase {
        solid,
        material: STEEL,
        mesh: MeshSpec::of_size(size),
        restraints: Vec::new(),
        loads: Vec::new(),
    }
}

fn clamp(faces: Vec<usize>) -> Restraint {
    Restraint {
        hold: Hold::Clamp,
        faces,
        narrow: Vec::new(),
    }
}

fn slider(face: usize) -> Restraint {
    Restraint {
        hold: Hold::Slide,
        faces: vec![face],
        narrow: Vec::new(),
    }
}

fn pressure(p: f64, faces: Vec<usize>) -> Load {
    Load {
        action: Action::Pressure(p),
        faces,
    }
}

/// The L bracket held at its two plate holes, 1 MPa on the outside of the
/// wall. Reference by beam theory, both legs 40 wide and 8 thick: the wall
/// is a cantilever of height `h` under `q = 40 N/mm`, and the plate between
/// the corner and the holes, `a` long, turns the corner under the constant
/// moment of the pressure. The top moves `q h^4 / 8EI + (M a / EI) h`.
/// The corner fillet and the holes leave `h` and `a` open, so the value
/// must lie between the stiffest reading (from the fillet's ends to the
/// near side of the holes, bending as a wide plate) and the softest one
/// (from middle plane to middle plane, to the far side of the holes).
#[test]
fn an_l_bracket_bends_as_beam_theory_says() {
    let s = bracket();
    let mut c = case(&s, 4.0);
    c.restraints = vec![clamp(cylinder_faces(&s, 4.0))];
    c.loads = vec![pressure(
        1.0,
        vec![plane_face(&s, [0.0, -20.0, 40.0], [-1.0, 0.0, 0.0])],
    )];
    let r = run(&c).unwrap();
    let (q, i) = (40.0, 40.0 * 8f64.powi(3) / 12.0);
    let top = |h: f64, a: f64, e: f64| {
        let moment = q * (44f64.powi(2) - 4f64.powi(2)) / 2.0;
        (q * h.powi(4) / 8.0 + moment * a * h) / (e * i)
    };
    let low = top(35.0, 23.0, STEEL.young / (1.0 - 0.09));
    let high = top(44.0, 40.0, STEEL.young);
    let got = r.max_displacement.value;
    println!("bracket: {low:.5} < {got:.5} < {high:.5}");
    assert!(low < got && got < high);
    // At the top of the wall.
    assert!(r.max_displacement.at.z > 47.9);
    // The wall is 48 by 40, less the hole of radius 5.
    let force = 48.0 * 40.0 - 25.0 * std::f64::consts::PI;
    assert!(r.applied.distance(DVec3::X * force) < 0.01 * force);
    assert!(r.applied.distance(-r.reaction) < 1e-6 * force);
    assert!(r.energy > 0.0);
}

/// A bracket: a plate 60 by 50 by 8 and a wall
/// 8 thick up to z = 80, inner fillet 6, two through holes of diameter 9 in
/// the wall at z = 40. Held by the hole walls, 0.5 MPa down on the plate's
/// top.
fn wall_bracket() -> Solid {
    let mut s = {
        let plane = kangal_geom::geom::Plane {
            origin: DVec3::new(0.0, 50.0, 0.0),
            x: DVec3::X,
            y: DVec3::Z,
        };
        let profile = polyline(&[
            [0.0, 0.0],
            [60.0, 0.0],
            [60.0, 8.0],
            [8.0, 8.0],
            [8.0, 80.0],
            [0.0, 80.0],
        ]);
        let loops = kangal_geom::profile::find_loops(&profile, 1e-9);
        let regions = kangal_geom::profile::regions(&loops);
        let (prism, _) = kangal_geom::prism::prism(&plane, &regions, 0.0, 50.0);
        let inner = |p: DVec3| (p.x - 8.0).abs() < 1e-9 && (p.z - 8.0).abs() < 1e-9;
        let edge = (prism.edges.iter())
            .position(|e| inner(prism.vertices[e.start]) && inner(prism.vertices[e.end]))
            .expect("the inner edge");
        kangal_kernel::fillet::fillet(&prism, &[edge], 6.0)
            .unwrap_or_else(|e| panic!("fillet: {e:?}"))
            .solid
    };
    for y in [12.5, 37.5] {
        let f = Frame::new(DVec3::new(-1.0, y, 40.0), DVec3::X, DVec3::Y).unwrap();
        let hole = kangal_geom::primitive::make_cylinder(&f, 4.5, 10.0).unwrap();
        s = subtract(&s, &hole);
    }
    s
}

/// The plate is a cantilever under 1150 N, spread over the 46 mm beyond the
/// fillet, and the wall between the corner and the holes turns under the
/// load's moment. As for the other bracket the fillet and the holes leave
/// the two lengths open, so the value lies between two readings.
#[test]
fn a_wall_bracket_bends_as_beam_theory_says() {
    let s = wall_bracket();
    let mut values = Vec::new();
    for size in [8.0, 4.0] {
        let mut c = case(&s, size);
        c.restraints = vec![clamp(cylinder_faces(&s, 4.5))];
        c.loads = vec![pressure(
            0.5,
            vec![plane_face(&s, [40.0, 25.0, 8.0], [0.0, 0.0, 1.0])],
        )];
        let r = run(&c).unwrap();
        assert!(r.applied.distance(DVec3::new(0.0, 0.0, -1150.0)) < 0.5);
        assert!(r.max_displacement.at.x > 59.9);
        values.push(r.max_displacement.value);
    }
    let i = 50.0 * 8f64.powi(3) / 12.0;
    // The arm `l` of the plate, the length `a` of the wall that bends.
    let tip = |l: f64, a: f64, e: f64| {
        let moment = 1150.0 * (l - 23.0);
        let plate = 1150.0 * (l - 23.0).powi(2) * (3.0 * l - (l - 23.0)) / 6.0;
        (plate + moment * a * l) / (e * i)
    };
    let low = tip(46.0, 21.5, STEEL.young / (1.0 - 0.09));
    let high = tip(56.0, 40.5, STEEL.young);
    println!("wall bracket: {low:.5} < {values:?} < {high:.5}");
    assert!(values.iter().all(|v| low < *v && *v < high));
    assert!(rel(values[0], values[1]) < 0.03);
}

/// A slender L, both legs 5 by 5: a column 80 high to the middle of the
/// arm, clamped at its foot, and an arm reaching 100 from the middle of
/// the column, 0.1 MPa on the whole top. Beam theory leaves nothing open
/// here: the arm bends as a cantilever, the column under the constant
/// moment of the load turns and shifts it. The corner block and the shear
/// it leaves out are of the order of thickness over length, so 3 %.
#[test]
fn a_slender_l_frame_matches_the_hand_value() {
    let whole = block(102.5, 5.0, 82.5);
    let f = Frame::new(DVec3::new(5.0, -1.0, -1.0), DVec3::Z, DVec3::X).unwrap();
    let under = kangal_geom::primitive::make_box(&f, 100.0, 7.0, 78.5).unwrap();
    let cut = kangal_geom::boolean::subtract(&whole, &under).unwrap();
    let s = cut.solid().unwrap().clone();
    let mut c = case(&s, 2.5);
    c.restraints = vec![clamp(vec![plane_face(
        &s,
        [2.5, 2.5, 0.0],
        [0.0, 0.0, -1.0],
    )])];
    c.loads = vec![pressure(
        0.1,
        vec![plane_face(&s, [50.0, 2.5, 82.5], [0.0, 0.0, 1.0])],
    )];
    let r = run(&c).unwrap();
    let ei = STEEL.young * 5f64.powi(4) / 12.0;
    let (q, l, h) = (0.5, 100.0f64, 80.0);
    let moment = q * (l * l - 2.5 * 2.5) / 2.0;
    let down = q * l.powi(4) / (8.0 * ei) + moment * h * l / ei;
    let aside = moment * h * h / (2.0 * ei);
    let want = down.hypot(aside);
    let got = r.max_displacement.value;
    println!(
        "L frame: {got:.5}, by hand {want:.5}, {:.4}",
        rel(got, want)
    );
    assert!(rel(got, want) < 0.03);
    assert!(r.max_displacement.at.x > 102.4);
}

/// Half the size changes the bracket's displacement by less than 1 %, and
/// a finer face makes more elements.
#[test]
fn the_proposed_size_is_fine_enough_and_a_local_size_refines() {
    let s = bracket();
    let wall = plane_face(&s, [0.0, -20.0, 40.0], [-1.0, 0.0, 0.0]);
    let holes = cylinder_faces(&s, 4.0);
    let mut results = Vec::new();
    let proposed = MeshSpec::of(&s);
    assert!((proposed.size - 3.8).abs() < 1e-9, "{proposed:?}");
    let local = MeshSpec {
        local_sizes: vec![(holes[0], 1.0)],
        ..proposed.clone()
    };
    for mesh in [proposed, local, MeshSpec::of_size(2.5)] {
        let mut c = case(&s, 1.0);
        c.mesh = mesh;
        c.restraints = vec![clamp(holes.clone())];
        c.loads = vec![pressure(1.0, vec![wall])];
        results.push(run(&c).unwrap());
    }
    assert!(results[1].elements > results[0].elements);
    let u: Vec<f64> = results.iter().map(|r| r.max_displacement.value).collect();
    assert!(rel(u[0], u[2]) < 0.01, "{u:?}");
    assert!(rel(u[1], u[2]) < 0.01, "{u:?}");
}

/// A bar in a tilted position, pulled by a force on one end, sliding on
/// three of its faces, none of them across a global axis: uniform stress
/// `F/A`, elongation `F L / (E A)` and contraction by Poisson's ratio,
/// exactly.
#[test]
fn sliders_hold_a_tilted_bar_without_disturbing_it() {
    let axis = DVec3::new(2.0, 1.0, 0.7).normalize();
    let across = axis.cross(DVec3::Z).normalize();
    let frame = Frame::new(DVec3::new(5.0, -3.0, 2.0), axis, across).unwrap();
    let (a, b, l) = (12.0, 8.0, 40.0);
    let s = kangal_geom::primitive::make_box(&frame, a, b, l).unwrap();
    let facing = |n: DVec3| {
        (0..s.faces.len())
            .find(|&f| {
                let face = &s.faces[f];
                face.normal(glam::DVec2::ZERO).dot(n) > 0.999
            })
            .unwrap()
    };
    let mut c = case(&s, 5.0);
    c.restraints = [-axis, -frame.x, -frame.y]
        .into_iter()
        .map(|n| slider(facing(n)))
        .collect();
    let force = 9600.0;
    c.loads = vec![Load {
        action: Action::Force(axis * force),
        faces: vec![facing(axis)],
    }];
    let r = run(&c).unwrap();
    let stress = force / (a * b);
    let strain = stress / STEEL.young;
    for (p, u) in r.nodes.iter().zip(&r.displacement) {
        let d = *p - frame.origin;
        let want = axis * (strain * d.dot(axis))
            - frame.x * (0.3 * strain * d.dot(frame.x))
            - frame.y * (0.3 * strain * d.dot(frame.y));
        assert!(u.distance(want) < 1e-6 * strain * l, "{u} {want}");
    }
    assert!(r.von_mises.iter().all(|s| rel(*s, stress) < 1e-6));
    let energy = 0.5 * force * strain * l;
    assert!(rel(r.energy, energy) < 1e-6);
    assert!(r.applied.distance(-r.reaction) < 1e-6 * force);
}

/// A quarter of a tube, inner radius 10, outer 20, under 50 MPa inside,
/// free ends. Lamé: the bore grows by
/// `p a / (E (b^2 - a^2)) ((1 - nu) a^2 + (1 + nu) b^2)`, the von Mises
/// stress there is `p sqrt(3 b^4 + a^4) / (b^2 - a^2)`.
#[test]
fn a_tube_under_pressure_follows_lame() {
    let (a, b, l, p) = (10.0, 20.0, 15.0, 50.0);
    let f = |z| Frame::new(DVec3::Z * z, DVec3::Z, DVec3::X).unwrap();
    let outer = kangal_geom::primitive::make_cylinder(&f(0.0), b, l).unwrap();
    let bore = kangal_geom::primitive::make_cylinder(&f(-1.0), a, l + 2.0).unwrap();
    let corner = kangal_geom::primitive::make_box(&f(-1.0), 30.0, 30.0, l + 2.0).unwrap();
    let solid = |r: Option<&Solid>| r.expect("a solid").clone();
    let tube = solid(
        kangal_geom::boolean::subtract(&outer, &bore)
            .unwrap()
            .solid(),
    );
    let quarter = solid(
        kangal_geom::boolean::intersect(&tube, &corner)
            .unwrap()
            .solid(),
    );
    let mut c = case(&quarter, 3.0);
    c.restraints = vec![
        slider(plane_face(&quarter, [0.0, 15.0, 7.0], [-1.0, 0.0, 0.0])),
        slider(plane_face(&quarter, [15.0, 0.0, 7.0], [0.0, -1.0, 0.0])),
        slider(plane_face(&quarter, [11.0, 11.0, 0.0], [0.0, 0.0, -1.0])),
    ];
    c.loads = vec![pressure(p, cylinder_faces(&quarter, a))];
    let r = run(&c).unwrap();
    let ring = b * b - a * a;
    let want = p * a / (STEEL.young * ring) * (0.7 * a * a + 1.3 * b * b);
    let stress = p * (3.0 * b.powi(4) + a.powi(4)).sqrt() / ring;
    let mut seen = 0;
    for ((n, u), s) in r.nodes.iter().zip(&r.displacement).zip(&r.von_mises) {
        let radial = DVec3::new(n.x, n.y, 0.0);
        if (radial.length() - a).abs() < 1e-6 {
            seen += 1;
            assert!(rel(u.dot(radial / a), want) < 0.01, "{n} {u} {want}");
            assert!(rel(*s, stress) < 0.08, "{n} {s} {stress}");
        }
    }
    assert!(seen > 10);
}

/// A slider on a curved face lets the part turn about its axis and slide
/// along it; what is left free is counted before any meshing.
#[test]
fn a_part_that_can_move_is_refused_with_the_motions_left() {
    let s = bracket();
    let hole = cylinder_faces(&s, 4.0)[0];
    let plate = plane_face(&s, [30.0, -20.0, 0.0], [0.0, 0.0, -1.0]);
    assert_eq!(free_motions(&s, &[]), 6);
    assert_eq!(free_motions(&s, &[slider(plate)]), 3);
    assert_eq!(free_motions(&s, &[slider(hole)]), 2);
    assert_eq!(free_motions(&s, &[slider(hole), slider(plate)]), 1);
    assert_eq!(free_motions(&s, &[clamp(vec![hole])]), 0);

    let touched = Cell::new(false);
    let mut c = case(&s, 4.0);
    c.restraints = vec![slider(plate)];
    c.loads = vec![pressure(1.0, vec![plate])];
    let out = compute(
        &c,
        &mut Watch {
            stage: &mut |_| {
                touched.set(true);
                true
            },
            stopped: || false,
        },
    );
    assert_eq!(out.unwrap_err(), AnalysisError::FreeToMove(3));
    assert!(!touched.get(), "refused before meshing");
}

/// A zero load gives a zero result, not an error; bad values are refused.
#[test]
fn a_zero_load_gives_zero_and_bad_values_are_refused() {
    let s = block(20.0, 10.0, 10.0);
    let x0 = plane_face(&s, [0.0, 5.0, 5.0], [-1.0, 0.0, 0.0]);
    let x1 = plane_face(&s, [20.0, 5.0, 5.0], [1.0, 0.0, 0.0]);
    let mut c = case(&s, 5.0);
    c.restraints = vec![clamp(vec![x0])];
    c.loads = vec![pressure(0.0, vec![x1])];
    let r = run(&c).unwrap();
    assert_eq!(r.max_displacement.value, 0.0);
    assert_eq!(r.energy, 0.0);

    c.loads = vec![pressure(1.0, vec![99])];
    assert!(matches!(run(&c), Err(AnalysisError::BadInput(_))));
    c.loads = vec![pressure(f64::NAN, vec![x1])];
    assert!(matches!(run(&c), Err(AnalysisError::BadInput(_))));
    c.loads.clear();
    c.mesh.size = 0.0;
    assert!(matches!(run(&c), Err(AnalysisError::BadInput(_))));
    c.mesh.size = 5.0;
    c.material.poisson = 0.5;
    assert!(matches!(run(&c), Err(AnalysisError::BadInput(_))));
    c.material = STEEL;
    c.mesh.size = 0.05;
    let e = run(&c).unwrap_err();
    assert_eq!(
        e,
        AnalysisError::Mesh(MeshError::TooManyNodes(MAX_CORNER_NODES))
    );
}

/// Cancel ends the computation at a stage and inside the mesher.
#[test]
fn cancel_stops_at_a_stage_and_inside_the_mesher() {
    thread_local! { static ASKED: Cell<u32> = const { Cell::new(0) }; }
    let s = bracket();
    let mut c = case(&s, 3.0);
    c.restraints = vec![clamp(cylinder_faces(&s, 4.0))];
    let stop_at = |stage| {
        compute(
            &c,
            &mut Watch {
                stage: &mut |s| s != stage,
                stopped: || false,
            },
        )
        .unwrap_err()
    };
    for stage in Stage::ALL {
        assert_eq!(stop_at(stage), AnalysisError::Stopped);
    }
    // Asked once before the mesh starts, then inside it.
    let mut stages = Vec::new();
    let out = compute(
        &c,
        &mut Watch {
            stage: &mut |s| {
                stages.push(s);
                true
            },
            stopped: || ASKED.with(|a| a.replace(a.get() + 1) >= 3),
        },
    );
    assert_eq!(out.unwrap_err(), AnalysisError::Stopped);
    assert_eq!(stages, [Stage::Mesh]);
}

/// The skin faces outwards and closes: its signed volume is the part's.
#[test]
fn the_skin_of_the_result_encloses_the_part() {
    let s = bracket();
    let mut c = case(&s, 5.0);
    c.restraints = vec![clamp(cylinder_faces(&s, 4.0))];
    let r = run(&c).unwrap();
    let volume: f64 = r
        .skin
        .iter()
        .map(|t| {
            let p = t.map(|n| r.nodes[n as usize]);
            p[0].dot(p[1].cross(p[2])) / 6.0
        })
        .sum();
    let want = kangal_geom::tess::tessellate(&s).volume();
    assert!(rel(volume, want) < 0.005, "{volume} {want}");
}

/// Above `DIRECT_CORNER_NODES` a parabolic mesh is solved by iteration: the
/// cantilever of docs/design/analysis-behaviour.md with a size that gives
/// about 40,000 corner nodes, against its converged deflection. (Some
/// minutes in a debug build, most of them in the mesher.)
#[test]
#[ignore = "long: a mesh above the limit of the factorisation"]
fn a_mesh_above_the_direct_limit_is_solved_by_iteration() {
    let s = block(200.0, 20.0, 10.0);
    let mut c = case(&s, 1.3);
    c.material = Material {
        young: 200_000.0,
        poisson: 0.266,
    };
    c.restraints = vec![clamp(vec![plane_face(
        &s,
        [0.0, 10.0, 5.0],
        [-1.0, 0.0, 0.0],
    )])];
    c.loads = vec![Load {
        action: Action::Force(DVec3::new(0.0, 0.0, -200.0)),
        faces: vec![plane_face(&s, [200.0, 10.0, 5.0], [1.0, 0.0, 0.0])],
    }];
    let r = run(&c).unwrap();
    // A parabolic mesh has less than nine nodes per corner node.
    assert!(r.nodes.len() > 9 * DIRECT_CORNER_NODES, "{}", r.nodes.len());
    assert!(rel(r.max_displacement.value, 1.595) < 0.005);
    assert!(rel(r.energy, 159.4) < 0.005);
    assert!(r.applied.distance(-r.reaction) < 1e-4 * 200.0);
}

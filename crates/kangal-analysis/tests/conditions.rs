// SPDX-License-Identifier: AGPL-3.0-or-later
//! The restraints, loads and mesh settings beyond the first ones against
//! statics and closed forms, on a bracket, a shaft and slender bars
//! (docs/design/analysis-options.md, "Checks").

#[path = "../../kangal-volmesh/tests/common/mod.rs"]
mod common;

use common::*;
use glam::DVec3;
use kangal_analysis::*;
use kangal_geom::brep::Solid;
use kangal_geom::geom::Frame;
use kangal_geom::surface::Surface;

const STEEL: Material = Material {
    young: 210_000.0,
    poisson: 0.3,
};
const DENSITY: f64 = 7850.0;

fn run(case: &StaticCase) -> Result<StaticResult, AnalysisError> {
    compute(case, &mut watch(&mut |_| true))
}

fn watch(stage: &mut dyn FnMut(Stage) -> bool) -> Watch<'_> {
    Watch {
        stage,
        stopped: || false,
    }
}

fn case(solid: &Solid, size: f64, hold: Vec<Restraint>, loads: Vec<Load>) -> StaticCase<'_> {
    StaticCase {
        solid,
        material: STEEL,
        mesh: MeshSpec::of_size(size),
        restraints: hold,
        loads,
    }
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

/// A bar along X, 60 by 12 by 8, and its faces at x = 0 and x = 60.
fn bar() -> (Solid, usize, usize) {
    let s = block(60.0, 12.0, 8.0);
    let (lo, hi) = (s.vertices.iter()).fold((s.vertices[0], s.vertices[0]), |(l, h), v| {
        (l.min(*v), h.max(*v))
    });
    let left = plane_face(&s, lo.to_array(), [-1.0, 0.0, 0.0]);
    let right = plane_face(&s, hi.to_array(), [1.0, 0.0, 0.0]);
    (s, left, right)
}

fn near(got: f64, want: f64, part: f64) {
    let off = (got - want).abs();
    assert!(off <= part * want.abs().max(1e-12), "{got} for {want}");
}

/// Loads and reactions balance, in force and in moment about the origin
/// (moments only when the loads' moment is given).
fn balances(r: &StaticResult, moment: Option<DVec3>) {
    let size = r.applied.length().max(1.0);
    assert!((r.applied + r.reaction).length() < 1e-5 * size, "{r:?}");
    let sum: DVec3 = r.reactions.iter().map(|x| x.force).sum();
    assert!((sum - r.reaction).length() < 1e-9 * size);
    if let Some(m) = moment {
        let held: DVec3 = r
            .reactions
            .iter()
            .map(|x| x.moment + x.at.cross(x.force))
            .sum();
        assert!(
            (held + m).length() < 1e-4 * m.length().max(size),
            "{held} {m}"
        );
    }
}

/// Directions that are all zero are a clamp, a slider square to X is the
/// direction X: the same equations, so the same answer.
#[test]
fn held_directions_are_the_clamp_and_the_slider_they_describe() {
    let s = bracket();
    let holes = cylinder_faces(&s, 4.0);
    let wall = plane_face(&s, [0.0, -20.0, 40.0], [-1.0, 0.0, 0.0]);
    let push = || vec![load(Action::Pressure(1.0), vec![wall])];
    let clamp = run(&case(
        &s,
        5.0,
        vec![hold(Hold::Clamp, holes.clone())],
        push(),
    ))
    .unwrap();
    let all = Hold::Directions {
        axes: Axes::Part,
        values: [Some(0.0); 3],
    };
    let same = run(&case(&s, 5.0, vec![hold(all, holes)], push())).unwrap();
    near(
        same.max_displacement.value,
        clamp.max_displacement.value,
        1e-6,
    );
    near(same.energy, clamp.energy, 1e-6);
    balances(&same, None);
}

/// A bar stretched by moving its end: `sigma = E d / L`, and the ends carry
/// `sigma A` against each other. Nothing else loads it.
#[test]
fn an_end_moved_by_a_known_amount_stretches_the_bar() {
    let (s, left, right) = bar();
    let free_across = |x: f64| Hold::Directions {
        axes: Axes::Part,
        values: [Some(x), None, None],
    };
    let bottom = plane_face(&s, s.vertices[0].to_array(), [0.0, 0.0, -1.0]);
    let side = plane_face(&s, s.vertices[0].to_array(), [0.0, -1.0, 0.0]);
    let restraints = vec![
        hold(free_across(0.0), vec![left]),
        hold(free_across(0.03), vec![right]),
        hold(Hold::Slide, vec![bottom]),
        hold(Hold::Slide, vec![side]),
    ];
    let r = run(&case(&s, 5.0, restraints, Vec::new())).unwrap();
    let stress = STEEL.young * 0.03 / 60.0;
    near(r.max_von_mises.value, stress, 1e-6);
    near(r.reactions[1].force.x, stress * 96.0, 1e-6);
    near(r.reactions[0].force.x, -stress * 96.0, 1e-6);
    near(r.energy, 0.5 * stress * 96.0 * 0.03, 1e-6);
    assert!(r.applied.length() < 1e-9);
    // An even stress has no error to find.
    assert!(r.error.unwrap() < 1e-3);
}

/// On a bed of stiffness `k` a bar pressed at the other end sinks as a
/// whole by `p / k` before it is squeezed by `p L / E`.
#[test]
fn an_elastic_support_gives_way_by_the_pressure_over_its_stiffness() {
    let (s, left, right) = bar();
    let bed = Hold::Elastic {
        across: 50.0,
        along: 50.0,
    };
    let loads = vec![load(Action::NormalForce(960.0), vec![right])];
    let r = run(&case(&s, 5.0, vec![hold(bed, vec![left])], loads)).unwrap();
    let (p, k) = (960.0 / 96.0, 50.0);
    let wanted = p / k + p * 60.0 / STEEL.young;
    near(r.max_displacement.value, wanted, 0.01);
    near(r.reactions[0].force.x, 960.0, 1e-6);
    balances(&r, None);
    // The energy is that of the bar, not of the bed.
    near(r.energy, 0.5 * 960.0 * p * 60.0 / STEEL.young, 0.02);
}

/// The point a remote force acts at does not change the force, only the
/// moment the support carries.
#[test]
fn a_remote_force_and_moment_arrive_at_the_support() {
    let s = bracket();
    let holes = cylinder_faces(&s, 4.0);
    let wall = plane_face(&s, [0.0, -20.0, 40.0], [-1.0, 0.0, 0.0]);
    let (force, moment) = (DVec3::new(300.0, -120.0, 80.0), DVec3::new(2e3, 5e3, -1e3));
    let at = DVec3::new(-70.0, 15.0, 95.0);
    let far = Action::Remote {
        force,
        moment,
        at: Some(at),
        follows: false,
    };
    let clamp = vec![hold(Hold::Clamp, holes)];
    let r = run(&case(&s, 5.0, clamp, vec![load(far, vec![wall])])).unwrap();
    assert!(r.applied.distance(force) < 1e-6 * force.length());
    balances(&r, Some(moment + at.cross(force)));
}

/// A pin presses with the whole force, only on the half it lies on.
#[test]
fn a_bearing_load_has_its_force_and_no_moment_about_the_axis() {
    let s = bracket();
    let holes = cylinder_faces(&s, 4.0);
    // The rounding of the corner has the radius of the hole in the wall.
    let (hole, axis) = hole_along(&s, 5.0, DVec3::X);
    let pin = |force| Action::Bearing {
        force,
        point: axis.origin,
        direction: axis.z,
    };
    let force = axis.x * 500.0;
    let clamp = vec![hold(Hold::Clamp, holes)];
    let c = case(&s, 4.0, clamp.clone(), vec![load(pin(force), hole.clone())]);
    let r = run(&c).unwrap();
    assert!(r.applied.distance(force) < 1e-3 * 500.0);
    balances(&r, None);
    // What is along the axis does not count: of a slanting force the part
    // across is left, of one along the axis nothing.
    let slanting = pin(force + axis.z * 300.0);
    let c = case(&s, 4.0, clamp.clone(), vec![load(slanting, hole.clone())]);
    assert!(run(&c).unwrap().applied.distance(force) < 1e-3 * 500.0);
    let along = case(&s, 4.0, clamp, vec![load(pin(axis.z * 500.0), hole)]);
    assert!(run(&along).unwrap().applied.length() < 1e-9);
}

/// The faces of the holes of radius `r` along `direction`, and their axis.
fn hole_along(s: &Solid, r: f64, direction: DVec3) -> (Vec<usize>, Frame) {
    let frame = |f: &usize| match &s.faces[*f].surface {
        Surface::Cylinder(c) if c.frame.z.cross(direction).length() < 1e-9 => Some(c.frame),
        _ => None,
    };
    let mut faces = cylinder_faces(s, r);
    faces.retain(|f| frame(f).is_some());
    let axis = faces.first().and_then(frame).expect("the hole");
    (faces, axis)
}

/// The pin hole across a round shaft, whose rims are no circles, on the
/// coarsest meshes there are: a plain hole is never refused as uneven.
#[test]
fn a_pin_hole_across_a_shaft_takes_a_bearing_load_on_any_mesh() {
    let across = Frame::new(DVec3::new(55.0, 0.0, -15.0), DVec3::Z, DVec3::X).unwrap();
    let drill = kangal_geom::primitive::make_cylinder(&across, 2.0, 30.0).unwrap();
    let s = subtract(&shaft(), &drill);
    let (hole, axis) = hole_along(&s, 2.0, DVec3::Z);
    let end = plane_face(&s, [0.0; 3], [-1.0, 0.0, 0.0]);
    let force = DVec3::X * 300.0;
    let pin = Action::Bearing {
        force,
        point: axis.origin,
        direction: axis.z,
    };
    for (parabolic, around) in [
        (true, None),
        (true, Some(3)),
        (true, Some(5)),
        (true, Some(12)),
        (false, None),
        (false, Some(6)),
    ] {
        let clamp = vec![hold(Hold::Clamp, vec![end])];
        let mut c = case(&s, 8.0, clamp, vec![load(pin, hole.clone())]);
        c.mesh.parabolic = parabolic;
        c.mesh.detail.per_circle = around;
        let r = run(&c).unwrap_or_else(|e| panic!("{parabolic} {around:?}: {e}"));
        let off = r.applied.distance(force);
        println!(
            "{parabolic} {around:?}: {} elements, off by {off:e}",
            r.elements
        );
        assert!(off < 1e-6 * 300.0);
        balances(&r, None);
    }
}

/// Water up to half the height of a wall pushes with `rho g h² b / 2`.
#[test]
fn a_liquid_presses_only_below_its_surface() {
    let s = block(40.0, 10.0, 80.0);
    let low = (s.vertices.iter()).fold(s.vertices[0], |l, v| l.min(*v));
    let wet = plane_face(&s, low.to_array(), [0.0, -1.0, 0.0]);
    let floor = plane_face(&s, low.to_array(), [0.0, 0.0, -1.0]);
    let water = Action::Liquid {
        surface: low + DVec3::Z * 40.0,
        down: -DVec3::Z,
        density: 1000.0,
        pull: 9810.0,
    };
    let clamp = vec![hold(Hold::Clamp, vec![floor])];
    let r = run(&case(&s, 5.0, clamp, vec![load(water, vec![wet])])).unwrap();
    // 1000 kg/m³ times 9.81 m/s² is 9.81e-6 N/mm³.
    let wanted = 9.81e-6 * 40.0 * 40.0 / 2.0 * 40.0;
    near(r.applied.y, wanted, 0.01);
    assert!(r.applied.x.abs() + r.applied.z.abs() < 1e-9);
}

/// The weight and the pull of turning, by the volume and the centre of the
/// bracket, whatever its shape.
#[test]
fn the_loads_of_the_mass_are_those_of_a_point_at_its_centre() {
    let s = bracket();
    let holes = || vec![hold(Hold::Clamp, cylinder_faces(&s, 4.0))];
    let mass = brep_volume(&s) * DENSITY * 1e-9;
    let weight = Action::Gravity {
        pull: DVec3::new(0.0, 0.0, -9806.65),
        density: DENSITY,
    };
    let r = run(&case(&s, 5.0, holes(), vec![load(weight, Vec::new())])).unwrap();
    near(-r.applied.z, mass * 9.80665, 0.01);
    balances(&r, None);
    // About an axis far away the pull is nearly even: m w² R.
    let far = 1e5;
    let spin = Action::Spin {
        point: DVec3::X * -far,
        direction: DVec3::Z,
        speed: 2.0,
        spin_up: 0.0,
        density: DENSITY,
    };
    let r = run(&case(&s, 5.0, holes(), vec![load(spin, Vec::new())])).unwrap();
    near(r.applied.x, mass * 4.0 * far / 1000.0, 0.01);
}

/// A shaft free to grow has no stress when it gets warm, and grows by
/// `alpha dT L`: held only in what would let it fly away.
#[test]
fn a_part_that_can_expand_has_no_stress_from_heat() {
    let (s, left, _) = bar();
    let corner = s.vertices[0].to_array();
    let slides = vec![
        hold(Hold::Slide, vec![left]),
        hold(Hold::Slide, vec![plane_face(&s, corner, [0.0, 0.0, -1.0])]),
        hold(Hold::Slide, vec![plane_face(&s, corner, [0.0, -1.0, 0.0])]),
    ];
    let heat = Action::Heat {
        rise: 80.0,
        expansion: 1.2e-5,
    };
    let r = run(&case(&s, 5.0, slides, vec![load(heat, Vec::new())])).unwrap();
    let grown = 80.0 * 1.2e-5 * DVec3::new(60.0, 12.0, 8.0).length();
    near(r.max_displacement.value, grown, 1e-6);
    assert!(r.max_von_mises.value < 1e-4);
    assert!(r.energy.abs() < 1e-4, "{}", r.energy);
}

/// A bar that turns about its hole on a hinge is not held; with the turn
/// held it is.
#[test]
fn free_motions_are_counted_along_the_directions_held() {
    let s = shaft();
    let radius = (s.faces.iter())
        .find_map(|f| match &f.surface {
            Surface::Cylinder(c) => Some(c.radius),
            _ => None,
        })
        .unwrap();
    let round = cylinder_faces(&s, radius);
    let Surface::Cylinder(c) = s.faces[round[0]].surface.clone() else {
        unreachable!();
    };
    let frame = c.frame;
    let axes = Axes::Around {
        point: frame.origin,
        direction: frame.z,
    };
    let held = |values| {
        let r = hold(Hold::Directions { axes, values }, round.clone());
        free_motions(&s, &[r])
    };
    assert_eq!(held([Some(0.0), None, Some(0.0)]), 1);
    assert_eq!(held([Some(0.0), None, None]), 2);
    assert_eq!(held([Some(0.0), Some(0.0), Some(0.0)]), 0);
    assert_eq!(held([None, None, None]), 6);
}

/// Every pass has more elements where the error was, and the last one
/// reaches the target or is the last allowed.
#[test]
fn refinement_lowers_the_error_and_stops_at_the_target() {
    let s = bracket();
    let mut c = case(
        &s,
        10.0,
        vec![hold(Hold::Clamp, cylinder_faces(&s, 4.0))],
        vec![load(
            Action::Pressure(1.0),
            vec![plane_face(&s, [0.0, -20.0, 40.0], [-1.0, 0.0, 0.0])],
        )],
    );
    c.mesh.detail.min_size = Some(1.0);
    let mut go = |_| true;
    let first = mesh(&s, &c.mesh, &mut watch(&mut go)).unwrap();
    let want = Refine {
        target: 12.0,
        passes: 3,
        ..Refine::default()
    };
    let found = compute_refined(&first, &c, want, &mut watch(&mut go)).unwrap();
    let (r, passes, last) = (found.result, found.passes, found.mesh);
    println!("{passes:?}");
    assert!(passes.len() <= 3);
    let errors: Vec<f64> = passes.iter().map(|p| p.error.unwrap()).collect();
    assert!(errors.windows(2).all(|w| w[1] < w[0]), "{errors:?}");
    assert!(errors.last().unwrap() <= &12.0 || passes.len() == 3);
    assert_eq!(r.nodes.len(), passes.last().unwrap().nodes);
    if let Some(last) = last {
        assert_eq!(last.nodes(), r.nodes.len());
        assert!(last.elements() > first.elements());
    }
}

/// The finer settings reach the mesher, and what cannot be is refused
/// before anything is meshed.
#[test]
fn the_finer_mesh_settings_change_the_mesh() {
    let s = bracket();
    let made = |change: &dyn Fn(&mut MeshSpec)| {
        let mut spec = MeshSpec::of_size(8.0);
        change(&mut spec);
        mesh(&s, &spec, &mut watch(&mut |_| true))
    };
    let usual = made(&|_| ()).unwrap();
    let round = made(&|m| m.detail.per_circle = Some(24)).unwrap();
    assert!(round.elements() > usual.elements());
    let walls = made(&|m| m.detail.across = Some(2)).unwrap();
    assert!(walls.elements() > usual.elements());
    let edge = made(&|m| m.detail.edge_sizes = vec![(0, 1.0)]).unwrap();
    assert!(edge.elements() > usual.elements());
    for wrong in [
        made(&|m| m.detail.growth = Some(0.9)),
        made(&|m| m.detail.per_circle = Some(1)),
        made(&|m| m.detail.edge_sizes = vec![(9999, 1.0)]),
        made(&|m| m.detail.min_size = Some(f64::NAN)),
    ] {
        assert!(matches!(wrong, Err(AnalysisError::BadInput(_))));
    }
    // The report knows the worst ones, and their place is in the part.
    let report = usual.quality(5).unwrap();
    assert_eq!(report.elements, usual.elements());
    assert!(!report.worst.is_empty());
    assert!(usual.corners(report.worst[0].element).is_some());
}

/// The part cut through its middle: the cap has the area of the section,
/// and a field that is the place itself is read back on the cap.
#[test]
fn a_section_shows_the_inside_with_its_values() {
    let (s, ..) = bar();
    let m = mesh(&s, &MeshSpec::of_size(4.0), &mut watch(&mut |_| true)).unwrap();
    let r = {
        let left = plane_face(&s, s.vertices[0].to_array(), [0.0, 0.0, -1.0]);
        let c = case(&s, 4.0, vec![hold(Hold::Clamp, vec![left])], Vec::new());
        compute_on(&m, &c, &mut watch(&mut |_| true)).unwrap()
    };
    let y: Vec<f64> = r.nodes.iter().map(|p| p.y).collect();
    let middle = (s.vertices.iter()).fold(DVec3::ZERO, |a, v| a + *v) / s.vertices.len() as f64;
    let open = cut(
        &m,
        middle,
        DVec3::X,
        &[y],
        kangal_analysis::Between::Elements,
    )
    .unwrap();
    let area = |t: &[u32; 3]| {
        let [a, b, c] = t.map(|n| open.points[n as usize]);
        (b - a).cross(c - a).length() / 2.0
    };
    let cap: f64 = open.triangles[open.cap..].iter().map(area).sum();
    near(cap, 96.0, 1e-6);
    assert!(open.points.iter().all(|p| p.x <= middle.x + 1e-6));
    for (p, v) in open.points.iter().zip(&open.values[0]) {
        assert!((p.y - v).abs() < 1e-6);
    }
    // The elements behind the plane: fewer than all.
    let whole = m.outside(None).unwrap();
    let half = m.outside(Some([middle, DVec3::X])).unwrap();
    assert!(half.elements < whole.elements && half.triangles.iter().any(|t| t.1));
}

/// A stepped shaft held elastically along: the first frequency case says
/// why it is not computed instead of leaving the springs out.
#[test]
fn an_elastic_support_is_refused_in_a_frequency_case() {
    let (s, left, _) = bar();
    let m = mesh(&s, &MeshSpec::of_size(6.0), &mut watch(&mut |_| true)).unwrap();
    let bed = Hold::Elastic {
        across: 1.0,
        along: 1.0,
    };
    let c = FrequencyCase {
        solid: &s,
        material: STEEL,
        density: DENSITY,
        mesh: MeshSpec::of_size(6.0),
        restraints: vec![hold(bed, vec![left])],
        modes: 2,
    };
    let said = compute_frequency(&m, &c, &mut watch(&mut |_| true)).unwrap_err();
    assert!(said.to_string().contains("elastic support"), "{said}");
}

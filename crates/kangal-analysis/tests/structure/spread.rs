// SPDX-License-Identifier: AGPL-3.0-or-later
//! Values that differ from place to place against answers by hand
//! (docs/design/values-by-place.md).

use crate::parts::*;
use glam::DVec3;
use kangal_analysis::structure::*;
use kangal_analysis::{Action, AnalysisError, Hold, Material, MaterialAxes};
use kangal_geom::brep::Solid;
use std::sync::Arc;

const LEFT: [f64; 3] = [-1.0, 0.0, 0.0];
const RIGHT: [f64; 3] = [1.0, 0.0, 0.0];

fn held<'a>(solid: &'a Solid, material: Material, size: f64) -> Structure<'a> {
    let mut s = Structure {
        bodies: vec![body("Bar", solid, material, size)],
        ..Structure::default()
    };
    let end = flat(&s, 0, [0.0, 0.5, 0.5], LEFT);
    s.restraints = vec![hold(Hold::Clamp, vec![end])];
    s
}

fn spread(faces: Vec<BodyFace>, of: fn(DVec3) -> f64) -> Spread {
    Spread {
        name: "Pressure.1".into(),
        faces,
        pressure: PlaceValue::new(move |p| Ok(of(p))),
        factor: 1.0,
        sums: None,
    }
}

/// `material` in each body, with what `with` makes of it.
fn placed(material: Material, with: impl Fn(ByPlace) -> ByPlace) -> Option<Arc<ByPlace>> {
    let state: StateAt = Arc::new(move |_| Ok(MaterialState::alike(material, 0.0)));
    let own = ByPlace::new(MaterialAxes::default(), state, Warmth::Even(293.15));
    Some(Arc::new(with(own)))
}

/// Water against a wall 1000 wide and 2000 high: `rho g b H^2 / 2` a third of
/// the way up, and what the ready load of a liquid gives.
#[test]
fn a_formula_for_water_is_the_load_of_a_liquid() {
    const WEIGHT: f64 = 1e-9 * 9_806.65;
    let wall = cuboid([0.0; 3], [200.0, 1000.0, 2000.0]);
    let s = held(&wall, STEEL, 400.0);
    let wet = vec![flat(&s, 0, [200.0, 1.0, 1.0], RIGHT)];
    let own = spread(wet.clone(), |p| WEIGHT * (2000.0 - p.z));
    let meshes = watched(|w| mesh_structure(&s, w)).unwrap();
    let told = own.told(&[meshes[0].mesh()]).unwrap();
    same("force", told.sums.force, -19_613.3 * DVec3::X, 1e-6);
    near(
        "its height",
        -told.sums.moment.y / 19_613.3,
        2000.0 / 3.0,
        1e-9,
    );
    assert!(!told.coarse && !told.missing && told.mended == 0.0);
    let liquid = Load::Faces {
        action: Action::Liquid {
            surface: DVec3::new(0.0, 0.0, 2000.0),
            down: -DVec3::Z,
            density: 1000.0,
            pull: 9_806.65,
        },
        faces: wet,
    };
    let [a, b] = [Load::Spread(Arc::new(own)), liquid].map(|l| run(&s, &[l]).unwrap());
    near("energy", a.field.energy, b.field.energy, 1e-9);
}

#[test]
fn a_sudden_step_is_called_coarse_and_a_fault_is_named() {
    let wall = cuboid([0.0; 3], [20.0, 100.0, 100.0]);
    let s = held(&wall, STEEL, 40.0);
    let on = vec![flat(&s, 0, [20.0, 1.0, 1.0], RIGHT)];
    let meshes = watched(|w| mesh_structure(&s, w)).unwrap();
    let spot = |p: DVec3| if p.y < 17.0 && p.z < 17.0 { 1.0 } else { 0.0 };
    let told = spread(on.clone(), spot).told(&[meshes[0].mesh()]);
    assert!(told.unwrap().coarse);
    let bad = spread(on.clone(), |p| 1.0 / (p.x - 20.0));
    let why = run(&s, &[Load::Spread(Arc::new(bad))]).unwrap_err();
    assert!(why.to_string().contains("Pressure.1"), "{why}");
    // Ten times the force the values give belongs to another part.
    let mut far = spread(on, |_| 1.0);
    far.sums = Some(Sums {
        force: -1e5 * DVec3::X,
        ..Sums::default()
    });
    assert!(run(&s, &[Load::Spread(Arc::new(far))]).is_err());
}

/// `E = E0 (1 + x/L)`: `F L ln 2 / (A E0)`.
#[test]
fn a_bar_that_gets_stiffer_along_its_length() {
    const SOFT: Material = Material {
        young: 1e5,
        poisson: 0.0,
    };
    let bar = cuboid([0.0; 3], [100.0, 5.0, 2.0]);
    let mut s = held(&bar, SOFT, 2.5);
    s.bodies[0].by_place = placed(SOFT, |m| {
        m.stiffer(PlaceValue::new(|p| Ok(1.0 + p.x / 100.0)))
    });
    let end = flat(&s, 0, [100.0, 1.0, 1.0], RIGHT);
    let pull = Load::Faces {
        action: Action::Force(1000.0 * DVec3::X),
        faces: vec![end],
    };
    let r = run(&s, &[pull.clone()]).unwrap();
    let most = r.field.displacement.iter().map(|d| d.x).fold(0.0, f64::max);
    near("its end", most, 0.069_314_718_1, 1e-3);
    s.bodies[0].by_place = placed(SOFT, |m| m.stiffer(PlaceValue::new(|p| Ok(50.0 - p.x))));
    assert!(run(&s, &[pull]).is_err(), "no stiffness beyond the middle");
}

/// Its plies bring their own stiffness, so neither is left out unseen.
#[test]
fn plies_refuse_a_stiffness_and_a_stress_of_the_body() {
    let bar = cuboid([0.0; 3], [100.0, 5.0, 2.0]);
    let mut s = held(&bar, STEEL, 5.0);
    let of_plies = || {
        let never: PliesOn = Arc::new(|_| Err(AnalysisError::BadInput("the plies")));
        ByPlace::of_plies(never, 293.15)
    };
    let stiffer = of_plies().stiffer(PlaceValue::new(|_| Ok(2.0)));
    for law in [stiffer, of_plies().locked([10.0, 0.0, 0.0])] {
        s.bodies[0].by_place = Some(Arc::new(law));
        let why = run(&s, &[]).unwrap_err().to_string();
        assert!(why.contains("a body of plies is not known"), "{why}");
    }
}

/// 100 MPa in the left half of a bar held at both ends: 50 MPa everywhere, and
/// its middle goes to the left by `100 / (2 E / 50)`.
#[test]
fn a_stress_there_before_finds_its_balance() {
    const PLAIN: Material = Material {
        young: 200_000.0,
        poisson: 0.0,
    };
    let halves = [
        cuboid([0.0; 3], [50.0, 10.0, 10.0]),
        cuboid([50.0, 0.0, 0.0], [100.0, 10.0, 10.0]),
    ];
    let mut s = held(&halves[0], PLAIN, 5.0);
    s.bodies.push(body("Right", &halves[1], PLAIN, 5.0));
    s.bodies[0].by_place = placed(PLAIN, |m| m.locked([100.0, 0.0, 0.0]));
    let meet = [
        flat(&s, 0, [50.0, 1.0, 1.0], RIGHT),
        flat(&s, 1, [50.0, 1.0, 1.0], LEFT),
    ];
    let far = flat(&s, 1, [100.0, 1.0, 1.0], RIGHT);
    s.restraints.push(hold(Hold::Clamp, vec![far]));
    let [a, b] = meet.map(|f| vec![f]);
    s.joints = vec![joint("Middle", a, b, FaceJoint::Bonded)];
    let r = run(&s, &[]).unwrap();
    for stress in &r.field.stress {
        near("the stress along it", stress[0], 50.0, 1e-6);
    }
    let least = r.field.displacement.iter().map(|d| d.x).fold(0.0, f64::min);
    near("its middle", least, -0.0125, 1e-6);
}

/// One ball of 5 for each cube of 20, spread as a fine net: `E` is 0.881007
/// times as large.
#[test]
fn a_bar_with_holes_gets_longer() {
    const EVEN: Material = Material {
        young: 1e5,
        poisson: 0.0,
    };
    let bar = cuboid([0.0; 3], [100.0, 10.0, 10.0]);
    let end = |s: &Structure| flat(s, 0, [100.0, 1.0, 1.0], RIGHT);
    let longest = |s: &Structure| {
        let pull = Load::Faces {
            action: Action::Force(1000.0 * DVec3::X),
            faces: vec![end(s)],
        };
        let r = run(s, &[pull]).unwrap();
        let along = r.field.displacement.iter().map(|d| d.x);
        along.fold(0.0, f64::max)
    };
    let mut s = held(&bar, EVEN, 5.0);
    let plain = longest(&s);
    let step = 0.25;
    let of = |n: usize| (n as f64 + 0.5) * step;
    let row = |k: usize, j: usize| (0..400).map(move |i| DVec3::new(of(i), of(j), of(k)));
    let places = (0..40).flat_map(|k| (0..40).flat_map(move |j| row(k, j)));
    let holes = Arc::new(Holes {
        places: places.collect(),
        each: 0.065_449_846_9 * step.powi(3),
        widest: 0.1,
    });
    s.bodies[0].by_place = placed(EVEN, |m| m.holed(holes.clone()));
    near("its length", longest(&s) / plain, 1.0 / 0.881_007, 1e-2);
    let mut out = (*holes).clone();
    out.places.iter_mut().for_each(|p| p.y += 6.0);
    s.bodies[0].by_place = placed(EVEN, |m| m.holed(Arc::new(out.clone())));
    let pull = Load::Faces {
        action: Action::Force(1000.0 * DVec3::X),
        faces: vec![end(&s)],
    };
    assert!(run(&s, &[pull]).is_err(), "most of them lie outside");
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Heat in slices, flat and round, against closed formulas (Carslaw and Jaeger,
//! Conduction of Heat in Solids).

use kangal_field::flat::generate::rectangle;
use kangal_field::generate::linspace;
use kangal_heat::flat::{
    over_time, steady, Extent, FlatMesh, SliceBody, SliceCondition, SliceModel, SliceState,
};
use kangal_heat::{
    Curve, Ends, FaceAction, HeatError, HeatMaterial, HeatSource, Keep, SolveOptions, Start,
    StepSize, Strength, TimeSpan, STEFAN_BOLTZMANN,
};
use std::f64::consts::PI;

fn near(got: f64, want: f64, part: f64) {
    assert!((got - want).abs() <= part * want.abs(), "{got} for {want}");
}

fn body(name: &str, material: HeatMaterial) -> SliceBody {
    SliceBody {
        name: name.into(),
        material,
    }
}

fn on(line: &str, action: FaceAction) -> SliceCondition {
    SliceCondition {
        name: line.into(),
        lines: vec![line.into()],
        action,
    }
}

fn film(h: f64, around: f64) -> FaceAction {
    FaceAction::Convection {
        film: h.into(),
        around: around.into(),
    }
}

fn model<'a>(mesh: &'a FlatMesh, extent: Extent, k: f64) -> SliceModel<'a> {
    SliceModel {
        mesh,
        extent,
        bodies: vec![body("bar", HeatMaterial::new(k).with_capacity(4.0))],
        conditions: Vec::new(),
        sources: Vec::new(),
    }
}

fn run(model: &SliceModel) -> SliceState {
    let options = SolveOptions {
        settled: 1e-8,
        ..SolveOptions::default()
    };
    let out = steady(model, &options).unwrap();
    assert!(out.balance.error < 1e-6, "{:?}", out.balance);
    out
}

fn one(_: [usize; 2]) -> u32 {
    0
}

/// The temperature at a node.
fn at(mesh: &FlatMesh, t: &[f64], place: [f64; 2]) -> f64 {
    let far = |p: &[f64; 2]| (p[0] - place[0]).hypot(p[1] - place[1]);
    let node = mesh.nodes.iter().position(|p| far(p) < 1e-9);
    t[node.expect("a node there")]
}

/// Two layers between two fluids: resistances in a row.
#[test]
fn a_layered_wall() {
    let mesh = rectangle(&[0.0, 1.0, 2.0, 5.0], &[0.0, 1.0, 2.0], |[i, _]| {
        u32::from(i == 2)
    });
    let mut wall = model(&mesh, Extent::Thick(vec![2.0, 2.0]), 0.5);
    wall.bodies.push(body("lining", HeatMaterial::new(6.0)));
    wall.conditions = vec![on("x0", film(0.1, 400.0)), on("x1", film(0.4, 300.0))];
    let out = run(&wall);
    let flux = 100.0 / (1.0 / 0.1 + 2.0 / 0.5 + 3.0 / 6.0 + 1.0 / 0.4);
    // Over a height of 2 and a thickness of 2.
    near(out.conditions[0], 4.0 * flux, 1e-10);
    near(out.conditions[1], -4.0 * flux, 1e-10);
    for q in out.flux.iter().flatten() {
        near(q[0], flux, 1e-9);
        assert!(q[1].abs() < 1e-9);
    }
    let between = 400.0 - flux * (1.0 / 0.1 + 2.0 / 0.5);
    near(at(&mesh, &out.temperature, [2.0, 1.0]), between, 1e-10);
}

fn held(line: &str, t: f64) -> SliceCondition {
    on(line, FaceAction::Temperature(t.into()))
}

/// A tube of the radii 1 and 3, 400 K inside and 300 K outside: the logarithm.
#[test]
fn a_hollow_cylinder_round_and_flat() {
    let want = 2.0 * PI * 5.0 * 100.0 / 3f64.ln();
    let between = 400.0 - 100.0 * 2f64.ln() / 3f64.ln();
    let round = |n: usize| {
        let mesh = rectangle(&linspace(1.0, 3.0, n), &[0.0, 0.5], one);
        let mut tube = model(&mesh, Extent::Round, 5.0);
        tube.conditions = vec![held("x0", 400.0), held("x1", 300.0)];
        let out = run(&tube);
        near(at(&mesh, &out.temperature, [2.0, 0.0]), between, 1e-4);
        // For a height of 1.
        (2.0 * out.conditions[0], -2.0 * out.conditions[1])
    };
    let (into, away) = round(8);
    near(into, want, 1e-4);
    near(away, want, 1e-4);
    // Order of the heat: twice as many triangles, a 16th of the error.
    let off = |n| (round(n).0 / want - 1.0).abs();
    let (coarse, fine) = (off(4), off(8));
    assert!(fine < coarse / 10.0, "{coarse} {fine}");

    // A quarter of it as a flat slice 0.7 thick.
    let mut mesh = rectangle(&linspace(1.0, 3.0, 8), &linspace(0.0, 0.5 * PI, 10), one);
    mesh.map_nodes(|[r, a]| [r * a.cos(), r * a.sin()]);
    let mut tube = model(&mesh, Extent::Thick(vec![0.7]), 5.0);
    tube.conditions = vec![held("x0", 400.0), held("x1", 300.0)];
    near(run(&tube).conditions[0], 0.25 * 0.7 * want, 1e-4);
}

/// A rod that makes heat all through and is cooled at its skin: a parabola over
/// the radius, which the triangles hold exactly, on the axis too.
#[test]
fn a_rod_that_makes_heat() {
    let mesh = rectangle(&linspace(0.0, 2.0, 3), &[0.0, 1.0], one);
    let mut rod = model(&mesh, Extent::Round, 3.0);
    rod.conditions = vec![on("x1", film(0.5, 300.0))];
    for strength in [
        Strength::PerVolume(6.0.into()),
        Strength::Total((6.0 * 4.0 * PI).into()),
    ] {
        rod.sources = vec![HeatSource {
            name: "current".into(),
            bodies: vec![0],
            strength,
        }];
        let out = run(&rod);
        let skin = 300.0 + 6.0 * 2.0 / (2.0 * 0.5);
        for (t, p) in out.temperature.iter().zip(&mesh.nodes) {
            let want = skin + 6.0 * (4.0 - p[0] * p[0]) / (4.0 * 3.0);
            near(*t, want, 1e-11);
        }
        near(out.sources[0], 24.0 * PI, 1e-12);
        near(out.conditions[0], -24.0 * PI, 1e-9);
    }
}

#[test]
fn a_wall_that_radiates_and_one_that_conducts_better_when_warm() {
    let mesh = rectangle(&linspace(0.0, 2.0, 4), &[0.0, 1.0], one);
    let flat = || Extent::Thick(vec![1.0]);
    let mut wall = model(&mesh, flat(), 5.0);
    wall.conditions = vec![
        on("x0", FaceAction::Flux(20.0.into())),
        on(
            "x1",
            FaceAction::Radiation {
                emissivity: 0.8.into(),
                around: 300.0.into(),
            },
        ),
    ];
    let out = run(&wall);
    let skin = (20.0 / (0.8 * STEFAN_BOLTZMANN) + 300f64.powi(4)).powf(0.25);
    near(at(&mesh, &out.temperature, [2.0, 0.0]), skin, 1e-7);
    near(at(&mesh, &out.temperature, [0.0, 0.0]), skin + 8.0, 1e-7);

    // Conductivity 2 at 300 K and 4 at 500 K: the heat is that of the mean.
    let curve = Curve::new(vec![[300.0, 2.0], [500.0, 4.0]]).unwrap();
    let mut wall = model(&mesh, flat(), 1.0);
    wall.bodies[0].material.conductivity = kangal_heat::Conductivity::Same(curve);
    wall.conditions = vec![held("x0", 500.0), held("x1", 300.0)];
    let out = run(&wall);
    near(out.conditions[0], 3.0 * 200.0 / 2.0, 1e-4);
    assert!(out.notes.is_empty(), "{:?}", out.notes);
}

fn span(end: f64, keep: Vec<f64>) -> TimeSpan {
    TimeSpan {
        end,
        start: Start::Even(300.0),
        size: StepSize {
            accuracy: Some(0.01),
            ..StepSize::default()
        },
        keep: Keep::At(keep),
        ends: Ends::default(),
    }
}

/// A wall of thickness 2 whose sides are suddenly at 400 K: Fourier's series.
/// No temperature leaves the range of what is given.
#[test]
fn a_wall_warmed_suddenly() {
    let mesh = rectangle(&linspace(0.0, 1.0, 16), &[0.0, 0.1], one);
    let mut half = model(&mesh, Extent::Thick(vec![1.0]), 2.0);
    half.conditions = vec![held("x1", 400.0)];
    // Diffusivity 2 / 4.
    let times = vec![0.1, 0.4, 1.0];
    let run = span(1.0, times.clone());
    let out = over_time(&half, &run, &SolveOptions::default(), &mut |_| true).unwrap();
    assert_eq!(out.times, times);
    for (time, t) in times.iter().zip(&out.temperature) {
        let sum: f64 = (0..40)
            .map(|n| {
                let m = 0.5 * PI * f64::from(2 * n + 1);
                let sign = if n % 2 == 0 { 1.0 } else { -1.0 };
                sign * 2.0 / m * (-m * m * 0.5 * time).exp()
            })
            .sum();
        let want = 400.0 - 100.0 * sum;
        let got = at(&mesh, t, [0.0, 0.0]);
        assert!((got - want).abs() < 0.4, "{time}: {got} for {want}");
        let inside = |t: &f64| *t > 300.0 - 0.2 && *t < 400.0 + 0.2;
        assert!(t.iter().all(inside), "{time}");
    }
    assert!(out.balance.error < 1e-6, "{:?}", out.balance);
    near(out.conditions[0], out.stored, 1e-6);
}

/// A thin rod that conducts well loses its warmth through its skin as one.
#[test]
fn a_rod_that_cools_as_one() {
    let mesh = rectangle(&linspace(0.0, 1.0, 3), &[0.0, 0.5], one);
    let mut rod = model(&mesh, Extent::Round, 4000.0);
    rod.conditions = vec![on("x1", film(0.2, 200.0))];
    let run = span(10.0, vec![10.0]);
    let out = over_time(&rod, &run, &SolveOptions::default(), &mut |_| true).unwrap();
    // 2 h / (c R) is the part it loses in a second.
    let want = 200.0 + 100.0 * (-2.0 * 0.2 / 4.0 * 10.0f64).exp();
    for t in &out.temperature[0] {
        assert!((t - want).abs() < 0.1, "{t} for {want}");
    }
    near(out.stored, 0.5 * PI * 4.0 * (want - 300.0), 2e-3);
    assert!(out.balance.error < 1e-6);
}

#[test]
fn what_cannot_be_is_refused_by_name() {
    let mesh = rectangle(&[0.0, 1.0], &[0.0, 1.0], one);
    let say = |m: &SliceModel| steady(m, &SolveOptions::default()).unwrap_err();
    let mut rod = model(&mesh, Extent::Round, 1.0);
    rod.conditions = vec![on("x1", FaceAction::Flux(1.0.into()))];
    assert_eq!(say(&rod), HeatError::NoLevel(vec!["bar".into()]));
    // The axis has no area, so a film there sets no level.
    rod.conditions = vec![on("x0", film(1.0, 300.0))];
    assert_eq!(say(&rod), HeatError::NoLevel(vec!["bar".into()]));
    rod.conditions = vec![on("x0", FaceAction::Flow(1.0.into())), held("x1", 300.0)];
    let told = say(&rod).to_string();
    assert!(told.contains("on the axis"), "{told}");
    rod.conditions = vec![on("top", film(1.0, 300.0))];
    assert_eq!(say(&rod).to_string(), "top: the line top does not exist");
    let field = kangal_heat::FilmField::new(|_, _| Some([1.0, 300.0]));
    rod.conditions = vec![on("x1", FaceAction::ConvectionBy(field))];
    assert!(matches!(say(&rod), HeatError::BadValue(_)));

    rod.conditions = vec![held("x1", 300.0)];
    rod.bodies[0].material.capacity = None;
    let run = span(1.0, vec![1.0]);
    let told = over_time(&rod, &run, &SolveOptions::default(), &mut |_| true);
    assert_eq!(told.unwrap_err(), HeatError::NoCapacity("bar".into()));
}

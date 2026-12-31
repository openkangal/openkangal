// SPDX-License-Identifier: AGPL-3.0-or-later
//! The reference values against hand calculation, and the list's own order.

use super::*;
use crate::{Accept, Status};
use std::collections::BTreeSet;

/// The reference of check `check` of problem `id`.
fn reference(id: &str, check: usize) -> f64 {
    find(id).unwrap_or_else(|| panic!("no problem {id}")).checks[check].reference
}

fn assert_close(got: f64, want: f64, part: f64) {
    assert!(
        (got - want).abs() <= part * want.abs(),
        "{got} is not {want}"
    );
}

/// Checks that may be further off than the others, and why. Each limit was
/// agreed before the computation; a new line here needs a reason of its kind,
/// not a result that failed.
const WIDER: &[(&str, &str, f64)] = &[
    // The reference is a fit to measurements.
    ("sharp-tee", "loss number of the branch", 0.10),
    // Nearly zero: a part of the pressure of the motion, not of itself.
    ("sharp-tee", "loss number straight on", 0.06),
    // The sum of two forces, each accepted to this part of itself.
    ("plate-that-pulls", "both pulls together", 1e-6),
    // The same, each force accepted to 3 %.
    ("wire-pair", "both forces together", 0.02),
    ("ball-magnets", "both pulls together", 0.05),
    // A flow comes to rest in steps; it is not solved at once.
    ("turning-drum", "slip against the ring", 0.01),
    // Measured in a flame and read from a printed figure to about 20 K.
    (
        "flame-in-a-chamber",
        "temperature beside the jet, 0.312 m behind the burner",
        0.15,
    ),
    (
        "flame-in-a-chamber",
        "temperature at half the radius, 1.312 m behind it",
        0.15,
    ),
    (
        "flame-in-a-chamber",
        "temperature near the wall, 1.312 m behind it",
        0.15,
    ),
    // The place where a friction turns, read off a curve that is flat there.
    (
        "plate-turns-by-stream",
        "Reynolds number where friction rises",
        0.15,
    ),
    (
        "plate-turns-in-place",
        "Reynolds number where friction rises",
        0.15,
    ),
];

#[test]
fn every_problem_is_complete_and_named_once() {
    let list = all();
    let ids: BTreeSet<&str> = list.iter().map(|p| p.id).collect();
    assert_eq!(ids.len(), list.len());
    for p in &list {
        assert!(!p.checks.is_empty() && !p.title.is_empty(), "{}", p.id);
        assert!(p.about.ends_with('.'), "{}", p.id);
        for c in &p.checks {
            assert!(c.reference.is_finite(), "{} {}", p.id, c.quantity);
            let wider = WIDER.iter().find(|w| w.0 == p.id && w.1 == c.quantity);
            let most = |usual: f64| wider.map_or(usual, |w| w.2);
            match c.accept {
                Accept::Relative(part) => {
                    assert!(part > 0.0 && part <= most(0.06), "{} {}", p.id, c.quantity);
                    assert!(c.reference != 0.0, "{} {}", p.id, c.quantity);
                }
                Accept::Absolute(limit) => {
                    assert!(
                        limit > 0.0 && limit <= most(1e-8),
                        "{} {}",
                        p.id,
                        c.quantity
                    );
                }
            }
        }
        if let Status::Solved(m) = p.status {
            assert!(m.judged_from < m.sizes.len(), "{}", p.id);
            assert!(m.sizes.windows(2).all(|w| w[1] < w[0]), "{}", p.id);
        }
    }
    for (id, quantity, _) in WIDER {
        let known = find(id).is_some_and(|p| p.checks.iter().any(|c| c.quantity == *quantity));
        assert!(known, "{id} {quantity}");
    }
    let solved = |p: &&Problem| matches!(p.status, Status::Solved(_));
    assert_eq!(list.iter().filter(solved).count(), 147);
}

/// Worked out apart from the code, with a calculator.
#[test]
fn the_references_are_the_hand_values() {
    for (id, check, want) in [
        ("bar-tension", 0, 0.028_571_43),
        ("bar-tension", 1, -0.001_714_286),
        ("bar-tension", 3, 137.1429),
        ("cantilever-force", 0, -1.919_619),
        ("cantilever-force", 1, 300.0),
        ("cantilever-end-moment", 0, 1.142_857e-4),
        ("cantilever-end-moment", 1, 120.0),
        ("torsion-round-bar", 0, 84_581.34),
        ("torsion-round-bar", 2, 53.846_15),
        ("thick-cylinder", 0, 4.539_683e-3),
        ("thick-cylinder", 1, 2.888_889e-3),
        ("thick-cylinder", 2, 83.333_33),
        ("thick-cylinder", 3, 33.333_33),
        ("thick-cylinder", 4, 10.0),
        ("sphere-pressure", 0, 1.904_762e-3),
        ("sphere-pressure", 1, 7.142_857e-4),
        ("sphere-pressure", 2, 35.714_29),
        ("sphere-pressure", 3, 10.714_29),
        ("plate-with-hole", 0, 3.1488),
        ("balance", 0, -1440.0),
        ("hanging-bar", 0, 0.077_008_5),
        ("spinning-disc", 0, 32.381_25),
        ("cantilever-frequency", 0, 208.879_1),
        ("euler-column", 0, 10_794.9),
        ("cylinder-wall-heat", 0, 53.203_0),
        ("cylinder-wall-heat", 1, 362.589),
        ("held-bar-heated", 0, -252.0),
        ("resonance", 0, 24.267_2),
        ("ring-diameters", 0, 647.6748),
        ("spinning-sector", 0, 65.312),
        ("spinning-sector", 1, 0.007_775_24),
        ("plastic-cylinder", 0, 192.090_6),
        ("beam-collapse", 0, 150.0),
        ("beam-collapse", 1, 4.114_286),
        ("holed-plate-collapse", 0, 14_400.0),
        ("creeping-tube", 0, 28.284_27),
        ("creeping-tube", 1, 48.284_27),
        ("creeping-tube", 2, 1.059_097e-3),
        ("pressed-seat", 0, 0.1),
        ("pressed-seat", 1, 0.057_142_86),
        ("even-moment", 0, 1_000.0),
        ("even-moment", 1, 3.614_032e-4),
        ("even-moment", 2, 6.426_03e-5),
        ("elastica", 0, 66.996),
        ("rubber-block", 0, 490.0),
        ("rubber-block", 1, 2.45),
        ("ball-on-plane", 0, 0.687_534_4),
        ("ball-on-plane", 1, 1010.072),
        ("press-fit", 0, 53.181_82),
        ("press-fit", 1, 121.363_6),
        ("press-fit", 2, -141.818_2),
        ("bimetal-strip", 0, -4.153_846e-4),
        ("block-on-slope", 0, 0.285),
        ("fin-in-air", 0, 4.226_890),
        ("fin-in-air", 1, 58.130_24),
        ("bars-in-contact", 0, 10.677_07),
        ("disc-missions", 0, 1.342_699),
        ("disc-missions", 1, 40_000.0),
        ("layered-material", 1, 6800.995),
        ("layered-material", 3, 7565.79),
        ("optimised-beam", 0, 233.71),
        ("soap-film", 0, 42.416_90),
        ("hanging-strip", 0, 120.941_0),
        ("sudden-pull", 0, 0.095_238_10),
        ("sudden-pull", 1, 1.933_415e-5),
        ("bar-wave", 0, 9.667_077e-6),
        ("bar-wave", 1, 40.601_72),
        ("bars-meeting", 1, 7.733_662e-6),
        ("dropped-ball", 0, 144_068.5),
        ("dropped-ball", 1, 2.629_987e-5),
        ("cloth-on-sphere", 0, 69.520_70),
        ("centre-crack", 0, 411.789),
        ("edge-crack", 0, 594.880),
        ("round-crack", 0, 112.838),
        ("pressed-round-crack", 0, 112.838),
        ("leaning-round-crack", 0, 56.419),
        ("leaning-round-crack", 1, 66.375),
        ("leaning-round-crack", 2, 46.463),
        ("half-ellipse", 0, 235.2007),
        ("compact-specimen", 0, 381.81),
        ("slanted-crack", 0, 88.623),
        ("turning-crack", 0, 235.51),
        ("turning-crack", 1, 1.699_72),
        ("turning-crack", 2, 0.587_84),
        ("growing-round-crack", 0, 1.0),
        ("pendulum", 0, 1.473_985_7),
        ("parallel-four-bar", 0, 2.011_130),
        ("crank-and-rocker", 0, 0.197_068_56),
        ("crank-and-rocker", 1, 143.017_1),
        ("slider-crank", 0, -2_567_929.0),
        ("slider-crank", 1, 82_649.56),
        ("spinning-top", 0, 0.826_747_5),
        ("spinning-top", 1, 35.103_302),
        ("sliding-block", 0, 169.894_67),
        ("damped-mass", 0, 5.608_363_8),
        ("box-resonances", 0, 343.0),
        ("box-resonances", 1, 571.666_7),
        ("round-pipe-resonances", 0, 571.666_7),
        ("round-pipe-resonances", 1, 2010.210),
        ("echo-in-pipe", 1, 1.518_464_5e-3),
        ("expansion-chamber", 0, 4.436_975),
        ("plate-with-water", 0, 145.391_7),
        ("plate-with-water", 1, 245.857_5),
        ("counterflow-cooler", 0, 19_436.271),
        ("counterflow-cooler", 1, 306.673_98),
        ("kerosene-flame", 0, 0.604_2280),
        ("kerosene-flame", 1, 0.750_5945),
        ("kerosene-flame", 2, 0.824_8668),
        ("emptying-bottle", 0, 281_322.82),
        ("emptying-bottle", 1, 204.042_15),
        ("swinging-water", 0, 0.173_205_08),
        ("swinging-water", 1, 1.244_769_3),
    ] {
        assert_close(reference(id, check), want, 1e-5);
    }
}

/// Peterson's fit against Howland's table for strips: 3.14 at a fifth of the
/// width and 4.32 at half; 3 for a hole in an endless plate.
#[test]
fn the_strip_formula_meets_the_table_it_fits() {
    // 3.14 is a tabulated factor, not pi.
    #[allow(clippy::approx_constant)]
    for (ratio, want) in [(0.0, 3.0), (0.2, 3.14), (0.5, 4.32)] {
        assert_close(plate_with_hole::concentration(ratio), want, 0.005);
    }
}

/// With the numbers of the published test, and against thin-ring theory,
/// `pi F R³ / (4 E I)`.
#[test]
fn the_curved_cantilever_meets_thin_ring_theory() {
    let u = curved_cantilever::deflection([4.12, 4.32, 0.1], 1e7, 1.0);
    let thin = std::f64::consts::PI * 4.22f64.powi(3) / (4.0 * 1e7 * 0.1 * 0.2f64.powi(3) / 12.0);
    assert_close(u, thin, 0.001);
    // The rounder published value is 1.4 % below.
    assert_close(u, 0.08734, 0.015);
    // The enlarged problem is the same one: u E L / F stays.
    let enlarged = reference("curved-cantilever", 0);
    assert_close(enlarged * 70_000.0 * 25.0 / 5.0, u * 1e7, 1e-9);
}

/// Golovin's field: free of load at both radii, no net force over the
/// section, its moment by numerical integration, and equilibrium
/// `r ds_r/dr = s_t - s_r`.
#[test]
fn golovins_field_is_in_balance() {
    let g = curved_beam_bending::Golovin::new();
    let (a, b) = (20.0, 40.0);
    assert!(g.radial(a).abs() < 1e-10 && g.radial(b).abs() < 1e-10);
    let n = 20_000;
    let step = (b - a) / n as f64;
    let (mut force, mut moment) = (0.0, 0.0);
    for i in 0..n {
        let r = a + (i as f64 + 0.5) * step;
        force += g.hoop(r) * step;
        moment += r * g.hoop(r) * step;
    }
    assert!(force.abs() < 1e-4, "{force}");
    assert_close(g.moment(), moment, 1e-7);
    for r in [22.0, 30.0, 38.0] {
        let slope = (g.radial(r + 1e-4) - g.radial(r - 1e-4)) / 2e-4;
        assert_close(r * slope, g.hoop(r) - g.radial(r), 1e-5);
    }
    // Opening the angle presses the inside and pulls the outside.
    assert_close(g.hoop(a), -62.319_63, 1e-6);
    assert_close(g.hoop(b), 39.512_19, 1e-6);
}

/// No element of the patch mesh is turned over, before or after bending.
#[test]
fn the_distorted_mesh_is_distorted_but_valid() {
    let mesh = patch_test::distorted(5.0);
    let regular = 5.0f64.powi(3) / 6.0;
    let mut bent = mesh.clone();
    bent.map_nodes(patch_test::bend);
    for mesh in [mesh, bent] {
        let volumes: Vec<f64> = (0..mesh.blocks[0].len())
            .map(|e| {
                let c = mesh.blocks[0].element(e);
                mesh.tet_volume([c[0], c[1], c[2], c[3]])
            })
            .collect();
        assert!(volumes.iter().all(|v| *v > 0.1 * regular));
        assert!(volumes.iter().any(|v| (v / regular - 1.0).abs() > 0.2));
    }
}

#[test]
fn the_gusset_has_its_three_holes() {
    let part = superposition::gusset().unwrap();
    for curve in 0..8 {
        assert!(part.side(curve).is_ok(), "{curve}");
    }
}

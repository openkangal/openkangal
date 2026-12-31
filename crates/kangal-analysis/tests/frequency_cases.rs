// SPDX-License-Identifier: AGPL-3.0-or-later
//! Natural frequencies of solids meshed from their B-rep, against the
//! measured references of docs/design/analysis-behaviour.md (section 7) and
//! against each other.

#[path = "../../kangal-volmesh/tests/common/mod.rs"]
mod common;

use common::*;
use kangal_analysis::*;
use kangal_geom::brep::Solid;
use std::cell::Cell;

const STEEL: Material = Material {
    young: 200_000.0,
    poisson: 0.266,
};

fn case(solid: &Solid, size: f64, clamped: Vec<usize>, modes: usize) -> FrequencyCase<'_> {
    let clamp = Restraint {
        hold: Hold::Clamp,
        faces: clamped,
        narrow: Vec::new(),
    };
    FrequencyCase {
        solid,
        material: STEEL,
        density: 7860.0,
        mesh: MeshSpec::of_size(size),
        restraints: Some(clamp)
            .filter(|c| !c.faces.is_empty())
            .into_iter()
            .collect(),
        modes,
    }
}

fn run_until(
    case: &FrequencyCase,
    stopped: fn() -> bool,
) -> Result<FrequencyResult, AnalysisError> {
    let mut go = |_| true;
    let mut watch = Watch {
        stage: &mut go,
        stopped: || false,
    };
    let meshed = mesh(case.solid, &case.mesh, &mut watch)?;
    watch.stopped = stopped;
    compute_frequency(&meshed, case, &mut watch)
}

fn run(case: &FrequencyCase) -> Result<FrequencyResult, AnalysisError> {
    let out = run_until(case, || false)?;
    let f: Vec<f64> = out.modes.iter().map(|m| m.frequency).collect();
    println!("{} nodes, {} kg, {f:.1?} Hz", out.nodes.len(), out.mass);
    assert!(f.windows(2).all(|w| w[0] <= w[1]), "sorted");
    for m in &out.modes {
        assert_eq!(m.shape.len(), out.nodes.len());
        let longest = m.shape.iter().map(|d| d.length()).fold(0.0, f64::max);
        assert!((longest - 1.0).abs() < 1e-12);
        assert!(m.participation.iter().all(|p| (0.0..=1.0).contains(p)));
    }
    Ok(out)
}

/// The reference cantilever, 200 by 20 by 10, at the reference's coarser
/// size of 5. Within 1 % of the converged reference: at this size the
/// reference itself is 0.6 % off in the fifth mode, the torsion.
#[test]
fn the_cantilever_has_its_reference_frequencies() {
    let s = block(200.0, 20.0, 10.0);
    let foot = plane_face(&s, [0.0, 10.0, 5.0], [-1.0, 0.0, 0.0]);
    let r = run(&case(&s, 5.0, vec![foot], 6)).unwrap();
    assert!((r.mass - 0.3144).abs() < 1e-9, "{} kg", r.mass);
    let want = [204.1, 405.3, 1264.0, 2433.0, 2968.0, 3480.0];
    for (m, w) in r.modes.iter().zip(want) {
        assert!(rel(m.frequency, w) < 0.01, "{} {w}", m.frequency);
    }
    // First across the thin side, then across the wide one.
    assert!((r.modes[0].participation[2] - 0.613).abs() < 0.01);
    assert!((r.modes[1].participation[1] - 0.613).abs() < 0.01);
    assert!(r.modes[0].participation[0] < 1e-4);
    // The tip moves most.
    let tip = (0..r.nodes.len()).max_by(|&a, &b| {
        let length = |i: usize| r.modes[0].shape[i].length();
        length(a).total_cmp(&length(b))
    });
    assert!(r.nodes[tip.unwrap()].x > 199.9);
}

/// The bracket floating: its first mode is an elastic one, and holding it by
/// its screw holes gives other modes.
#[test]
fn a_bracket_vibrates_free_and_held() {
    let s = bracket();
    let free = run(&case(&s, 6.0, vec![], 3)).unwrap();
    let held = run(&case(&s, 6.0, cylinder_faces(&s, 4.0), 3)).unwrap();
    let volume = kangal_geom::tess::tessellate(&s).volume();
    assert!(rel(free.mass, 7.86e-6 * volume) < 0.005);
    // Free: the wall and the plate open and close like a fork. A steel leg of
    // 40 by 8 on its own is at 4 kHz held at one end (0.1615 c h / l²).
    assert!(free.modes[0].frequency > 2000.0);
    assert!(free
        .modes
        .iter()
        .all(|m| m.participation.iter().all(|p| *p < 1e-6)));
    // Held: the wall swings along x.
    assert!(held.modes[0].participation[0] > 0.1);
    assert!(held.modes[0].frequency < free.modes[0].frequency);
}

#[test]
fn what_cannot_be_computed_is_refused() {
    let s = block(40.0, 10.0, 10.0);
    let foot = plane_face(&s, [0.0, 5.0, 5.0], [-1.0, 0.0, 0.0]);
    let good = case(&s, 6.0, vec![foot], 2);
    let mut c = good.clone();
    c.restraints[0].faces = vec![99];
    assert!(matches!(run(&c), Err(AnalysisError::BadInput(_))));
    for density in [0.0, -1.0, f64::NAN] {
        c = good.clone();
        c.density = density;
        assert_eq!(run(&c).unwrap_err(), AnalysisError::BadInput("the density"));
    }
    for modes in [0, MAX_MODES + 1] {
        c = good.clone();
        c.modes = modes;
        assert!(matches!(run(&c), Err(AnalysisError::BadInput(_))));
    }
}

/// A bar on a slide at one end: it swings along its axis and bends as if it
/// were half of one twice as long, and the three ways it is free to move in
/// are no modes of it.
#[test]
fn a_partly_held_bar_vibrates_beside_its_free_motions() {
    let s = block(100.0, 10.0, 10.0);
    let whole = block(200.0, 10.0, 10.0);
    let mut half = case(
        &s,
        6.0,
        vec![plane_face(&s, [0.0, 5.0, 5.0], [-1.0, 0.0, 0.0])],
        6,
    );
    half.restraints[0].hold = Hold::Slide;
    let half = run(&half).unwrap();
    assert_eq!(half.free, 3);
    assert!(half.note_of_free().unwrap().contains("3 ways"));
    let whole = run(&case(&whole, 6.0, vec![], 12)).unwrap();
    assert_eq!(whole.free, 6);
    // The first bending of the whole is the same about its middle: each of the
    // two lowest ones of the half is a mode of the whole.
    for m in &half.modes[..2] {
        let near = whole.modes.iter().map(|w| rel(w.frequency, m.frequency));
        assert!(near.fold(1.0, f64::min) < 0.01, "{}", m.frequency);
        assert!(m.frequency > 100.0);
    }
}

/// Cancel acts inside the solution, not only before it.
#[test]
fn cancel_stops_the_modes() {
    thread_local! { static ASKED: Cell<u32> = const { Cell::new(0) }; }
    let s = block(40.0, 10.0, 10.0);
    let out = run_until(&case(&s, 6.0, vec![], 2), || {
        ASKED.with(|a| a.replace(a.get() + 1) >= 10)
    });
    assert_eq!(out.unwrap_err(), AnalysisError::Stopped);
    assert_eq!(ASKED.with(Cell::get), 11);
}

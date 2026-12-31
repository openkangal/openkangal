// SPDX-License-Identifier: AGPL-3.0-or-later
//! Relaxation against closed forms, and rubber with the longer laws.

use super::test_parts::*;
use super::{Ending, Keep, Law, Relaxation, Rubber, Stage, Study};
use crate::coupling::Model;

/// Half of the stress stays; one branch loses its part in an hour, another in
/// a hundred.
fn series() -> Relaxation {
    Relaxation {
        branches: vec![[0.3, 1.0], [0.2, 100.0]],
    }
}

fn relaxing(at_once: Law, relaxation: Relaxation) -> Law {
    Law::Relaxing {
        at_once: Box::new(at_once),
        relaxation,
    }
}

/// Strained at once and held: with the sides held as well the pressure is
/// `(K + 4/3 G(t)) strain`.
#[test]
fn a_held_block_loses_its_shear_stress() {
    let mesh = block([10.0, 4.0, 4.0], [2, 1, 1], true, straight);
    let mut problem = empty();
    for (dof, axis) in ["x", "y", "z"].into_iter().enumerate() {
        hold(&mut problem, &mesh, &format!("{axis}0"), dof, 0.0);
        let by = if dof == 0 { 0.01 } else { 0.0 };
        hold(&mut problem, &mesh, &format!("{axis}1"), dof, by);
    }
    let model = one(mesh, problem);
    let law = relaxing(steel(), series());
    let (bulk, shear) = (law.bulk(), law.shear());
    let mut study = Study::new(&model, vec![law]);
    study.stages.push(Stage::all("Held", 1, 1.0).lasting(300.0));
    study.keep = Keep::All;
    let out = compute(&study);
    assert_eq!(out.ending, Ending::Complete);
    println!("{} steps", out.history.len());
    for kept in &out.kept {
        let at = &out.history[kept.history];
        let strain = 0.001 * at.moved;
        let want = (bulk + 4.0 / 3.0 * shear * series().after(at.hours)) * strain;
        if at.moved > 0.0 {
            close(kept.bodies[0].stress[0][0], want, 1e-6, "stress");
        }
    }
}

/// Under an even pull the strain grows: the volume at once, the shape as the
/// standard solid does.
#[test]
fn a_pulled_plastic_bar_creeps() {
    let (share, time, stress) = (0.6, 2.0, 10.0);
    let mesh = block([10.0, 4.0, 4.0], [2, 1, 1], true, straight);
    let mut problem = empty();
    hold(&mut problem, &mesh, "x0", 0, 0.0);
    hold(&mut problem, &mesh, "y0", 1, 0.0);
    hold(&mut problem, &mesh, "z0", 2, 0.0);
    force_on(&mut problem, &mesh, "x1", [16.0 * stress, 0.0, 0.0]);
    let model: Model = one(mesh, problem);
    let once = Law::Elastic {
        young: 3_000.0,
        poisson: 0.38,
    };
    let series = Relaxation {
        branches: vec![[share, time]],
    };
    let law = relaxing(once, series);
    let (bulk, shear) = (law.bulk(), law.shear());
    let mut study = Study::new(&model, vec![law]);
    study.stages.push(Stage::all("Held", 1, 1.0).lasting(20.0));
    watch_node(&mut study, [10.0, 0.0, 0.0]);
    let out = compute(&study);
    assert_eq!(out.ending, Ending::Complete);
    println!("{} steps", out.history.len());
    for at in out.history.iter().filter(|h| h.hours > 0.0) {
        let left = 1.0 - share;
        let shape = (1.0 - share * (-at.hours * left / time).exp()) / (left * shear);
        let want = 10.0 * stress * (1.0 / (9.0 * bulk) + shape / 3.0);
        close(at.watched[0][0], want, 5e-3, "length");
    }
}

/// Rubber drawn to 1.5 times its length and held: it keeps its volume, so its
/// shape stays and the force falls as the series does.
#[test]
fn a_drawn_rubber_block_relaxes() {
    let size = [10.0, 6.0, 6.0];
    let mesh = block(size, [2, 1, 1], true, straight);
    let mut problem = empty();
    hold(&mut problem, &mesh, "x0", 0, 0.0);
    hold(&mut problem, &mesh, "y0", 1, 0.0);
    hold(&mut problem, &mesh, "z0", 2, 0.0);
    hold(&mut problem, &mesh, "x1", 0, 0.5 * size[0]);
    let model = one(mesh, problem);
    let once = Law::Rubber {
        energy: Rubber::mooney(0.3, 0.1),
        bulk: 2_000.0,
    };
    let mut study = Study {
        large: true,
        ..Study::new(&model, vec![relaxing(once, series())])
    };
    study.stages.push(Stage::all("Held", 1, 1.0).lasting(10.0));
    let out = compute(&study);
    assert_eq!(out.ending, Ending::Complete);
    let pull = |k: usize| -> f64 {
        (out.meshes[0].node_sets["x1"].iter())
            .map(|&n| out.kept[k].bodies[0].reaction[3 * n as usize])
            .sum()
    };
    close(
        pull(1) / pull(0),
        series().after(10.0),
        1e-3,
        "what is left",
    );
}

/// Yeoh's and Ogden's laws pull a block with the force of the closed forms:
/// `2 (l - 1/l²) dW/dI1` and `sum m (l^(a-1) - l^(-a/2-1))`.
#[test]
fn the_longer_rubber_laws_follow_their_formulas() {
    let yeoh = Rubber {
        c10: 0.4,
        c20: -0.02,
        c30: 0.005,
        ..Rubber::default()
    };
    // Ogden 1972 for the measurements of Treloar, MPa.
    let ogden = Rubber {
        ogden: vec![[0.63, 1.3], [0.0012, 5.0], [-0.01, -2.0]],
        ..Rubber::default()
    };
    for energy in [yeoh, ogden] {
        let size = [10.0, 6.0, 6.0];
        let mesh = block(size, [2, 1, 1], true, straight);
        let mut problem = empty();
        hold(&mut problem, &mesh, "x0", 0, 0.0);
        hold(&mut problem, &mesh, "y0", 1, 0.0);
        hold(&mut problem, &mesh, "z0", 2, 0.0);
        hold(&mut problem, &mesh, "x1", 0, 2.0 * size[0]);
        let model = one(mesh, problem);
        let law = Law::Rubber {
            energy: energy.clone(),
            bulk: 2_000.0,
        };
        let study = Study {
            large: true,
            ..Study::new(&model, vec![law])
        };
        let out = compute(&study);
        assert_eq!(out.ending, Ending::Complete);
        let pull: f64 = (out.meshes[0].node_sets["x1"].iter())
            .map(|&n| out.kept[0].bodies[0].reaction[3 * n as usize])
            .sum();
        let l = 3.0f64;
        let over = l * l + 2.0 / l - 3.0;
        let slope = energy.c10 + 2.0 * energy.c20 * over + 3.0 * energy.c30 * over * over;
        let stretches = |[m, a]: &[f64; 2]| m * (l.powf(a - 1.0) - l.powf(-0.5 * a - 1.0));
        let want =
            2.0 * (l - 1.0 / (l * l)) * slope + energy.ogden.iter().map(stretches).sum::<f64>();
        close(pull / 36.0, want, 5e-3, "pull");
    }
}

#[test]
fn a_series_that_leaves_nothing_is_refused() {
    let all = Relaxation {
        branches: vec![[0.5, 1.0], [0.5, 10.0]],
    };
    assert!(relaxing(steel(), all).check("Part", false).is_err());
    assert!(relaxing(steel(), series()).check("Part", false).is_ok());
    assert!(relaxing(relaxing(steel(), series()), series())
        .check("Part", false)
        .is_err());
}

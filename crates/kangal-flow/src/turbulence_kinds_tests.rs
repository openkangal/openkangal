// SPDX-License-Identifier: AGPL-3.0-or-later
//! The kinds of turbulence in a long round pipe, one line of cells from the wall to the axis,
//! against numbers of a computation on such lines written apart from this one.

use crate::{
    blocks, solve, Case, Condition, Corrections, Flat, FlowError, Fluid, Mesh, Onset, Options,
    Place, Tuning, Turbulence, Velocity, Wall, Watch,
};
use glam::DVec3;

/// Heights of `count` cells that fill `whole`, the first being `first` high and each next one
/// as many times higher.
fn heights(whole: f64, first: f64, count: usize) -> Vec<f64> {
    let sum = |q: f64| (0..count).map(|i| first * q.powi(i as i32)).sum::<f64>();
    let (mut low, mut high) = (1.0, 4.0);
    for _ in 0..200 {
        let q = 0.5 * (low + high);
        match sum(q) > whole {
            true => high = q,
            false => low = q,
        }
    }
    let mut at = vec![0.0];
    for i in 0..count {
        at.push(at[i] + first * low.powi(i as i32));
    }
    let last = at[count];
    at.iter().map(|v| v * whole / last).collect()
}

/// A slice of a pipe with the radius 1, `count` cells from the wall to the axis.
fn slice(count: usize, first: f64) -> Mesh {
    const ANGLE: f64 = 0.05;
    let at = heights(1.0, first, count);
    let mut mesh = blocks([count, 1, 1], [false, true, false], |p| {
        let r = (1.0 - at[(p.x * count as f64).round() as usize]).max(1e-4);
        let (sin, cos) = ((p.z - 0.5) * ANGLE).sin_cos();
        DVec3::new(0.05 * p.y, r * cos, r * sin)
    });
    mesh.flat = Flat {
        first: 0,
        across: (0..count).map(|i| DVec3::Y * (at[i] - at[i + 1])).collect(),
        columns: vec![[0, count as u32]],
    };
    mesh
}

fn fluid(viscosity: f64) -> Fluid {
    Fluid {
        density: 1.0,
        viscosity,
        conductivity: 1.0,
        heat_capacity: 1.0,
        expansion: 0.0,
    }
}

fn computed(mesh: &Mesh, case: &Case) -> Result<crate::Flow, FlowError> {
    computed_to(Options::default().tolerance, mesh, case)
}

fn computed_to(tolerance: f64, mesh: &Mesh, case: &Case) -> Result<crate::Flow, FlowError> {
    let mut watch = Watch {
        stopped: &|| false,
        round: &mut |_| {},
    };
    let options = Options {
        rounds: 12_000,
        tolerance,
        ..Options::default()
    };
    solve(mesh, case, &options, &mut watch)
}

/// The friction number: the force is such that the friction velocity is 1.
fn friction(units: f64, count: usize, first: f64, turbulence: Turbulence) -> f64 {
    let mesh = slice(count, first / units);
    let wall = Condition::Wall(Wall::default());
    let mut case = Case::new(fluid(1.0 / units)).with(Place::Side(0), wall);
    case.drive = DVec3::X * 2.0;
    case.turbulence = turbulence;
    let flow = computed(&mesh, &case).unwrap();
    println!("{turbulence:?}: {} rounds", flow.rounds.len());
    assert!(flow.converged, "{turbulence:?}");
    let passes = flow.velocity.iter().zip(&mesh.volume);
    let mean = passes.map(|(u, v)| u.x * v).sum::<f64>() / mesh.volume.iter().sum::<f64>();
    8.0 / (mean * mean)
}

#[test]
fn each_kind_gives_the_friction_of_its_equations() {
    for (kind, expected) in [
        (Turbulence::Sst, 0.018_493),
        (Turbulence::Tunable(Tuning::USUAL), 0.017_670),
        (Turbulence::Tunable(Tuning::PLAIN), 0.017_763),
        (Turbulence::Quick, 0.018_524),
    ] {
        let f = friction(2350.0, 110, 0.4, kind);
        assert!((f / expected - 1.0).abs() < 0.02, "{kind:?} {f} {expected}");
    }
}

/// The usual equations over a wide range: Reynolds number, friction by the law of smooth pipes
/// at it, and how far off it may be.
#[test]
fn the_friction_of_smooth_pipes_over_the_reynolds_number() {
    for (units, count, expected) in [
        (550.0, 90, 0.027_658),
        (2350.0, 110, 0.018_493),
        (19_000.0, 140, 0.011_787),
    ] {
        let f = friction(units, count, 0.4, Turbulence::Sst);
        assert!((f / expected - 1.0).abs() < 0.02, "{units} {f}");
        // The Reynolds number that belongs to it, and the law there.
        let re = 2.0 * units * (8.0 / f).sqrt();
        let law = crate::hand::pipe_friction(re, 0.0).unwrap();
        assert!((f / law - 1.0).abs() < 0.06, "{re} {f} {law}");
    }
}

/// The same pipe with the middle of the first cell at 0.3, 1 and 2 wall units, and at 40
/// and 300 where the law of the wall is at work.
#[test]
#[ignore = "known fault: friction of a turbulent layer on a flat plate is 2 to 3 % off"]
fn the_friction_hardly_hangs_on_the_height_of_the_first_cell() {
    let of = |first: f64, count| friction(19_000.0, count, 2.0 * first, Turbulence::Sst);
    let fine = of(1.0, 120);
    for (first, count, off) in [
        (0.3, 140, 0.02),
        (2.0, 110, 0.02),
        (40.0, 60, 0.06),
        (300.0, 24, 0.06),
    ] {
        let own = of(first, count);
        assert!((own / fine - 1.0).abs() < off, "{first}: {own} {fine}");
    }
}

/// In a straight pipe nothing bends, and the pull into corners is round about the axis: both
/// corrections leave the friction as it is.
#[test]
fn corrections_do_nothing_in_a_straight_pipe() {
    let mesh = slice(60, 1.0 / 550.0);
    let wall = || Condition::Wall(Wall::default());
    let mean = |corrections| {
        let mut case = Case::new(fluid(1.0 / 550.0)).with(Place::Side(0), wall());
        case.drive = DVec3::X * 2.0;
        case.turbulence = Turbulence::Sst;
        case.corrections = corrections;
        let flow = computed(&mesh, &case).unwrap();
        flow.velocity
            .iter()
            .zip(&mesh.volume)
            .map(|(u, v)| u.x * v)
            .sum::<f64>()
    };
    let plain = mean(Corrections::default());
    let both = mean(Corrections {
        bends: true,
        corners: true,
        ..Corrections::default()
    });
    assert!((both / plain - 1.0).abs() < 2e-3, "{both} {plain}");
}

/// Between two drums the flow is restless where the inner one turns, for what turns faster
/// presses outwards, and calm where the outer one does.
#[test]
#[ignore = "known fault: the correction for bends does nothing in a drum with few cells around"]
fn a_turning_drum_feeds_or_damps_the_fluctuations() {
    let mesh = blocks([24, 12, 1], [false, true, true], |p| {
        let r = 1.0 + p.x;
        let (sin, cos) = (p.y * std::f64::consts::TAU).sin_cos();
        DVec3::new(r * cos, r * sin, 0.2 * p.z)
    });
    let turning = Wall {
        motion: crate::Motion::Turning(crate::Axis {
            through: DVec3::ZERO,
            rate: DVec3::Z,
        }),
        ..Wall::default()
    };
    let stirs = |inner_turns: bool| {
        let (a, b) = match inner_turns {
            true => (turning.clone(), Wall::default()),
            false => (Wall::default(), turning.clone()),
        };
        let mut case = Case::new(fluid(2e-5))
            .with(Place::Side(0), Condition::Wall(a))
            .with(Place::Side(1), Condition::Wall(b));
        case.turbulence = Turbulence::Sst;
        let mut torque = [0.0; 2];
        for (bends, to) in [false, true].into_iter().zip(&mut torque) {
            case.corrections.bends = bends;
            let flow = computed(&mesh, &case).unwrap();
            let outer = flow.walls.iter().filter(|w| w.place == Place::Side(1));
            *to = outer
                .map(|w| w.centre.cross(w.shear * w.area.length()).z)
                .sum::<f64>()
                .abs();
        }
        torque[1] / torque[0]
    };
    // Unstable where the inner wall turns, calm where the outer one does.
    let (fed, damped) = (stirs(true), stirs(false));
    println!("torque with bends over that without: {fed} {damped}");
    assert!(fed > 1.0 && damped < 0.9, "{fed} {damped}");
}

#[test]
fn what_does_not_go_together_is_refused() {
    let mesh = blocks([2, 2, 2], [false; 3], |p| p);
    let refused = |of: &dyn Fn(&mut Case)| {
        let mut case = Case::new(fluid(1.0));
        case.turbulence = Turbulence::Sst;
        for side in 0..2 {
            let inlet = Condition::Velocity(Velocity::Normal(0.0), Default::default());
            case = case.with(Place::Side(side), inlet);
        }
        of(&mut case);
        matches!(computed(&mesh, &case), Err(FlowError::BadInput(_)))
    };
    assert!(refused(&|c| {
        c.turbulence = Turbulence::Stresses;
        c.corrections.bends = true;
    }));
    assert!(refused(&|c| {
        c.turbulence = Turbulence::Quick;
        c.corrections.warm_layers = true;
    }));
    assert!(refused(&|c| {
        c.turbulence = Turbulence::Tunable(Tuning {
            leaves: 9.0,
            ..Tuning::USUAL
        });
    }));
    assert!(refused(&|c| {
        c.turbulence = Turbulence::Quick;
        c.corrections.onset = Onset::InPlace;
    }));
    assert!(refused(&|c| {
        c.corrections.onset = Onset::ByStream;
        c.conditions[0].1 = Condition::Wall(Wall {
            roughness: 1e-4,
            ..Wall::default()
        });
    }));
}

#[test]
fn the_kinds_agree_in_a_channel() {
    let (none, bends) = (Corrections::default(), corrected(true, false));
    agree(&[
        (Turbulence::Tunable(Tuning::USUAL), none, 0.05),
        (Turbulence::Tunable(Tuning::PLAIN), none, 0.05),
        (Turbulence::Sst, bends, 1e-3),
    ]);
}

#[test]
#[ignore = "known fault: friction at the walls is too high with the quick equation; corners, 0.6 %"]
fn the_quick_equation_and_corners_agree_in_a_channel() {
    agree(&[
        (Turbulence::Quick, Corrections::default(), 0.05),
        (Turbulence::Sst, corrected(false, true), 1e-3),
    ]);
}

fn corrected(bends: bool, corners: bool) -> Corrections {
    Corrections {
        bends,
        corners,
        ..Corrections::default()
    }
}

/// A straight channel, 40 cells from wall to wall: the first stand where the film ends, and
/// there too the kinds agree, and the corrections change next to nothing.
fn agree(others: &[(Turbulence, Corrections, f64)]) {
    let units: f64 = 508.0;
    let mesh = blocks([1, 40, 1], [true, false, true], |p| {
        DVec3::new(0.1 * p.x, 2.0 * p.y, 0.1 * p.z)
    });
    let mean = |turbulence, corrections| {
        let wall = || Condition::Wall(Wall::default());
        let mut case = Case::new(fluid(1.0 / units))
            .with(Place::Side(2), wall())
            .with(Place::Side(3), wall());
        case.drive = DVec3::X;
        case.turbulence = turbulence;
        case.corrections = corrections;
        // Set going by a force it is brought up slowly: little changes in a round long before the
        // end.
        let flow = computed_to(1e-8, &mesh, &case).unwrap();
        assert!(flow.converged, "{turbulence:?} {corrections:?}");
        flow.velocity.iter().map(|u| u.x).sum::<f64>() / 40.0
    };
    let usual = mean(Turbulence::Sst, Corrections::default());
    for (kind, corrections, within) in others.iter().copied() {
        let own = mean(kind, corrections);
        assert!(
            (own / usual - 1.0).abs() < within,
            "{kind:?} {corrections:?}: {own} {usual}"
        );
    }
}

/// In a square duct the fluctuations drive a slow flow along the diagonals into the corners;
/// without the correction nothing flows across.
#[test]
fn a_square_duct_flows_into_its_corners() {
    let n = 16;
    let mesh = blocks([1, n, n], [true, false, false], |p| {
        DVec3::new(0.1 * p.x, p.y, p.z)
    });
    let across = |corners: bool| {
        let mut case = Case::new(fluid(1.0 / 600.0));
        for side in 2..6 {
            case = case.with(Place::Side(side), Condition::Wall(Wall::default()));
        }
        case.drive = DVec3::X * 4.0;
        case.turbulence = Turbulence::Sst;
        case.corrections.corners = corners;
        let flow = computed(&mesh, &case).unwrap();
        let count = flow.velocity.len() as f64;
        let mean = flow.velocity.iter().map(|u| u.x).sum::<f64>() / count;
        // Along the diagonal through the corner at zero, a little before it.
        let near = (mesh.centre.iter().zip(&flow.velocity))
            .filter(|(c, _)| (c.y - c.z).abs() < 1e-9 && (0.1..0.3).contains(&c.y))
            .map(|(_, u)| -(u.y + u.z) / 2f64.sqrt())
            .fold(f64::MIN, f64::max);
        let most = (flow.velocity.iter())
            .map(|u| u.y.hypot(u.z))
            .fold(0.0, f64::max);
        (near / mean, most / mean)
    };
    assert!(across(false).1 < 1e-6);
    let (near, most) = across(true);
    assert!(near > 2e-3 && most < 0.06, "{near} {most}");
}

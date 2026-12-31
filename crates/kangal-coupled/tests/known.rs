// SPDX-License-Identifier: AGPL-3.0-or-later
//! Several fields in one element against closed forms
//! (docs/design/coupled-fields.md, "Known answers").

use kangal_coupled::moisture::{coarse, moisture, swollen, MoistureModel, Soaks};
use kangal_coupled::piezo::*;
use kangal_coupled::settling::{settling, Ground, SettlingModel};
use kangal_coupled::strained::{along_flux, strained, StrainedModel};
use kangal_coupled::*;
use kangal_field::vec3::V3;
use std::f64::consts::PI;

const NEVER: Stopped<'static> = &|| false;

#[track_caller]
fn near(got: f64, want: f64, off: f64) {
    println!("{got:.8e}, wanted {want:.8e}");
    assert!((got - want).abs() <= off * want.abs(), "{got} for {want}");
}

fn mesh(size: V3, n: [usize; 3]) -> Mesh {
    let (nodes, tets) = kangal_coupled::block(size, n);
    Mesh::new(&nodes, &tets, &vec![0; tets.len()]).unwrap()
}

/// The sides of the block at `at` along `axis`, seen from outside.
fn sides(mesh: &Mesh, axis: usize, at: f64) -> Vec<Side> {
    let mut out = Vec::new();
    for t in &mesh.tets {
        for face in kangal_field::TET_FACES {
            let corners = face.map(|k| t[k]);
            let is_on = |n: &u32| (mesh.nodes[*n as usize][axis] - at).abs() < 1e-9;
            if corners.iter().all(is_on) {
                out.push(mesh.side(corners).unwrap());
            }
        }
    }
    assert!(!out.is_empty());
    out
}

/// One measured set (S. Sherrit, table 5), its real parts.
const CERAMIC: Ceramic = Ceramic {
    compliance: [1.21e-5, -0.374e-5, -0.541e-5, 1.38e-5, 3.70e-5],
    charge: [-108e-9, 219e-9, 415e-9],
    permittivity: [1.06e-8, 0.977e-8],
};
const DENSITY: f64 = 7.55e-9;

fn plate(mesh: Mesh, axis: V3, volts: f64, losses: [f64; 2]) -> PiezoModel {
    let top = mesh.nodes.iter().map(|p| p[2]).fold(0.0, f64::max);
    let electrode = |name: &str, at: f64, drive| Electrode {
        name: name.into(),
        sides: sides(&mesh, 2, at),
        drive,
    };
    PiezoModel {
        bodies: vec![PiezoBody {
            made: Made::Ceramic {
                constants: CERAMIC.constants().unwrap(),
                axis,
                tangent: losses[1],
            },
            density: DENSITY,
            loss: losses[0],
        }],
        electrodes: vec![
            electrode("Bottom", 0.0, Drive::Voltage(0.0)),
            electrode("Top", top, Drive::Voltage(volts)),
        ],
        stands: Vec::new(),
        loads: Vec::new(),
        mesh,
    }
}

#[test]
fn data_sheets_are_turned_round() {
    let c = CERAMIC.constants().unwrap();
    near(c.stiffness[0][0], 152_976.56, 1e-7);
    near(c.stiffness[0][1], 89_845.24, 1e-7);
    near(c.stiffness[0][2], 95_193.18, 1e-7);
    near(c.stiffness[2][2], 147_100.74, 1e-7);
    near(c.stiffness[3][3], 27_027.03, 1e-6);
    near(c.piezo[2][0], -5.377447e-3, 1e-6);
    near(c.piezo[2][2], 11.653335e-3, 1e-6);
    near(c.piezo[0][4], 11.216216e-3, 1e-6);
    near(c.permittivity[0], 5.945270e-9, 1e-6);
    near(c.permittivity[2], 6.056391e-9, 1e-6);
    let wrong = Ceramic {
        charge: [-108e-9, 519e-9, 415e-9],
        ..CERAMIC
    };
    assert!(wrong.constants().is_err());
}

/// How much longer the block gets along each axis.
fn longer(mesh: &Mesh, moved: &[V3]) -> V3 {
    [0, 1, 2].map(|k| {
        let far = mesh.nodes.iter().map(|p| p[k]).fold(0.0, f64::max);
        let mean = |at: f64| {
            let own = mesh.nodes.iter().zip(moved);
            let own: Vec<f64> = (own.filter(|(p, _)| (p[k] - at).abs() < 1e-9))
                .map(|(_, u)| u[k])
                .collect();
            own.iter().sum::<f64>() / own.len() as f64
        };
        mean(far) - mean(0.0)
    })
}

#[test]
fn a_free_block_strains_by_its_charge_constants() {
    let model = plate(
        mesh([3.0, 2.0, 1.0], [2, 2, 1]),
        [0.0, 0.0, 1.0],
        100.0,
        [0.0; 2],
    );
    let s = steady(&model, NEVER).unwrap();
    let long = longer(&model.mesh, &s.moved);
    for (got, want) in long.into_iter().zip([3.24e-5, 2.16e-5, -2.19e-5]) {
        near(got, want, 1e-8);
    }
    near(s.charges[1], 5.862e-6, 1e-8);
    near(s.charges[0], -5.862e-6, 1e-8);
    // The higher voltage at the end of the poling: the field runs against it.
    near(s.against, 100.0, 1e-8);
    let most = s.corners.iter().flatten().flat_map(|c| c.0);
    assert!(most.fold(0.0, |m: f64, s| m.max(s.abs())) < 1e-6);

    // Poled at a slant. The field is even in a block of any size when the permittivity is
    // the same along all axes: then no flux wants out of its sides.
    let axis = [0.0, -0.5f64.sin(), 0.5f64.cos()];
    let same = Ceramic {
        permittivity: [CERAMIC.permittivity[1]; 2],
        ..CERAMIC
    };
    let slanted = |constants: Ceramic| {
        let mut model = plate(mesh([3.0, 2.0, 1.0], [2, 2, 1]), axis, 100.0, [0.0; 2]);
        model.bodies[0].made = Made::Ceramic {
            constants: constants.constants().unwrap(),
            axis,
            tangent: 0.0,
        };
        let s = steady(&model, NEVER).unwrap();
        (longer(&model.mesh, &s.moved)[2], s.charges[1])
    };
    let (long, charge) = slanted(same);
    near(long, -2.0994118e-5, 1e-6);
    near(charge, 5.862e-6, 1e-6);
    // With two of them the block lies between a plate without end, where the field is
    // even, and a thin wall, out of whose sides no flux comes.
    let (long, charge) = slanted(CERAMIC);
    assert!(-2.0994118e-5 < long && long < -2.0711406e-5, "{long}");
    assert!((5.9694355e-6..5.9764647e-6).contains(&charge), "{charge}");
}

/// Pressed, with its electrodes open: `-d33 F / C` volts.
#[test]
fn a_force_gives_a_voltage() {
    let mesh = mesh([3.0, 2.0, 1.0], [2, 2, 1]);
    let mut model = plate(mesh, [0.0, 0.0, 1.0], 0.0, [0.0; 2]);
    model.electrodes[1].drive = Drive::Open;
    let ends = [0.0, 1.0].map(|at| sides(&model.mesh, 2, at));
    model.loads = ends.into_iter().map(|s| Load::Pressure(s, 5.0)).collect();
    let s = steady(&model, NEVER).unwrap();
    near(s.voltages[1], -219e-9 * 5.0 / 0.977e-8, 1e-7);
    assert!(s.charges[1].abs() < 1e-12);
    // One end alone pushes it away.
    model.loads.truncate(1);
    let why = steady(&model, NEVER).unwrap_err().to_string();
    assert!(why.contains("restraint"), "{why}");
}

const WAVES: [f64; 3] = [2_234_970.11, 2_369_252.35, 4_738_504.7];

/// A piece of a large plate 1 mm thick, its sides held; so narrow that nothing
/// swings across it this slowly.
fn large_plate(layers: usize, volts: f64) -> PiezoModel {
    let model = plate(
        mesh([0.2, 0.2, 1.0], [1, 1, layers]),
        [0.0, 0.0, 1.0],
        volts,
        [0.0; 2],
    );
    let around = [(0, 0.0), (0, 0.2), (1, 0.0), (1, 0.2)];
    let stands = around.map(|(axis, at)| Stand {
        sides: sides(&model.mesh, axis, at),
        hold: Hold::Slide,
    });
    PiezoModel {
        stands: stands.to_vec(),
        ..model
    }
}

#[test]
fn a_plate_swings_over_its_thickness() {
    let mut last = f64::MAX;
    for (layers, off) in [(2, 0.0053), (4, 4e-4)] {
        let found = motions(&large_plate(layers, 1.0), 1, NEVER).unwrap();
        assert_eq!(found.rigid, 1);
        let one = &found.all[0];
        near(one.joined, WAVES[0], off);
        near(one.open.unwrap(), WAVES[1], off);
        let away = (one.joined / WAVES[0] - 1.0).abs();
        assert!(away < last);
        last = away;
        near(
            one.coupling().unwrap(),
            1.0 - (WAVES[0] / WAVES[1]).powi(2),
            0.05,
        );
    }
}

#[test]
fn a_plate_takes_the_current_of_its_closed_form() {
    let model = large_plate(4, 1.0);
    let [low, high] = [1e-3 * WAVES[1], 0.7 * WAVES[1]];
    let s = swing(&model, &[low, high], NEVER).unwrap();
    // For 100 mm² -121.043 ohm; here 0.04 mm².
    near(s.all[1].impedance[1], -121.043_208 * 2500.0, 2e-4);
    assert!(s.all[1].impedance[0].abs() < 1e-6 * s.all[1].impedance[1].abs());
    let held = 6.056391e-7 / 2500.0;
    let capacity = -1e3 / (2.0 * PI * low * s.all[0].impedance[1]);
    near(capacity, 1.152_430_43 * held, 1e-4);
    // With losses it takes in work.
    let mut lossy = model;
    lossy.bodies[0].loss = 0.01;
    if let Made::Ceramic { tangent, .. } = &mut lossy.bodies[0].made {
        *tangent = 0.02;
    }
    let s = swing(&lossy, &[low, WAVES[0]], NEVER).unwrap();
    assert!(s.all.iter().all(|a| a.impedance[0] > 0.0));
    near(s.all[0].impedance[0] / -s.all[0].impedance[1], 0.02, 0.2);
    assert!(s.at_least == WAVES[0] && s.all[1].moved > 10.0 * s.all[0].moved);
}

/// A layer 1 m thick, its sides held, pressed on its drained top.
#[test]
fn a_layer_settles_as_its_water_goes() {
    let mesh = mesh([200.0, 200.0, 1000.0], [1, 1, 10]);
    let ground = Ground {
        young: 10.0,
        poisson: 0.25,
        lets: 0.1,
        storage: 1e-4,
        share: 1.0,
    };
    near(ground.spreads(), 1.198_561_73, 1e-8);
    let around = [(0, 0.0), (0, 200.0), (1, 0.0), (1, 200.0), (2, 0.0)];
    let top = sides(&mesh, 2, 1000.0);
    let model = SettlingModel {
        stands: (around.iter())
            .map(|(axis, at)| Stand {
                sides: sides(&mesh, *axis, *at),
                hold: Hold::Slide,
            })
            .collect(),
        ground: vec![ground],
        loads: vec![Load::Pressure(top.clone(), 0.1)],
        drained: top,
        mesh,
    };
    let end = 0.2 * 1e6 / ground.spreads();
    let s = settling(&model, end, 20, NEVER).unwrap();
    let last = s.steps.last().unwrap();
    let of = |at: f64| {
        let own = model.mesh.nodes.iter().zip(&last.moved).zip(&last.pressure);
        let own = own.filter(|((p, _), _)| (p[2] - at).abs() < 1e-9);
        let own: Vec<(f64, f64)> = own.map(|((_, u), p)| (u[2], *p)).collect();
        let n = own.len() as f64;
        (
            own.iter().map(|o| o.0).sum::<f64>() / n,
            own.iter().map(|o| o.1).sum::<f64>() / n,
        )
    };
    near(of(0.0).1, 0.077_138_594_4, 4e-3);
    near(-of(1000.0).0, 4.205_685_01, 4e-3);
    near(s.least_step, 1391.0, 1e-2);
    // Ground and water carry the load together.
    let whole = s.carried.iter().flatten().map(|c| c[2]).fold(0.0, f64::min);
    near(whole, -0.1, 0.05);
    let mut closed = model;
    closed.drained.clear();
    assert!(settling(&closed, end, 5, NEVER).is_err());
}

#[test]
fn iron_grows_along_its_flux() {
    let mesh = mesh([10.0, 2.0, 1.0], [2, 1, 1]);
    let grows = 7e-6;
    let model = StrainedModel {
        free: vec![[along_flux(grows, [1.5, 0.0, 0.0]); 4]; mesh.tets.len()],
        stiffness: vec![isotropic(210_000.0, 0.3)],
        stands: Vec::new(),
        loads: Vec::new(),
        mesh,
    };
    let s = strained(&model, NEVER).unwrap();
    let long = longer(&model.mesh, &s.moved);
    for (got, want) in long.into_iter().zip([10.0, -1.0, -0.5]) {
        near(got, want * grows, 1e-8);
    }
    let held = StrainedModel {
        stands: [0.0, 10.0]
            .map(|at| Stand {
                sides: sides(&model.mesh, 0, at),
                hold: Hold::Along(vec![([1.0, 0.0, 0.0], 0.0)]),
            })
            .to_vec(),
        ..model
    };
    let s = strained(&held, NEVER).unwrap();
    assert!(s
        .stress
        .iter()
        .flatten()
        .all(|s| (s[0] + 1.47).abs() < 1e-6));
}

/// The same plate after 1e5 s: with few layers of elements too much goes in, and
/// that is found; with enough of them it is not.
#[test]
fn a_mesh_too_coarse_for_the_moisture_is_found() {
    for (layers, found) in [(4, true), (6, true), (16, false)] {
        let (nodes, tets) = kangal_coupled::block([0.2, 0.2, 2.0], [1, 1, layers]);
        let mesh = Mesh::new(&nodes, &tets, &vec![0; tets.len()]).unwrap();
        let model = MoistureModel {
            bodies: vec![Soaks {
                spreads: 1e-6,
                most: 0.01,
                swells: 0.6,
            }],
            start: 0.0,
            wet: vec![(sides(&mesh, 2, 0.0), 1.0), (sides(&mesh, 2, 2.0), 1.0)],
            mesh,
        };
        let all = moisture(&model, 1e5, 40, NEVER).unwrap();
        let share = all.last().unwrap().taken[0] / (0.01 * 0.2 * 0.2 * 2.0);
        assert_eq!(share > 1.05 * 0.356_823_40, found, "{layers}: {share}");
        assert_eq!(coarse(&model, &all)[0].is_some(), found, "{layers}");
    }
}

/// A plate 2 mm thick, wet on both faces.
#[test]
fn a_plate_takes_up_moisture_and_is_strained_by_it() {
    // Finer at the faces.
    let (mut nodes, tets) = kangal_coupled::block([0.2, 0.2, 2.0], [1, 1, 24]);
    for p in &mut nodes {
        p[2] = 1.0 - (0.5 * PI * p[2]).cos();
    }
    let mesh = Mesh::new(&nodes, &tets, &vec![0; tets.len()]).unwrap();
    let model = MoistureModel {
        bodies: vec![Soaks {
            spreads: 1e-6,
            most: 0.01,
            swells: 0.6,
        }],
        start: 0.0,
        wet: vec![(sides(&mesh, 2, 0.0), 1.0), (sides(&mesh, 2, 2.0), 1.0)],
        mesh,
    };
    let whole = 0.01 * 0.2 * 0.2 * 2.0;
    for (end, want) in [
        (1e5, 0.356_823_40),
        (4e5, 0.697_881_91),
        (1e6, 0.931_259_68),
    ] {
        let all = moisture(&model, end, 40, NEVER).unwrap();
        near(all.last().unwrap().taken[0] / whole, want, 5e-3);
        assert!(all
            .iter()
            .flat_map(|s| &s.full)
            .all(|f| *f > -0.05 && *f < 1.05));
    }
    let last = moisture(&model, 1e5, 40, NEVER).unwrap().pop().unwrap();
    // Held at the sides; a free plate has this and the mean of it taken away:
    // E beta / (1 - nu) (mean - c), 8.4774 MPa in the middle, -17.8110 at the faces.
    let around = [(0, 0.0), (0, 0.2), (1, 0.0), (1, 0.2)];
    let held = StrainedModel {
        free: swollen(&model, &last.full),
        stiffness: vec![isotropic(3000.0, 0.35)],
        loads: Vec::new(),
        mesh: model.mesh.clone(),
        stands: around
            .map(|(axis, at)| Stand {
                sides: sides(&model.mesh, axis, at),
                hold: Hold::Slide,
            })
            .to_vec(),
    };
    let s = strained(&held, NEVER).unwrap();
    let each = || s.stress.iter().flatten().map(|s| s[0]);
    let mean = -3000.0 * 0.6 * 0.01 / 0.65 * last.taken[0] / whole;
    near(each().fold(0.0, f64::min) - mean, -17.8110, 1e-2);
    near(each().fold(f64::MIN, f64::max) - mean, 8.4774, 2e-2);
}

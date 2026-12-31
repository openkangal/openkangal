// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fields over time against answers that are known: a half space, a coil on a
//! battery, a magnet in a pipe, a plate over two coils.

mod common;

use common::{close, grid, steps, walls};
use kangal_electro::magnetic::{
    ring, run, solve, solve_alternating, AlternatingModel, Asked, Body, Drive, DriveWay, Fed,
    MagneticMaterial, MagneticModel, Motion, Ran, Remanence, Steps, Stretch, TimedCoil, TimedModel,
    Way, Winding,
};
use kangal_electro::{ElectroMesh, Outside, RoundEdge, SolveOptions, WallEdge, MU_0, ROUND};
use kangal_linsolve::c64;
use std::collections::HashMap;
use std::f64::consts::{SQRT_2, TAU};

/// S/mm.
const COPPER: f64 = 5.8e4;

fn field<'a>(mesh: &'a ElectroMesh, regions: usize, outside: Outside) -> MagneticModel<'a> {
    MagneticModel {
        mesh,
        materials: vec![MagneticMaterial::EMPTY; regions],
        windings: Vec::new(),
        outside,
    }
}

fn go(model: &TimedModel, asked: &Asked) -> Ran {
    run(model, asked, SolveOptions::default(), &mut |_| true).unwrap()
}

/// Room, a layer of current along Y from x = 1 to 2, and metal behind it.
fn layers(metal: &[f64]) -> ElectroMesh {
    let mut xs = vec![0.0, 1.0, 2.0];
    xs.extend(metal.iter().map(|x| 2.0 + x));
    grid(&xs, &steps(0.0, 1.0, 1), &steps(0.0, 1.0, 1), |c| {
        u32::from(c[0] > 1.0) + u32::from(c[0] > 2.0)
    })
}

fn sides() -> Outside {
    use WallEdge::{Across, Along};
    walls([Across, Along, Along, Along, Across, Across])
}

fn layer(mesh: &ElectroMesh, fed: Fed) -> TimedCoil {
    let own = (0..mesh.tets.len()).filter(|t| mesh.region[*t] == 1);
    TimedCoil {
        name: "layer".into(),
        turns: 1.0,
        density: own.map(|t| (t as u32, [0.0, 1.0, 0.0])).collect(),
        fed,
    }
}

/// `E = H₀ / (σ sqrt(π D t))` on the face of a half space whose field comes
/// at 0 s.
#[test]
fn a_half_space_takes_in_a_field_that_jumps() {
    let mut deep = vec![0.2];
    while deep[deep.len() - 1] < 50.0 {
        deep.push(deep[deep.len() - 1] * 1.17 + 0.2);
    }
    let mesh = layers(&deep);
    let model = TimedModel {
        field: field(&mesh, 3, sides()),
        conductivity: vec![0.0, 0.0, COPPER],
        coils: vec![layer(&mesh, Fed::Current)],
        stretch: None,
    };
    let off = |count: f64| {
        let ran = go(
            &model,
            &Asked {
                end: 1e-3,
                steps: Steps::Equal(1e-3 / count),
                values: &|_| vec![1.0],
                breaks: Vec::new(),
                motion: Motion::Still,
            },
        );
        let (mut sum, mut corners) = (0.0, 0.0);
        for (t, at) in &ran.last.eddy {
            for (v, j) in mesh.tets[*t as usize].iter().zip(at) {
                if (mesh.nodes[*v as usize][0] - 2.0).abs() < 1e-9 {
                    sum += j[1];
                    corners += 1.0;
                }
            }
        }
        // V/mm, against the current of the layer.
        -sum / corners / COPPER / 2.626_128_66e-6 - 1.0
    };
    assert!(off(20.0).abs() < 5e-3, "{}", off(20.0));
    assert!(off(80.0).abs() < 3e-3, "{}", off(80.0));
}

/// `i = U / R (1 - exp(-t R / L))`.
#[test]
fn a_coil_on_a_battery_fills_slowly() {
    let mesh = layers(&[1.0, 2.0]);
    let mut steady = field(&mesh, 3, sides());
    let density = layer(&mesh, Fed::Current).density;
    steady.windings.push(Winding {
        name: "layer".into(),
        current: 1.0,
        turns: 1.0,
        density,
    });
    let state = solve(&steady, &SolveOptions::default()).unwrap();
    let inductance = state.inductance[0][0];
    let (resistance, voltage) = (0.02, 0.1);
    let tau = inductance / resistance;
    let model = TimedModel {
        field: field(&mesh, 3, sides()),
        conductivity: vec![0.0; 3],
        coils: vec![layer(&mesh, Fed::Voltage(resistance))],
        stretch: None,
    };
    let ran = go(
        &model,
        &Asked {
            end: 3.0 * tau,
            steps: Steps::Fitted {
                first: 1e-4 * tau,
                longest: tau,
                within: 1e-5,
            },
            values: &|_| vec![voltage],
            breaks: Vec::new(),
            motion: Motion::Still,
        },
    );
    for r in ran.rows.iter().skip(1) {
        let known = voltage / resistance * (1.0 - (-r.t / tau).exp());
        assert!((r.currents[0] - known).abs() < 5.0 * 2e-3, "{} s", r.t);
    }
    assert!(ran.rows.len() < 400, "{}", ran.rows.len());
}

/// After some periods the heat is that of the field at one frequency.
#[test]
fn a_sine_heats_as_the_alternating_field_does() {
    let mesh = layers(&steps(0.0, 2.0, 12)[1..]);
    let skin = 0.5;
    let frequency = 1.0 / (std::f64::consts::PI * MU_0 * COPPER * skin * skin);
    let density = layer(&mesh, Fed::Current).density;
    let known = solve_alternating(
        &AlternatingModel {
            mesh: &mesh,
            materials: vec![MagneticMaterial::EMPTY; 3],
            conductivity: vec![0.0, 0.0, COPPER],
            sheets: vec![None; 3],
            cores: vec![None; 3],
            drives: vec![Drive {
                name: "layer".into(),
                current: c64::new(5.0, 0.0),
                way: DriveWay::Wound {
                    turns: 1.0,
                    density,
                    wire: None,
                },
            }],
            ends: Vec::new(),
            outside: sides(),
            frequency,
            by_skin: Vec::new(),
            coats: Vec::new(),
            circuits: Vec::new(),
        },
        &SolveOptions::default(),
    );
    let model = TimedModel {
        field: field(&mesh, 3, sides()),
        conductivity: vec![0.0, 0.0, COPPER],
        coils: vec![layer(&mesh, Fed::Current)],
        stretch: None,
    };
    const EACH: usize = 60;
    let ran = go(
        &model,
        &Asked {
            end: 10.0 / frequency,
            steps: Steps::Equal(1.0 / frequency / EACH as f64),
            values: &|t| vec![5.0 * SQRT_2 * (TAU * frequency * t).sin()],
            breaks: Vec::new(),
            motion: Motion::Still,
        },
    );
    let last = &ran.rows[ran.rows.len() - EACH..];
    let mean = last.iter().map(|r| r.heat).sum::<f64>() / EACH as f64;
    close(mean, known.unwrap().losses[2], 0.02);
}

/// Only its weight: 1 mm down after `sqrt(2 s / g)`, and up again with half
/// of the speed.
#[test]
fn a_body_without_a_field_falls_and_bounces() {
    let at = [0.0, 1.0, 2.0, 4.0, 6.0, 7.0, 8.0];
    let mesh = grid(&at, &at, &at, |c| {
        u32::from(c.iter().all(|v| *v > 2.0 && *v < 6.0))
    });
    let options = SolveOptions::default();
    let stretch = Stretch::new(&mesh, &[1], [0.0, 0.0, 1.0], &options).unwrap();
    assert!(stretch.range()[0] < -1.0 && stretch.range()[1] > 1.0);
    let model = TimedModel {
        field: field(&mesh, 2, walls([WallEdge::Along; 6])),
        conductivity: vec![0.0; 2],
        coils: Vec::new(),
        stretch: Some(&stretch),
    };
    let ran = go(
        &model,
        &Asked {
            end: 0.02,
            steps: Steps::Fitted {
                first: 1e-4,
                longest: 1e-3,
                within: 1e-3,
            },
            values: &|_| Vec::new(),
            breaks: Vec::new(),
            motion: Motion::Free(Body {
                mass: 1.0,
                load: -9.806_65,
                stiffness: 0.0,
                damping: 0.0,
                ends: [-1.0, 0.0],
                back: 0.5,
                start: 0.0,
            }),
        },
    );
    let [t, speed] = ran.hits[0];
    close(t, 0.014_280_8, 1e-3);
    close(speed, -140.047, 1e-3);
    let after = 0.02 - t;
    let known = -1.0 + 0.5 * 140.047 * after - 0.5 * 9806.65 * after * after;
    let last = ran.rows.last().unwrap();
    assert!((last.way - known).abs() < 3e-3, "{} {known}", last.way);
}

/// Around Z with circles where the squares of `xs` are.
fn bent(xs: &[f64], zs: &[f64], region: impl Fn(f64, f64) -> u32) -> ElectroMesh {
    let mut mesh = grid(xs, xs, zs, |c| region(c[0].abs().max(c[1].abs()), c[2]));
    for p in &mut mesh.nodes {
        let far = p[0].hypot(p[1]);
        if far > 0.0 {
            let part = p[0].abs().max(p[1].abs()) / far;
            (p[0], p[1]) = (part * p[0], part * p[1]);
        }
    }
    mesh
}

/// What of a wound ring around Z in the region `coil` lies in `part`, a quarter of `whole`:
/// its wires are cut there, so by itself it is no ring.
fn cut_ring(whole: &ElectroMesh, part: &ElectroMesh, coil: u32) -> Vec<(u32, [f64; 3])> {
    let axis = [[0.0; 3], [0.0, 0.0, 1.0]];
    let options = SolveOptions::default();
    let flow = ring(whole, &[coil], axis, Way::Wound, &[1.0; 4], &options).unwrap();
    // Both are split in the same way, so each element is there again.
    let at = |mesh: &ElectroMesh, t: usize| mesh.centre(t).map(|v| (v * 1e6).round() as i64);
    let own: HashMap<[i64; 3], u32> = (0..part.tets.len())
        .filter(|t| part.region[*t] == coil)
        .map(|t| (at(part, t), t as u32))
        .collect();
    let density: Vec<(u32, [f64; 3])> = (flow.density.iter())
        .filter_map(|(t, j)| Some((*own.get(&at(whole, *t as usize))?, *j)))
        .collect();
    assert_eq!(density.len(), own.len());
    assert_eq!(4 * density.len(), flow.density.len());
    density
}

/// A quarter around Z with circles where the squares of `rs` are.
fn quarter(rs: &[f64], zs: &[f64], region: impl Fn(f64, f64) -> u32) -> (ElectroMesh, Outside) {
    let mut mesh = bent(rs, zs, region);
    for f in &mut mesh.outer {
        if [1, 3].contains(&f.side) {
            f.side = ROUND;
        }
    }
    let outside = Outside {
        radius: rs[rs.len() - 1],
        free: [true, true, false],
        walls: [WallEdge::Along; 6],
        round: RoundEdge::Open,
    };
    (mesh, outside)
}

/// M. H. Partovi and E. J. Morris, Can. J. Phys. 84 (2006) 253: a magnet of
/// 0.67 A m² falls with 0.119 m/s in a copper pipe; as a sheet of current its
/// brake is 0.506330 N s/m. Their pipe is long: ends of the room at 28 mm would
/// push a magnet out of the middle by 3 % of its brake.
#[test]
fn a_magnet_in_a_pipe_is_held_back_as_known() {
    let rs = [0.0, 1.6, 3.2, 4.8, 6.3, 7.29, 7.96, 10.0, 16.0];
    let up = [1.6, 3.2, 4.8, 6.4, 8.5, 11.0, 14.0, 20.0, 40.0];
    let mut zs: Vec<f64> = up.iter().rev().map(|z| -z).collect();
    zs.push(0.0);
    zs.extend(up);
    let (mesh, outside) = quarter(&rs, &zs, |r, z| {
        if r < 6.3 && z.abs() < 3.2 {
            1
        } else {
            2 * u32::from(r > 7.29 && r < 7.96)
        }
    });
    let own = (0..mesh.tets.len()).filter(|t| mesh.region[*t] == 1);
    let volume = 4.0 * own.map(|t| mesh.volume(t)).sum::<f64>();
    let mut field = field(&mesh, 3, outside);
    // A mm² over mm³.
    field.materials[1].remanence = Remanence::Along([0.0, 0.0, MU_0 * 0.67e6 / volume]);
    let options = SolveOptions::default();
    let stretch = Stretch::new(&mesh, &[1], [0.0, 0.0, 1.0], &options).unwrap();
    let model = TimedModel {
        field,
        conductivity: vec![0.0, 0.0, 5.08e4],
        coils: Vec::new(),
        stretch: Some(&stretch),
    };
    let speed = 118.5;
    let ran = go(
        &model,
        &Asked {
            end: 2e-3,
            steps: Steps::Equal(2.5e-4),
            values: &|_| Vec::new(),
            breaks: Vec::new(),
            motion: Motion::Speed(speed),
        },
    );
    let force = 4.0 * ran.rows.last().unwrap().force;
    close(force, -0.506_330e-3 * speed, 0.03);
    // At rest nothing brakes it, and no magnet pushes itself.
    let still = 4.0 * ran.rows[0].force;
    assert!(still.abs() < 0.01 * force.abs(), "{still} of {force}");
    // What is lost by the way is the heat in the pipe.
    let heat = 4.0 * ran.rows.last().unwrap().heat;
    close(heat, -force * speed * 1e-3, 0.03);
}

/// H. Karl and others, public problem 28: an aluminium plate of 0.107 kg over
/// two coils with 20 A at 50 Hz from 0 s on, its underside at `low`. A quarter.
fn plate(low: f64, end: f64, motion: Motion) -> Ran {
    let rs = [0.0, 13.5, 27.0, 41.0, 55.0, 65.0, 80.0, 95.0, 140.0, 220.0];
    let above = [8.0, 33.0, 83.0, 153.0].map(|z| low + 3.0 + z);
    let mut zs = vec![-200.0, -110.0, -52.0, -26.0, -8.0, 0.0];
    // Elements in the gap no thicker than 4 mm.
    let layers = (low / 4.0).ceil();
    zs.extend((1..=layers as usize).map(|k| low * k as f64 / layers));
    zs.push(low + 3.0);
    zs.extend(above);
    let region = |r: f64, z: f64| {
        let deep = z > -52.0 && z < 0.0;
        if deep && r > 27.0 && r < 55.0 {
            1
        } else if deep && r > 80.0 && r < 95.0 {
            2
        } else {
            3 * u32::from(z > low && z < low + 3.0 && r < 65.0)
        }
    };
    let (mesh, outside) = quarter(&rs, &zs, region);
    let mut both: Vec<f64> = rs[1..].iter().rev().map(|r| -r).collect();
    both.extend(rs);
    let whole = bent(&both, &zs, region);
    let options = SolveOptions::default();
    let coil = |region: u32, turns: f64| TimedCoil {
        name: format!("coil {region}"),
        turns,
        density: cut_ring(&whole, &mesh, region),
        fed: Fed::Current,
    };
    let stretch = Stretch::new(&mesh, &[3], [0.0, 0.0, 1.0], &options).unwrap();
    let model = TimedModel {
        field: field(&mesh, 4, outside),
        conductivity: vec![0.0, 0.0, 0.0, 3.4e4],
        coils: vec![coil(1, 960.0), coil(2, 576.0)],
        stretch: Some(&stretch),
    };
    go(
        &model,
        &Asked {
            end,
            steps: Steps::Equal(5e-4),
            values: &|t| {
                let i = 20.0 * (TAU * 50.0 * t).sin();
                vec![i, -i]
            },
            breaks: Vec::new(),
            motion,
        },
    )
}

/// Steps in a period of the current.
const PERIOD: usize = 40;

/// At 3.8 mm it is pushed up with 3.273 N in the mean (by rings).
#[test]
fn a_plate_over_two_coils_is_pushed_up_as_known() {
    let ran = plate(3.8, 0.1, Motion::Speed(0.0));
    let last = &ran.rows[ran.rows.len() - PERIOD..];
    let mean = 4.0 * last.iter().map(|r| r.force).sum::<f64>() / PERIOD as f64;
    close(mean, 3.273, 0.08);
}

/// A quarter of the plate, free to rise.
fn in_flight(damping: f64, ends: [f64; 2]) -> Motion {
    let mass = 0.107 / 4.0;
    Motion::Free(Body {
        mass,
        load: -9.81 * mass,
        stiffness: 0.0,
        damping,
        ends,
        back: 0.0,
        start: 0.0,
    })
}

/// From 3.8 mm it rises to 18.2 mm first (measured). Its first 60 ms are not
/// asked for: all computations start earlier than the plate that was
/// measured, and nobody has told why (docs/design/moving-fields.md).
#[test]
#[ignore = "long: some hundred fields with a new factor each"]
fn the_plate_in_flight_has_the_first_top_that_was_measured() {
    let ran = plate(3.8, 0.11, in_flight(0.0, [0.0, 40.0]));
    assert_eq!(ran.ended, None);
    let ways = ran.rows.iter().map(|r| r.way);
    let top = 3.8 + ways.fold(0.0, f64::max);
    close(top, 18.2, 0.12);
}

/// It floats at 11.3 mm (measured). A damper, which holds nothing up, brings
/// it to rest sooner.
#[test]
#[ignore = "long: some hundred fields with a new factor each"]
fn the_plate_floats_where_it_was_measured() {
    // About critical for a quarter that swings at 6 to 7 Hz, N s/mm.
    let ran = plate(11.0, 0.4, in_flight(2e-3, [-6.0, 20.0]));
    assert_eq!(ran.ended, None);
    let last = &ran.rows[ran.rows.len() - PERIOD..];
    let mean = 11.0 + last.iter().map(|r| r.way).sum::<f64>() / PERIOD as f64;
    close(mean, 11.3, 0.03);
}

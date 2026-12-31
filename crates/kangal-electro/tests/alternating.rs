// SPDX-License-Identifier: AGPL-3.0-or-later
//! Alternating currents where the field is known exactly: flat layers with
//! the current along Y, the field along Z and the skin along X.

mod common;

use common::{close, column, grid, layered_column, steps, walls, HALF, WHOLE};
use kangal_electro::magnetic::{
    between, skin_depth, skins, solid_drives, solve, solve_alternating, solve_alternating_on,
    AlternatingModel, AlternatingState, BhCurve, Circuit, Coat, CoreLoss, Drive, DriveWay, Law,
    MagneticMaterial, MagneticModel, Member, Remanence, RoundWire, Sheets, Terminal, Winding,
};
use kangal_electro::{ElectroError, ElectroMesh, Outside, SolveOptions, WallEdge, MU_0};
use kangal_linsolve::c64;
use std::f64::consts::PI;

const EMPTY: MagneticMaterial = MagneticMaterial::EMPTY;
/// S/mm.
const COPPER: f64 = 5.8e4;
/// mm.
const SKIN: f64 = 0.5;

/// 4 x 2 x 1 mm: room, 1 from x = 1 to 2, 2 beyond; fine where the skin is.
fn layers() -> ElectroMesh {
    let mut xs = steps(0.0, 1.0, 1);
    xs.extend(steps(1.0, 3.0, 16).into_iter().skip(1));
    xs.extend([3.5, 4.0]);
    grid(&xs, &steps(0.0, 2.0, 2), &steps(0.0, 1.0, 2), |c| {
        u32::from(c[0] > 1.0) + u32::from(c[0] > 2.0)
    })
}

/// No field on the side x = 0; none leaves through x = 4.
fn sides() -> Outside {
    use WallEdge::{Across, Along};
    walls([Across, Along, Along, Along, Across, Across])
}

/// The frequency at which copper has the skin asked for.
fn frequency() -> f64 {
    (skin_depth(1.0, 1.0, COPPER) / SKIN).powi(2)
}

fn turning() -> f64 {
    std::f64::consts::TAU * frequency()
}

/// `tanh` of `(1 + j) x`.
fn tanh(x: f64) -> c64 {
    let (a, b) = (2.0 * x, 2.0 * x);
    c64::new(a.sinh(), b.sin()) / (a.cosh() + b.cos())
}

/// `(1 + j) ρ / δ`: what the face of thick copper sets against a field.
fn face() -> c64 {
    c64::new(1.0, 1.0) / (COPPER * SKIN)
}

fn near(a: c64, b: c64, part: f64) {
    let off = (a - b).norm_sqr().sqrt() / b.norm_sqr().sqrt();
    assert!(off < part, "{a} instead of {b}: {off:.1e}");
}

/// The triangles of `region` on the side `side` of the room.
fn on_side(mesh: &ElectroMesh, region: u32, side: u8) -> Vec<[u32; 3]> {
    let own = mesh.nodes_of(|t| mesh.region[t] == region);
    let faces = mesh.outer.iter().filter(|f| f.side == side);
    let all = faces.map(|f| f.nodes);
    all.filter(|f| f.iter().all(|v| own[*v as usize])).collect()
}

fn model(mesh: &ElectroMesh, drives: Vec<Drive>, conductivity: [f64; 3]) -> AlternatingModel<'_> {
    AlternatingModel {
        mesh,
        materials: vec![EMPTY; 3],
        conductivity: conductivity.to_vec(),
        sheets: vec![None; 3],
        cores: vec![None; 3],
        drives,
        ends: Vec::new(),
        outside: sides(),
        frequency: frequency(),
        by_skin: Vec::new(),
        coats: Vec::new(),
        circuits: Vec::new(),
    }
}

fn wound(mesh: &ElectroMesh, current: f64) -> Drive {
    let own = (0..mesh.tets.len()).filter(|t| mesh.region[*t] == 1);
    Drive {
        name: "layer".into(),
        current: c64::new(current, 0.0),
        way: DriveWay::Wound {
            turns: 1.0,
            density: own.map(|t| (t as u32, [0.0, 1.0, 0.0])).collect(),
            wire: None,
        },
    }
}

fn solved(model: &AlternatingModel) -> AlternatingState {
    solve_alternating(model, &SolveOptions::default()).unwrap()
}

/// A bar in a slot of iron: `Z = α ρ l coth(α h) / b`, and the field beyond
/// it (W. V. Lyon, Transient Analysis of Alternating-Current Machinery,
/// 1954).
#[test]
fn a_bar_in_a_slot_has_the_resistance_of_its_skin() {
    let mesh = layers();
    let into = Terminal {
        name: "in".into(),
        faces: on_side(&mesh, 1, 2),
    };
    let options = SolveOptions::default();
    let own = solid_drives(
        &mesh,
        &sides(),
        &[0.0, COPPER, 0.0],
        &[into],
        &on_side(&mesh, 1, 3),
        &options,
    )
    .unwrap();
    assert_eq!((own.drives.len(), own.inside.as_slice()), (1, &[false][..]));
    let drive = Drive {
        name: "bar".into(),
        current: c64::new(3.0, 0.0),
        way: DriveWay::Solid(own.drives[0].clone()),
    };
    let model = AlternatingModel {
        ends: own.faces,
        ..model(&mesh, vec![drive], [0.0, COPPER, 0.0])
    };
    let s = solved(&model);
    let bar = face() * 2.0 / tanh(1.0 / SKIN);
    let beyond = c64::new(0.0, turning() * MU_0 * 2.0 * 2.0);
    near(s.impedance[0][0], bar + beyond, 1e-3);
    close(s.losses[1], 9.0 * bar.re, 1e-3);
    assert!(s.balance < 1e-6, "{}", s.balance);
    let mesh_of = skins(&model, &s)[1].unwrap();
    close(mesh_of.depth, SKIN, 1e-9);
    // 0.125 mm across the skin, however long the elements are along it: 1 mm,
    // so that half a degree in the flow of energy is 0.01 mm.
    close(mesh_of.size, 0.125, 0.1);
    close(mesh_of.ratio, mesh_of.size / SKIN, 1e-9);
}

/// A plate on a perfect conductor in the field of a layer of current: its
/// face sets `α ρ tanh(α d)` against it.
#[test]
fn a_plate_is_heated_by_the_currents_in_its_skin() {
    let mesh = layers();
    let s = solved(&model(&mesh, vec![wound(&mesh, 5.0)], [0.0, 0.0, COPPER]));
    let plate = face() * tanh(2.0 / SKIN);
    close(s.losses[2], 25.0 * 2.0 * plate.re, 2e-3);
    // The layer sees it, and the field in itself.
    let own = c64::new(0.0, turning() * MU_0 * 2.0 / 3.0);
    near(s.impedance[0][0], plate * 2.0 + own, 2e-3);
    assert!(s.balance < 1e-6);
}

#[test]
fn sheets_lose_what_their_thickness_lets_flow() {
    let mesh = layers();
    let sheets = Sheets {
        thickness: 0.1,
        conductivity: 2e3,
    };
    let model = AlternatingModel {
        sheets: vec![None, None, Some(sheets)],
        ..model(&mesh, vec![wound(&mesh, 5.0)], [0.0; 3])
    };
    let s = solved(&model);
    let density = 2e3 * (turning() * 0.1 * MU_0 * 5.0).powi(2) / 12.0;
    close(s.losses[2], density * 4.0, 1e-7);
    // The field is that of the steady current.
    close(
        s.impedance[0][0].im,
        turning() * MU_0 * 2.0 * (1.0 / 3.0 + 2.0),
        1e-7,
    );
}

/// Eight layers of eight wires in the slot, which lies between the side
/// without a field and the one behind which there is none.
fn layers_of_wire(mesh: &ElectroMesh, wire: Option<RoundWire>) -> Drive {
    let mut own = wound(mesh, 0.1);
    if let DriveWay::Wound { turns, wire: w, .. } = &mut own.way {
        (*turns, *w) = (64.0, wire);
    }
    own
}

/// The field grows evenly over the layers, so its loss in round wires is
/// known, and foils of the same section lose nearly as much (P. L. Dowell,
/// Proc. IEE 113 (1966) 1387).
#[test]
fn the_layers_of_a_winding_lose_as_dowell_says() {
    let mesh = layers();
    let wire = RoundWire {
        diameter: 0.1,
        strands: 1.0,
        conductivity: COPPER,
    };
    let steady = 64.0 * 2.0 / (COPPER * wire.section());
    let run = |wire, times: f64| {
        let drives = vec![layers_of_wire(&mesh, wire)];
        solved(&AlternatingModel {
            frequency: times * frequency(),
            ..model(&mesh, drives, [0.0; 3])
        })
    };
    // Foils as thick as squares of the same section, thinned by the gaps.
    let dowell = |times: f64| {
        let side = PI.sqrt() / 2.0 * 0.1;
        let d = side / (SKIN / times.sqrt()) * (side / 0.125).sqrt();
        let (a, b) = (2.0 * d, d);
        let alone = d * (a.sinh() + a.sin()) / (a.cosh() - a.cos());
        let near = 2.0 * d * (b.sinh() - b.sin()) / (b.cosh() + b.cos());
        alone + 63.0 / 3.0 * near
    };
    for times in [1.0, 16.0, 36.0] {
        let s = run(Some(wire), times);
        let more = s.impedance[0][0].re / steady;
        close(more, dowell(times) - 1.0, 0.08);
        // What the resistance says is the heat there is.
        close(s.losses[1], 0.01 * s.impedance[0][0].re, 1e-9);
        assert_eq!(run(None, times).losses[1], 0.0);
    }
    // Slowly, the loss grows with the square of the frequency.
    let [a, b] = [0.01, 0.02].map(|t| run(Some(wire), t).losses[1]);
    close(b, 4.0 * a, 1e-3);
    // Two strands in a turn lose twice as much in the field, which is the
    // same for the same current in a turn.
    let twice = RoundWire {
        diameter: 0.05,
        strands: 2.0,
        ..wire
    };
    let [one, two] =
        [1.0, 2.0].map(|strands| run(Some(RoundWire { strands, ..twice }), 0.01).losses[1]);
    close(two, 2.0 * one, 1e-2);
}

#[test]
fn a_core_loses_what_its_data_sheet_says() {
    let mesh = layers();
    let core = CoreLoss {
        density: 3e-4,
        frequency: 1e5,
        flux: 2e-7,
        powers: [1.5, 2.5],
    };
    let model = AlternatingModel {
        cores: vec![None, None, Some(core)],
        ..model(&mesh, vec![wound(&mesh, 5.0)], [0.0; 3])
    };
    let s = solved(&model);
    let peak = 2f64.sqrt() * MU_0 * 5.0;
    let density = 3e-4 * (frequency() / 1e5).powf(1.5) * (peak / 2e-7).powf(2.5);
    close(s.losses[2], 4.0 * density, 1e-7);
    assert!((core.at(1e5, 2e-7) - 3e-4).abs() < 1e-18);
}

#[test]
fn iron_with_a_straight_curve_is_straight() {
    let mesh = layers();
    let line = [0.5, 1.0, 5.0, 20.0].map(|h| [h, 1000.0 * MU_0 * h]);
    let curve = MagneticMaterial {
        law: Law::Curve(BhCurve::new(&line).unwrap()),
        remanence: Remanence::None,
    };
    let of = |iron: MagneticMaterial| {
        solved(&AlternatingModel {
            materials: vec![EMPTY, EMPTY, iron],
            ..model(&mesh, vec![wound(&mesh, 5.0)], [0.0; 3])
        })
    };
    let [a, b] = [of(curve), of(MagneticMaterial::straight(1000.0))];
    near(a.impedance[0][0], b.impedance[0][0], 5e-3);
}

/// Slowly swinging, a bar that ends in the room is the one of the steady
/// current.
#[test]
fn a_slow_current_is_a_steady_one() {
    let xs = [0.0, 2.0, 3.0, 4.0, 6.0];
    let mesh = grid(&xs, &xs, &steps(0.0, 8.0, 8), |c| {
        let inner = |v: f64| v > 2.0 && v < 4.0;
        u32::from(inner(c[0]) && inner(c[1]) && inner(c[2] / 2.0 + 1.0))
    });
    let outside = walls([WallEdge::Along; 6]);
    // The ends are at z = 2 and 6.
    let at = |z: f64| -> Vec<[u32; 3]> {
        let on = mesh.nodes_of(|t| mesh.region[t] == 1);
        let own = |v: u32| on[v as usize] && (mesh.nodes[v as usize][2] - z).abs() < 1e-9;
        let mut out = Vec::new();
        for (t, n) in mesh.tets.iter().enumerate() {
            if mesh.region[t] != 1 {
                continue;
            }
            for f in kangal_field::TET_FACES {
                let f = f.map(|k| n[k]);
                if f.iter().all(|v| own(*v)) {
                    out.push(f);
                }
            }
        }
        out
    };
    let into = Terminal {
        name: "in".into(),
        faces: at(2.0),
    };
    let options = SolveOptions::default();
    let conductivity = [0.0, COPPER];
    let terminals = [into];
    let own = solid_drives(
        &mesh,
        &outside,
        &conductivity,
        &terminals,
        &at(6.0),
        &options,
    );
    let own = own.unwrap();
    assert_eq!(own.inside, [true]);
    let steady = between(&mesh, &[1], &terminals, &at(6.0), &conductivity, &options);
    let steady = steady.unwrap().remove(0);
    let model = AlternatingModel {
        mesh: &mesh,
        materials: vec![EMPTY; 2],
        conductivity: conductivity.to_vec(),
        sheets: vec![None; 2],
        cores: vec![None; 2],
        drives: vec![Drive {
            name: "bar".into(),
            current: c64::new(1.0, 0.0),
            way: DriveWay::Solid(own.drives[0].clone()),
        }],
        ends: own.faces,
        outside,
        frequency: 1.0,
        by_skin: Vec::new(),
        coats: Vec::new(),
        circuits: Vec::new(),
    };
    let s = solved(&model);
    close(s.impedance[0][0].re, 4.0 / (4.0 * COPPER), 1e-4);
    close(steady.resistance, 4.0 / (4.0 * COPPER), 1e-8);
    let still = MagneticModel {
        mesh: &mesh,
        materials: vec![EMPTY; 2],
        windings: vec![Winding {
            name: "bar".into(),
            current: 1.0,
            turns: 1.0,
            density: steady.density,
        }],
        outside,
    };
    let still = solve(&still, &options).unwrap();
    // The current leaves the ends for the room as the steady one does.
    let inductance = s.impedance[0][0].im / std::f64::consts::TAU;
    close(inductance, still.inductance[0][0], 5e-3);
}

/// A small current on top of a steady one that fills the iron meets the slope
/// of the curve there, not `B / H`.
#[test]
fn a_small_current_meets_the_slope_of_a_steady_field() {
    let mesh = layers();
    let line = [[0.2, 1.0e-6], [0.3, 1.2e-6], [1.0, 1.5e-6], [6.0, 1.7e-6]];
    let iron = MagneticMaterial {
        law: Law::Curve(BhCurve::new(&line).unwrap()),
        remanence: Remanence::None,
    };
    let steady = MagneticModel {
        mesh: &mesh,
        materials: vec![EMPTY, EMPTY, iron.clone()],
        windings: vec![Winding {
            name: "layer".into(),
            current: 0.6,
            turns: 1.0,
            density: match wound(&mesh, 1.0).way {
                DriveWay::Wound { density, .. } => density,
                DriveWay::Solid(_) => Vec::new(),
            },
        }],
        outside: sides(),
    };
    let options = SolveOptions::default();
    let steady = solve(&steady, &options).unwrap();
    let small = AlternatingModel {
        materials: vec![EMPTY, EMPTY, iron],
        ..model(&mesh, vec![wound(&mesh, 1e-3)], [0.0; 3])
    };
    let s = solve_alternating_on(&small, Some(&steady.slopes), &options).unwrap();
    let inductance = s.impedance[0][0].im / turning();
    // The slopes are those of the middle of each element.
    close(inductance, steady.inductance[0][0], 1e-3);
    assert_eq!(s.rounds, 1);
}

/// 3 A at `frequency` through region 1, from one flat end to the other.
fn through(mesh: &ElectroMesh, outside: Outside, frequency: f64) -> AlternatingState {
    let into = Terminal {
        name: "in".into(),
        faces: on_side(mesh, 1, 4),
    };
    let out = on_side(mesh, 1, 5);
    let options = SolveOptions::default();
    let own = solid_drives(mesh, &outside, &[0.0, COPPER], &[into], &out, &options).unwrap();
    let s = solved(&AlternatingModel {
        mesh,
        materials: vec![EMPTY; 2],
        conductivity: vec![0.0, COPPER],
        sheets: vec![None; 2],
        cores: vec![None; 2],
        drives: vec![Drive {
            name: "bar".into(),
            current: c64::new(3.0, 0.0),
            way: DriveWay::Solid(own.drives[0].clone()),
        }],
        ends: own.faces,
        outside,
        frequency,
        by_skin: Vec::new(),
        coats: Vec::new(),
        circuits: Vec::new(),
    });
    close(s.losses[1], 9.0 * s.impedance[0][0].re, 1e-6);
    s
}

fn size_of_wire(mesh: &ElectroMesh) -> f64 {
    let own = (0..mesh.tets.len()).filter(|t| mesh.region[*t] == 1);
    own.map(|t| mesh.volume(t)).sum()
}

/// A bar through a room that goes on around it to infinity: its voltage has
/// a place to count from, and what the current puts in is the heat. Half of
/// it, cut along a plane of symmetry, sets twice as much against its current.
#[test]
fn a_bar_through_an_open_column_has_a_resistance() {
    let middle = |c: [f64; 3]| c[0].abs() < 1.0 && c[1].abs() < 1.0;
    let of = |xs: &[f64], frequency| {
        let (mesh, outside) = column([xs, &WHOLE], [WallEdge::Across; 2], middle);
        let z = through(&mesh, outside, frequency).impedance[0][0];
        (z, 1.0 / (size_of_wire(&mesh) * COPPER))
    };
    let (slow, steady) = of(&WHOLE, 1.0);
    close(slow.re, steady, 1e-4);
    let (whole, _) = of(&WHOLE, 20_000.0);
    assert!(whole.re > 1.1 * steady && whole.im > 0.0);
    // Where the elements follow the skin well: those of the halves differ.
    let [(half, _), (whole, _)] = [&HALF[..], &WHOLE].map(|xs| of(xs, 8_000.0));
    near(half, whole * 2.0, 0.02);
}

/// Also when the triangles of the round side lie askew: what the current does there must
/// not leave charges. They would be at the nodes between the flat ends, and go back along
/// edges in the order of the elements: with those in the middle first, through the bar.
#[test]
fn a_round_side_that_is_askew_does_not_disturb_a_bar() {
    let middle = |c: [f64; 3]| c[0].abs() < 1.0 && c[1].abs() < 1.0;
    let across = [WallEdge::Across; 2];
    let (mut mesh, outside) = layered_column([&WHOLE, &WHOLE], 3, across, middle);
    for p in &mut mesh.nodes {
        if p[0].hypot(p[1]) > 5.9 && (p[2] - 1.0 / 3.0).abs() < 0.1 {
            // One layer of the two, and further out on one side than on the other: the
            // charges of what is even up and down would cancel.
            let part = 1.0 + 0.02 * (6.0 + p[0]);
            (p[0], p[1]) = (part * p[0], part * p[1]);
        }
    }
    let layer = mesh.tets.len() / 3;
    mesh.tets.rotate_left(layer);
    mesh.region.rotate_left(layer);
    let s = through(&mesh, outside, 1.0);
    let even = 3.0 / size_of_wire(&mesh);
    // Slow, the current is even; the loss would show the square of what is not.
    let off = (0..mesh.tets.len())
        .filter(|t| mesh.region[*t] == 1)
        .map(|t| (s.current[t][0][2] / even - 1.0).abs())
        .fold(0.0, f64::max);
    assert!(off < 1e-3, "{off:.1e}");
}

/// A bar beside a flat side the field runs along: slow, it has the inductance
/// of the steady field.
#[test]
fn a_bar_beside_a_flat_side_has_its_mirror_too() {
    let wire = |c: [f64; 3]| (2.0..3.0).contains(&c[0]) && c[1].abs() < 1.0;
    let (mesh, outside) = column([&HALF, &WHOLE], [WallEdge::Along; 2], wire);
    let swinging = through(&mesh, outside, 1.0).impedance[0][0];
    let own = (0..mesh.tets.len()).filter(|t| mesh.region[*t] == 1);
    let density = 1.0 / size_of_wire(&mesh);
    let still = MagneticModel {
        mesh: &mesh,
        materials: vec![EMPTY; 2],
        windings: vec![Winding {
            name: "bar".into(),
            current: 1.0,
            turns: 1.0,
            density: own.map(|t| (t as u32, [0.0, 0.0, density])).collect(),
        }],
        outside,
    };
    let still = solve(&still, &SolveOptions::default()).unwrap();
    close(swinging.re, density / COPPER, 1e-4);
    let inductance = swinging.im / std::f64::consts::TAU;
    close(inductance, still.inductance[0][0], 1e-3);
}

#[test]
fn what_cannot_be_is_refused() {
    let mesh = layers();
    let refused = |m: AlternatingModel| {
        let found = solve_alternating(&m, &SolveOptions::default());
        assert!(matches!(found, Err(ElectroError::BadValue(_))));
    };
    refused(AlternatingModel {
        frequency: 0.0,
        ..model(&mesh, Vec::new(), [0.0; 3])
    });
    refused(model(&mesh, Vec::new(), [0.0, -1.0, 0.0]));
    // A current across a side the field stands on.
    let into = Terminal {
        name: "in".into(),
        faces: on_side(&mesh, 1, 4),
    };
    let found = solid_drives(
        &mesh,
        &sides(),
        &[0.0, COPPER, 0.0],
        &[into],
        &on_side(&mesh, 1, 3),
        &SolveOptions::default(),
    );
    assert!(matches!(found, Err(ElectroError::NoWay(_))));
}

/// The bar of the slot by its skin alone: all of its current runs along the
/// face at x = 2, where the field is, and meets `α ρ l / b`.
#[test]
fn a_bar_by_its_skin_is_one_without_end() {
    let mesh = layers();
    let into = Terminal {
        name: "in".into(),
        faces: on_side(&mesh, 1, 2),
    };
    let own = solid_drives(
        &mesh,
        &sides(),
        &[0.0, COPPER, 0.0],
        &[into],
        &on_side(&mesh, 1, 3),
        &SolveOptions::default(),
    )
    .unwrap();
    let drive = Drive {
        name: "bar".into(),
        current: c64::new(3.0, 0.0),
        way: DriveWay::Solid(own.drives[0].clone()),
    };
    let model = AlternatingModel {
        ends: own.faces,
        by_skin: vec![1],
        ..model(&mesh, vec![drive], [0.0, COPPER, 0.0])
    };
    let s = solved(&model);
    let beyond = c64::new(0.0, turning() * MU_0 * 2.0 * 2.0);
    near(s.impedance[0][0], face() * 2.0 + beyond, 1e-6);
    close(s.losses[1], 9.0 * 2.0 * face().re, 1e-6);
    assert!(s.balance < 1e-6, "{}", s.balance);
    // 2 x 1 x 1 mm: twice the volume over the faces at x = 1 and x = 2.
    close(s.by_skin[0].thickness, 1.0, 1e-9);
    close(s.by_skin[0].depth, SKIN, 1e-9);
    let inside = (0..mesh.tets.len()).filter(|t| mesh.region[*t] == 1);
    assert!(inside.into_iter().all(|t| s.flux[t] == [[0.0; 3]; 2]));
}

#[test]
fn thick_metal_by_its_skin_sets_its_face_against_the_field() {
    let mesh = layers();
    let model = AlternatingModel {
        by_skin: vec![2],
        ..model(&mesh, vec![wound(&mesh, 5.0)], [0.0, 0.0, COPPER])
    };
    let s = solved(&model);
    close(s.losses[2], 25.0 * 2.0 * face().re, 1e-6);
    let own = c64::new(0.0, turning() * MU_0 * 2.0 / 3.0);
    near(s.impedance[0][0], face() * 2.0 + own, 1e-6);
}

/// A coat at x = 2 before 2 mm of air on a perfect conductor: with
/// `q = ω μ0 S d` the field behind it is `H / (1 + j q)`.
#[test]
fn a_thin_coat_keeps_a_part_of_the_field_out() {
    let mesh = layers();
    let sheet = COPPER * 0.01;
    let on = |t: &[u32; 4], f: [usize; 3]| {
        let flat = f
            .iter()
            .all(|k| (mesh.nodes[t[*k] as usize][0] - 2.0).abs() < 1e-9);
        flat.then(|| f.map(|k| t[k]))
    };
    let behind = (mesh.tets.iter().zip(&mesh.region)).filter(|(_, r)| **r == 2);
    let faces: Vec<[u32; 3]> = behind
        .flat_map(|(t, _)| kangal_field::TET_FACES.map(|f| on(t, f)))
        .flatten()
        .collect();
    let model = AlternatingModel {
        coats: vec![Coat {
            region: 2,
            faces,
            sheet,
        }],
        ..model(&mesh, vec![wound(&mesh, 5.0)], [0.0; 3])
    };
    let s = solved(&model);
    let q = turning() * MU_0 * sheet * 2.0;
    let left = 5.0 / (1.0 + q * q).sqrt();
    let volts = turning() * MU_0 * 2.0 * left;
    close(s.losses[2], sheet * volts * volts * 2.0, 1e-6);
    let last = (0..mesh.tets.len())
        .find(|t| mesh.centre(*t)[0] > 3.0)
        .unwrap();
    let b = s.flux[last];
    let size = b.iter().flatten().map(|v| v * v).sum::<f64>().sqrt();
    close(size, MU_0 * left, 1e-6);
    assert!(s.balance < 1e-6);
}

/// The layer of current at a source of 1 V behind 1 mΩ.
#[test]
fn a_circuit_lets_flow_what_its_voltage_drives() {
    let mesh = layers();
    let member = Member {
        drive: 0,
        turned: true,
        steady: 2e-4,
    };
    let model = AlternatingModel {
        circuits: vec![Circuit {
            name: "Circuit.1".into(),
            voltage: c64::new(1.0, 0.0),
            resistance: 1e-3,
            inductance: 0.0,
            capacitance: None,
            beside: false,
            members: vec![member],
        }],
        ..model(&mesh, vec![wound(&mesh, 5.0)], [0.0, 0.0, COPPER])
    };
    let s = solved(&model);
    let whole = s.impedance[0][0] + c64::new(1.2e-3, 0.0);
    near(s.circuits[0].impedance, whole, 1e-9);
    // Joined the other way round.
    near(s.drives[0], c64::new(-1.0, 0.0) / whole, 1e-9);
    let plate = face() * tanh(2.0 / SKIN);
    close(s.losses[2], s.drives[0].norm_sqr() * 2.0 * plate.re, 2e-3);
    let twice = AlternatingModel {
        circuits: vec![model.circuits[0].clone(); 2],
        ..model.clone()
    };
    let refused = solve_alternating(&twice, &SolveOptions::default());
    assert!(matches!(refused, Err(ElectroError::NoWay(_))));
}

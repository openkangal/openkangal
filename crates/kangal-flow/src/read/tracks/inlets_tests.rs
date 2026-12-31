// SPDX-License-Identifier: AGPL-3.0-or-later
//! Grains enter by all of an opening, whatever the cells behind it.

use super::*;
use crate::spray::{Crowd, Manner, Parcel, Wear};
use crate::{
    blocks, build, Bore, Fineness, Flight, Flow, Fluid, Mesh, OpeningValue, Particle, Rod, Room,
    Strike, TrackEnd,
};
use std::f64::consts::{PI, TAU};

const R: f64 = 5e-3;
const LONG: f64 = 0.02;

fn ring(x: f64, radius: f64) -> Vec<DVec3> {
    let at = |i: usize| TAU * i as f64 / 128.0;
    let on = |a: f64| DVec3::new(x, radius * a.cos(), radius * a.sin());
    (0..128).map(at).map(on).collect()
}

fn end(id: u32, x: f64) -> Opening {
    Opening {
        id,
        through: DVec3::X * x,
        outward: DVec3::X * if id == 0 { -1.0 } else { 1.0 },
        rim: vec![ring(x, R)],
    }
}

/// A bore of 10 mm in cells of this size, m, that do not stand even about its middle.
fn bore(cell: f64) -> (Mesh, Opening) {
    let walls = Bore(Rod {
        through: DVec3::ZERO,
        along: DVec3::X,
        radius: R,
        face: 1,
    });
    let room = Room::Box {
        low: DVec3::new(-3e-3, -5.3e-3, -5.7e-3),
        high: DVec3::new(LONG + 3e-3, 5.9e-3, 5.5e-3),
        openings: vec![end(0, 0.0), end(1, LONG)],
        repeats: [false; 3],
    };
    let mesh = build(&walls, &room, &Fineness::even(cell), &|| false);
    (mesh.unwrap().mesh, end(0, 0.0))
}

fn moving(mesh: &Mesh, of: impl Fn(DVec3) -> DVec3) -> Flow {
    Flow {
        velocity: mesh.centre.iter().map(|p| of(*p)).collect(),
        ..Flow::default()
    }
}

fn entered(mesh: &Mesh, flow: &Flow, opening: &Opening, radii: &[f64], seed: u64) -> Entered {
    let inlet = Inlet {
        opening,
        even: false,
    };
    Tracks::new(mesh, flow).entering(&[inlet], radii, seed)
}

/// The share of the starts in each of five rings of the same area.
fn by_ring(starts: &[DVec3]) -> [f64; 5] {
    let mut out = [0.0; 5];
    for p in starts {
        let ring = 5.0 * (p.y * p.y + p.z * p.z) / (R * R);
        out[(ring as usize).min(4)] += 1.0 / starts.len() as f64;
    }
    out
}

/// In even flow each of five rings of the same area has a fifth of the grains; in the round
/// profile `1 - (r/R)²` the ring up to `s = (r/R)²` has `2s - s²` of them. The same at two sizes
/// of the cells.
#[test]
fn each_ring_has_the_grains_of_its_flow() {
    let radii = vec![25e-6; 2000];
    for cell in [1.25e-3, 0.625e-3] {
        let (mesh, opening) = bore(cell);
        let even = moving(&mesh, |_| DVec3::X * 20.0);
        let all = entered(&mesh, &even, &opening, &radii, 0);
        let whole = PI * R * R * 20.0;
        assert!((all.volume / whole - 1.0).abs() < 0.03, "{}", all.volume);
        let shares = by_ring(&all.starts);
        println!("{cell}: {shares:?}");
        assert!(shares.iter().all(|s| (s - 0.2).abs() < 0.025));

        let round = moving(&mesh, |p| {
            DVec3::X * (1.0 - (p.y * p.y + p.z * p.z) / (R * R)).max(0.0)
        });
        let shares = by_ring(&entered(&mesh, &round, &opening, &radii, 0).starts);
        println!("{cell}, round profile: {shares:?}");
        for (share, known) in shares.iter().zip([0.36, 0.28, 0.20, 0.12, 0.04]) {
            assert!((share - known).abs() < 0.03, "{shares:?}");
        }
    }
}

/// The same seed gives the same places and another one others; none is nearer to the wall than
/// its radius, and one larger than the bore begins near its middle.
#[test]
fn they_keep_off_the_wall_and_repeat() {
    let (mesh, opening) = bore(1.25e-3);
    let flow = moving(&mesh, |_| DVec3::X);
    let go = |radius: f64, seed| entered(&mesh, &flow, &opening, &[radius; 200], seed).starts;
    let off = |p: &DVec3| p.y.hypot(p.z);
    assert_eq!(go(25e-6, 3), go(25e-6, 3));
    assert_ne!(go(25e-6, 3), go(25e-6, 4));
    // The rim is a polygon, a little inside the circle.
    let large = go(2e-3, 0);
    assert!(large.iter().all(|p| off(p) <= 3e-3) && large.iter().any(|p| off(p) > 2.8e-3));
    assert!(go(6e-3, 0).iter().all(|p| off(p) < 0.5e-3));
}

/// Where the speed of what enters is told, the slow cells along the wall do not thin them out.
#[test]
fn a_told_speed_is_even_beside_the_wall() {
    let (mesh, opening) = bore(1.25e-3);
    let mut flow = moving(&mesh, |p| {
        DVec3::X * if p.y.hypot(p.z) > 0.8 * R { 0.5 } else { 1.0 }
    });
    let area = PI * R * R;
    flow.openings = vec![OpeningValue {
        place: Place::Opening(0),
        area,
        volume_flow: area,
        mass_flow: 0.0,
        pressure: 0.0,
        total_pressure: 0.0,
        temperature: f64::NAN,
        heat: 0.0,
        substance: [0.0; 2],
        gases: Default::default(),
        age: 0.0,
    }];
    let inlet = Inlet {
        opening: &opening,
        even: true,
    };
    let all = Tracks::new(&mesh, &flow).entering(&[inlet], &[25e-6; 2000], 0);
    let shares = by_ring(&all.starts);
    assert!(shares.iter().all(|s| (s - 0.2).abs() < 0.025), "{shares:?}");
    let slow = by_ring(&entered(&mesh, &flow, &opening, &[25e-6; 2000], 0).starts);
    assert!(slow[4] < 0.15, "{slow:?}");
}

/// A little more flow on one side moves every grain a little, and none far: the grains and the
/// flow are computed by turns, and would never stand otherwise.
#[test]
fn a_small_change_of_the_flow_moves_them_little() {
    let (mesh, opening) = bore(1.25e-3);
    let go = |more: f64| {
        let flow = moving(&mesh, |p| DVec3::X * (1.0 + more * p.y / R));
        entered(&mesh, &flow, &opening, &[25e-6; 200], 0).starts
    };
    let (before, after) = (go(0.0), go(0.01));
    let far = (before.iter().zip(&after)).filter(|(a, b)| a.distance(**b) > 0.05 * R);
    // Those few that no longer fit at the very edge begin elsewhere.
    assert!(far.count() <= 4);
}

/// Two openings in one side of a block, one of them with a hole and three times the flow.
#[test]
fn two_openings_share_by_their_flow() {
    let mut mesh = blocks([4, 40, 20], [false; 3], |p| {
        DVec3::new(0.1 * p.x, 2.0 * p.y, p.z)
    });
    for i in 0..mesh.bounds.len() {
        if mesh.bounds[i].place == Place::Side(0) {
            let right = mesh.bound_centre(&mesh.bounds[i]).y > 1.0;
            mesh.bounds[i].place = Place::Opening(right.into());
        }
    }
    let flow = moving(&mesh, |p| DVec3::X * if p.y > 1.0 { 3.0 } else { 1.0 });
    let square = |y: f64, half: f64| -> Vec<DVec3> {
        [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
            .map(|(a, b)| DVec3::new(0.0, y + half * a, 0.5 + half * b))
            .to_vec()
    };
    let opening = |id, rim: Vec<Vec<DVec3>>| Opening {
        id,
        through: rim[0][0],
        outward: -DVec3::X,
        rim,
    };
    let openings = [
        opening(0, vec![square(0.5, 0.5)]),
        opening(1, vec![square(1.5, 0.5), square(1.5, 0.2)]),
    ];
    let inlets = openings.each_ref().map(|opening| Inlet {
        opening,
        even: false,
    });
    let all = Tracks::new(&mesh, &flow).entering(&inlets, &[1e-3; 400], 0);
    let right: Vec<&DVec3> = all.starts.iter().filter(|p| p.y > 1.0).collect();
    assert_eq!((all.starts.len(), right.len()), (400, 300));
    let in_hole = |p: &&DVec3| (p.y - 1.5).abs() < 0.2 && (p.z - 0.5).abs() < 0.2;
    assert!(!right.iter().any(in_hole));
}

/// Heavy grains that drift aside by a twentieth of their way fly straight on. After 20 mm they
/// would stand 1 mm aside: the share that has met the wall by then is what the circle moved so
/// far leaves of itself, `1 - 2/π acos(q) + 2/π q √(1 - q²)` with `q = 0.1`, 0.1271. It and the
/// wear behind the inlet are the same at two sizes of the cells.
#[test]
fn the_wear_behind_an_inlet_does_not_hang_on_the_cells() {
    let q: f64 = 0.1;
    let known = 1.0 - 2.0 / PI * (q.acos() - q * (1.0 - q * q).sqrt());
    assert!((known - 0.1271).abs() < 1e-4);
    let worn = |cell: f64| {
        let (mesh, opening) = bore(cell);
        let flow = moving(&mesh, |_| DVec3::new(20.0, 1.0, 0.0));
        let starts = entered(&mesh, &flow, &opening, &[25e-6; 2000], 0).starts;
        let lot = |start: DVec3| Parcel {
            start,
            velocity: None,
            particle: Particle {
                diameter: 50e-6,
                density: 1e6,
                gravity: DVec3::ZERO,
            },
            temperature: 300.0,
            rate: 1.0 / 2000.0,
            generation: 0,
        };
        let flight = Flight {
            fluid: Fluid::AIR,
            eddies: None,
            strike: &|_| Strike::Sticks,
            seed: 0,
        };
        let manner = Manner {
            wear: Some(Wear {
                hardness: 1.53,
                constant: 65.0,
            }),
            ..Manner::default()
        };
        let lots = starts.into_iter().map(lot).collect();
        let s = Tracks::new(&mesh, &flow).spray(lots, &flight, &manner, &Crowd::default());
        let met = |w: &&crate::spray::Way| w.track.end == TrackEnd::At(Place::Wall(1));
        let share = s.ways.iter().filter(met).count() as f64 / 2000.0;
        (share, s.worn.iter().sum::<f64>())
    };
    let (coarse, fine) = (worn(1.25e-3), worn(0.625e-3));
    println!("{known}: {coarse:?} {fine:?}");
    assert!((coarse.0 - known).abs() < 0.012 && (fine.0 - known).abs() < 0.012);
    assert!(
        (coarse.1 / fine.1 - 1.0).abs() < 0.06,
        "{coarse:?} {fine:?}"
    );
}

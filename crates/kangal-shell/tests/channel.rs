// SPDX-License-Identifier: AGPL-3.0-or-later
//! A channel loaded beside its shear centre twists and warps. Its walls as shells
//! show where that centre is and that a beam does the same.

use glam::DVec3;
use kangal_shell::grid::{grid, Cells};
use kangal_shell::*;

const HIGH: f64 = 100.0;
const WIDE: f64 = 50.0;
const WALL: f64 = 2.0;
const LONG: f64 = 1000.0;
const ALL: [usize; 6] = [X, Y, Z, TURN_X, TURN_Y, TURN_Z];

fn steel() -> Ply {
    Ply::even(210_000.0, 0.3, 0.0)
}

/// Down and turn of the end of a cantilever of shells along x, pulled down at
/// `y` from the middle of its web.
fn walls(y: f64, force: f64) -> [f64; 2] {
    let mut m = Model {
        layers: vec![Layers::even(WALL, steel())],
        ..Model::default()
    };
    let (n, k) = (16, 40);
    let id = grid(
        &mut m,
        [k, n],
        Cells::Quads,
        0,
        |_| DVec3::X,
        |s, t| {
            // Along the lower flange, the web and the upper flange.
            let way = t * (2.0 * WIDE + HIGH);
            let (a, b) = (WIDE, WIDE + HIGH);
            let (y, z) = if way <= a {
                (WIDE - way, 0.0)
            } else if way <= b {
                (0.0, way - a)
            } else {
                (way - b, HIGH)
            };
            DVec3::new(LONG * s, y, z - 0.5 * HIGH)
        },
    )
    .unwrap();
    m.hold_where(|p| p.x == 0.0, &ALL);
    let end = m.points.len() as u32;
    m.points.push(DVec3::new(LONG, y, 0.0));
    let rim: Vec<Place> = (0..=n).map(|j| Place::Point(id[k + (k + 1) * j])).collect();
    m.links.extend(point_to_places(end, &rim, Joint::Stiff));
    let r = m
        .rest(&[vec![pull(end, force)]], &|| false)
        .unwrap()
        .remove(0);
    let [u, turn] = r.at(Place::Point(end)).unwrap();
    [-u.z, turn.x]
}

fn pull(point: u32, force: f64) -> Load {
    Load::Force {
        place: Place::Point(point),
        force: DVec3::Z * -force,
        moment: DVec3::ZERO,
    }
}

/// The same as a beam whose ends lie `offset` before its centroid. The shells end
/// in a stiff rim: both ends of the beam stay flat.
fn beam(section: Section, offset: [f64; 2], force: f64) -> ([f64; 2], Verdict) {
    let mut m = Model {
        points: vec![DVec3::ZERO, DVec3::X * LONG],
        bars: vec![Bar::new(section, &steel())],
        beams: vec![Beam {
            ends: [0, 1],
            bar: 0,
            up: DVec3::Z,
            offset,
            warp: [Warp::Flat; 2],
        }],
        ..Model::default()
    };
    m.hold(0, &ALL);
    let r = m
        .rest(&[vec![pull(1, force)]], &|| false)
        .unwrap()
        .remove(0);
    let [u, turn] = r.at(Place::Point(1)).unwrap();
    ([-u.z, turn.x], m.judge(&r).unwrap())
}

#[test]
fn a_channel_twists_beside_its_shear_centre() {
    let section = Profile::U {
        height: HIGH + WALL,
        width: WIDE + 0.5 * WALL,
        web: WALL,
        flange: WALL,
        round: 0.0,
    };
    let section = section.section().unwrap();
    // Of thin walls: 3 b² / (h + 6 b) behind the web, the centroid 12.5 before.
    let behind = 3.0 * WIDE * WIDE / (HIGH + 6.0 * WIDE);
    let from_centroid = section.shear_centre[0];
    println!("{from_centroid} for {}", -(behind + 12.5));
    assert!((from_centroid / -(behind + 12.5) - 1.0).abs() < 0.03);

    let through = walls(-behind, 100.0);
    let beside = walls(12.5, 100.0);
    println!("shells: {through:?} through it, {beside:?} through the centroid");
    assert!(through[1].abs() < 0.03 * beside[1].abs());

    // Through the shear centre the beam does as the walls and has no remark.
    let (own, verdict) = beam(section.clone(), [-from_centroid, 0.0], 100.0);
    println!("beam: {own:?}");
    assert!((own[0] / through[0] - 1.0).abs() < 0.03 && own[1].abs() < 1e-12);
    assert!(verdict.remarks.is_empty(), "{:?}", verdict.remarks);

    // Through the centroid it twists as the walls do, whose ends cannot warp: less
    // than half as far as without its warping. The user hears that this hangs on
    // the ends.
    let (own, verdict) = beam(section.clone(), [0.0; 2], 100.0);
    println!("beam: {own:?}, {}", verdict.remarks[0]);
    assert!((own[0] / beside[0] - 1.0).abs() < 0.03, "{own:?}");
    assert!((own[1] / beside[1] - 1.0).abs() < 0.04, "{own:?}");
    let Remark::OpenTwist { beam: 0, centre } = verdict.remarks[0] else {
        panic!("{:?}", verdict.remarks)
    };
    assert!((centre + from_centroid).abs() < 1e-9);
}

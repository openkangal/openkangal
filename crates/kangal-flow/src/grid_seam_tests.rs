// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thin walls where a flow repeats, and how thick a wall is told to be.

use super::halving::Halved;
use super::lines::Lines;
use super::{links, rims, sheets, trace};
use crate::walls::{Block, Joined};
use crate::{Fineness, Room, Walls};
use glam::DVec3;
use std::collections::BTreeMap;

/// Blades and thicker blocks, each standing again a period of 2 to both sides along x.
fn again(blocks: &[(DVec3, DVec3)]) -> Joined {
    let all = blocks.iter().flat_map(|(low, high)| {
        [-2.0, 0.0, 2.0].map(|by| {
            let by = DVec3::X * by;
            Box::new(Block {
                low: *low + by,
                high: *high + by,
                face: 1,
            }) as Box<dyn Walls>
        })
    });
    Joined(all.collect())
}

/// Both sides of the seam cut the lines in it alike, however the blade stands to it.
#[test]
fn a_thin_wall_is_cut_alike_on_both_sides_of_a_seam() {
    let room = Room::Box {
        low: DVec3::splat(-1.0),
        high: DVec3::splat(1.0),
        openings: Vec::new(),
        repeats: [true, false, false],
    };
    let fine = Fineness::even(0.25);
    let mut met = 0;
    for i in 0..36 {
        let part = f64::from(i) / 36.0;
        let (from, y, thick) = (0.4 + part, 0.06 + 0.11 * part, 0.01 + 0.1 * part);
        let blade = (
            DVec3::new(from, y, -0.61),
            DVec3::new(from + 0.55, y + thick, 0.33),
        );
        let block = (DVec3::new(0.7, 0.35, -0.4), DVec3::new(0.97, 0.9, 0.52));
        let walls = again(&[blade, block]);
        let walls = rims::Rims::new(&walls, &[]);
        let work = links::Work {
            walls: &walls,
            openings: &[],
            solid: false,
            inside: false,
            closed: [false; 6],
        };
        let lines = Lines::new(&walls, &room, &fine).unwrap();
        let mut halved = Halved::new(lines, &walls, &fine, &|| false).unwrap();
        let (found, _) = sheets::Sheets::new(&mut halved, &work, 1 << 20, &|| false).unwrap();
        // The crossings in the side towards the seam, by the two corners.
        let seen = |k, high: usize| -> BTreeMap<[usize; 2], [f64; 2]> {
            (found.of(&halved, k).iter())
                .filter(|b| b.ends.iter().all(|c| c & 1 == high))
                .map(|b| (b.ends.map(|c| c & !1), b.crossing.at))
                .collect()
        };
        for k in &halved.cells {
            let last = halved.lines.count(0) * halved.lines.parts(0, k.level);
            if k.at[0] + 1 != last {
                continue;
            }
            let other = halved.moved(*k, [1, 0, 0]).unwrap();
            if halved.index.contains_key(&other) {
                let (here, there) = (seen(*k, 1), seen(other, 0));
                met += here.len();
                assert_eq!(here, there, "{i}: {k:?}");
            }
        }
    }
    assert!(met > 20, "{met}");
}

/// Asked from the fluid, from the material or from the wall itself.
#[test]
fn a_wall_is_as_thick_from_wherever_it_is_asked() {
    let wall = Block {
        low: DVec3::new(-5.0, -5.0, 0.0),
        high: DVec3::new(5.0, 5.0, 0.3),
        face: 0,
    };
    for z in [-0.2, -1e-9, 0.0, 1e-9, 0.1, 0.299, 0.3, 0.4] {
        let at = DVec3::new(0.11, 0.07, z);
        let thick = trace::thickness(&wall, at, 1.0);
        assert!((thick - 0.3).abs() < 1e-3, "{z}: {thick}");
        assert_eq!(trace::thickness(&wall, at, 0.05), 0.05, "{z}");
    }
}

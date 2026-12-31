// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::radiation::{ball, disc};

#[test]
fn holes_are_found() {
    let mut open = ball([0.0; 3], 1.0, 2);
    assert!(Skin::of(&open, Around::Free).is_ok());
    open.triangles.truncate(300);
    let got = Skin::of(&open, Around::Free);
    assert_eq!(got.err(), Some(SoundError::BadSkin("is not closed")));
}

#[test]
fn a_part_stands_on_the_floor_but_not_in_it() {
    let floor = |height: f64| Around::Plane {
        point: [0.0, 0.0, height],
        normal: [0.0, 0.0, 2.0],
        hard: true,
    };
    // A box from two triangles for each side.
    let at = |i: usize| [i & 1, i >> 1 & 1, i >> 2].map(|v| v as f64);
    let sides = [
        [0, 2, 3, 1],
        [4, 5, 7, 6],
        [0, 1, 5, 4],
        [2, 6, 7, 3],
        [0, 4, 6, 2],
        [1, 3, 7, 5],
    ];
    let halves = sides
        .iter()
        .flat_map(|s: &[u32; 4]| [[s[0], s[1], s[2]], [s[0], s[2], s[3]]]);
    let cube = Surface {
        points: (0..8).map(at).collect(),
        triangles: halves.collect(),
    };
    let skin = Skin::of(&cube, floor(0.0)).unwrap();
    assert_eq!(skin.pieces.len(), 10);
    assert_eq!(skin.of_triangle.iter().filter(|t| t.is_none()).count(), 2);
    assert!(Skin::of(&cube, floor(-1.0)).unwrap().pieces.len() == 12);
    assert!(matches!(
        Skin::of(&cube, floor(0.5)),
        Err(SoundError::BadSkin(_))
    ));
}

#[test]
fn only_a_flat_skin_is_part_of_a_wall() {
    assert!(Skin::of(&disc(1.0, 3), Around::InWall).is_ok());
    assert!(Skin::of(&disc(1.0, 3), Around::Free).is_err());
    let bent = Skin::of(&ball([0.0; 3], 1.0, 1), Around::InWall);
    assert!(matches!(bent, Err(SoundError::BadSkin(_))));
}

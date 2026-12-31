// SPDX-License-Identifier: AGPL-3.0-or-later
//! Explode: the components of a product spread out in space so that each can be
//! seen: Explode with Type 3D.
//! docs/design/assembly.md "Explode".
//!
//! The spread is a pure computation on a tree of pieces: each piece is a
//! component with the centre of its bounding box (in the frame of the
//! product at the top) and whether it is fixed. A piece moves away from the
//! centre of the pieces beside it, by `factor` times its distance from that
//! centre; a piece at the centre goes out along a direction of its own
//! (x, y, z, -x, -y, -z in turn) by the mean distance of the others, or by
//! one if there is none. Fixed pieces stay, as Manipulation leaves them.
//!
//! Depth First level spreads the components just below the product, each
//! with everything below it. Depth All levels spreads those, then, inside
//! each sub-product, its own components about their own centre, and so on
//! down: the offsets add up along the tree.
//!
//! The command (dialog, preview and Cancel that puts every placement back)
//! is built on this; it moves nothing itself.

use glam::DVec3;

/// How deep Explode goes (the Depth row).
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Depth {
    FirstLevel,
    AllLevels,
}

/// One component of the tree being exploded.
#[derive(Clone, Debug)]
pub struct Piece<K> {
    pub key: K,
    /// The centre of its bounding box, in the frame of the top product.
    pub centre: DVec3,
    pub fixed: bool,
    /// Its own components when it is a sub-product.
    pub children: Vec<Piece<K>>,
}

/// The ways the pieces go.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
pub enum Way {
    /// Away from the centre, in space.
    #[default]
    Space,
    /// The same, but none leaves its plane normal to this direction.
    InPlane(DVec3),
    /// Along this direction only.
    Along(DVec3),
    /// Along it, the pieces one after another at even steps: those whose
    /// centres are level go together.
    Stacked(DVec3),
}

impl Way {
    /// What of a move `v` this way lets through.
    fn of(self, v: DVec3) -> DVec3 {
        match self {
            Way::Space => v,
            Way::InPlane(n) => v - n * v.dot(n),
            Way::Along(d) | Way::Stacked(d) => d * v.dot(d),
        }
    }
}

/// The translation each piece is moved by, in the frame of the top
/// product, for every piece of the tree (pieces that do not move get
/// zero). A sub-product's offset is carried by its children too.
pub fn spread<K: Clone>(
    pieces: &[Piece<K>],
    depth: Depth,
    way: Way,
    factor: f64,
) -> Vec<(K, DVec3)> {
    let mut out = Vec::new();
    level(pieces, depth, way, factor, DVec3::ZERO, &mut out);
    out
}

const DIRECTIONS: [DVec3; 6] = [
    DVec3::X,
    DVec3::Y,
    DVec3::Z,
    DVec3::NEG_X,
    DVec3::NEG_Y,
    DVec3::NEG_Z,
];

fn level<K: Clone>(
    pieces: &[Piece<K>],
    depth: Depth,
    way: Way,
    factor: f64,
    carried: DVec3,
    out: &mut Vec<(K, DVec3)>,
) {
    let offsets = offsets(pieces, way, factor);
    for (piece, own) in pieces.iter().zip(offsets) {
        let total = carried + own;
        out.push((piece.key.clone(), total));
        let below = match depth {
            Depth::AllLevels => factor,
            Depth::FirstLevel => 0.0,
        };
        level(&piece.children, depth, way, below, total, out);
    }
}

/// The own offset of each piece of one level.
fn offsets<K>(pieces: &[Piece<K>], way: Way, factor: f64) -> Vec<DVec3> {
    if pieces.len() < 2 || factor == 0.0 {
        return vec![DVec3::ZERO; pieces.len()];
    }
    if let Way::Stacked(d) = way {
        return stacked(pieces, d, factor);
    }
    let centre = pieces.iter().map(|p| p.centre).sum::<DVec3>() / pieces.len() as f64;
    let away: Vec<DVec3> = pieces.iter().map(|p| way.of(p.centre - centre)).collect();
    let far: Vec<f64> = away
        .iter()
        .map(|v| v.length())
        .filter(|&l| l > 1e-9)
        .collect();
    let mean = if far.is_empty() {
        1.0
    } else {
        far.iter().sum::<f64>() / far.len() as f64
    };
    let mut next = 0;
    pieces
        .iter()
        .zip(away)
        .map(|(p, v)| {
            if p.fixed {
                DVec3::ZERO
            } else if v.length() > 1e-9 {
                v * factor
            } else if matches!(way, Way::Along(_)) {
                // At the middle of the stack: it is the one that stays.
                DVec3::ZERO
            } else {
                while way.of(DIRECTIONS[next % DIRECTIONS.len()]).length() < 0.1 {
                    next += 1;
                }
                let d = DIRECTIONS[next % DIRECTIONS.len()];
                next += 1;
                way.of(d).normalize() * mean * factor
            }
        })
        .collect()
}

/// Centres nearer than this along the direction are level, mm.
const LEVEL: f64 = 1e-3;

/// The offsets of a stack along `d`: its levels, in their order, are moved
/// apart by `factor` times the stack's mean extent per level, about the
/// level of the first fixed piece, or else the middle one.
fn stacked<K>(pieces: &[Piece<K>], d: DVec3, factor: f64) -> Vec<DVec3> {
    let mut levels: Vec<f64> = pieces.iter().map(|p| p.centre.dot(d)).collect();
    levels.sort_by(f64::total_cmp);
    levels.dedup_by(|a, b| (*a - *b).abs() < LEVEL);
    let rank = |p: &Piece<K>| {
        let h = p.centre.dot(d);
        levels
            .iter()
            .position(|l| (l - h).abs() < LEVEL)
            .unwrap_or(0) as f64
    };
    let held = pieces.iter().find(|p| p.fixed);
    let base = held.map_or(((levels.len() - 1) / 2) as f64, rank);
    let (low, high) = pieces
        .iter()
        .map(|p| p.centre)
        .fold((DVec3::INFINITY, DVec3::NEG_INFINITY), |(lo, hi), c| {
            (lo.min(c), hi.max(c))
        });
    let step = (high - low).length() / levels.len().max(2) as f64;
    pieces
        .iter()
        .map(|p| {
            if p.fixed {
                DVec3::ZERO
            } else {
                d * (rank(p) - base) * step * factor
            }
        })
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn piece(key: u32, centre: [f64; 3], children: Vec<Piece<u32>>) -> Piece<u32> {
        Piece {
            key,
            centre: DVec3::from_array(centre),
            fixed: false,
            children,
        }
    }

    fn of(out: &[(u32, DVec3)], key: u32) -> DVec3 {
        out.iter().find(|o| o.0 == key).unwrap().1
    }

    #[test]
    fn pieces_move_away_from_their_centre_by_the_factor() {
        let pieces = [
            piece(1, [-10.0, 0.0, 0.0], vec![]),
            piece(2, [10.0, 0.0, 0.0], vec![]),
            piece(3, [0.0, 20.0, 0.0], vec![]),
        ];
        // Centre (0, 20/3, 0).
        let out = spread(&pieces, Depth::FirstLevel, Way::Space, 1.0);
        let c = DVec3::new(0.0, 20.0 / 3.0, 0.0);
        for p in &pieces {
            assert!((of(&out, p.key) - (p.centre - c)).length() < 1e-12);
        }
        let half = spread(&pieces, Depth::FirstLevel, Way::Space, 0.5);
        assert!((of(&half, 2) - (pieces[1].centre - c) * 0.5).length() < 1e-12);
    }

    #[test]
    fn a_fixed_piece_stays_and_a_piece_at_the_centre_goes_out_along_x() {
        let mut pieces = vec![
            piece(1, [-10.0, 0.0, 0.0], vec![]),
            piece(2, [10.0, 0.0, 0.0], vec![]),
            piece(3, [0.0, 0.0, 0.0], vec![]),
        ];
        pieces[0].fixed = true;
        let out = spread(&pieces, Depth::FirstLevel, Way::Space, 1.0);
        assert_eq!(of(&out, 1), DVec3::ZERO);
        assert_eq!(of(&out, 2), DVec3::new(10.0, 0.0, 0.0));
        // The mean distance of the others (10), along x.
        assert_eq!(of(&out, 3), DVec3::new(10.0, 0.0, 0.0));
    }

    #[test]
    fn first_level_moves_a_sub_product_whole_all_levels_spreads_it_too() {
        let sub = piece(
            2,
            [20.0, 0.0, 0.0],
            vec![
                piece(21, [15.0, 0.0, 0.0], vec![]),
                piece(22, [25.0, 0.0, 0.0], vec![]),
            ],
        );
        let pieces = [piece(1, [0.0, 0.0, 0.0], vec![]), sub];
        // Centre (10, 0, 0): the part goes 10 along -x, the sub-product 10
        // along +x.
        let first = spread(&pieces, Depth::FirstLevel, Way::Space, 1.0);
        assert_eq!(of(&first, 2), DVec3::new(10.0, 0.0, 0.0));
        assert_eq!(of(&first, 21), DVec3::new(10.0, 0.0, 0.0));
        assert_eq!(of(&first, 22), DVec3::new(10.0, 0.0, 0.0));
        // All levels: inside the sub-product, about (20, 0, 0), 5 each way
        // on top of the 10 it carries.
        let all = spread(&pieces, Depth::AllLevels, Way::Space, 1.0);
        assert_eq!(of(&all, 1), DVec3::new(-10.0, 0.0, 0.0));
        assert_eq!(of(&all, 21), DVec3::new(5.0, 0.0, 0.0));
        assert_eq!(of(&all, 22), DVec3::new(15.0, 0.0, 0.0));
    }

    #[test]
    fn one_piece_or_a_zero_factor_moves_nothing() {
        let one = [piece(1, [5.0, 5.0, 5.0], vec![])];
        assert_eq!(
            spread(&one, Depth::AllLevels, Way::Space, 1.0),
            vec![(1, DVec3::ZERO)]
        );
        let two = [
            piece(1, [0.0; 3], vec![]),
            piece(2, [4.0, 0.0, 0.0], vec![]),
        ];
        assert!(spread(&two, Depth::AllLevels, Way::Space, 0.0)
            .iter()
            .all(|(_, v)| *v == DVec3::ZERO));
    }

    /// A bearing housing seen from the side: base, bearing, cap and two
    /// level bolts, along Z.
    #[test]
    fn a_stack_opens_in_even_steps_about_its_fixed_base() {
        let mut pieces = vec![
            piece(1, [0.0, 0.0, 0.0], vec![]),
            piece(2, [0.0, 0.0, 9.0], vec![]),
            piece(3, [0.0, 0.0, 30.0], vec![]),
            piece(4, [40.0, 0.0, 36.0], vec![]),
            piece(5, [-40.0, 0.0, 36.0], vec![]),
        ];
        pieces[0].fixed = true;
        let out = spread(&pieces, Depth::AllLevels, Way::Stacked(DVec3::Z), 1.0);
        let one = of(&out, 2);
        assert!(one.z > 0.0 && one.x == 0.0);
        assert!((of(&out, 3) - one * 2.0).length() < 1e-12);
        assert!((of(&out, 4) - one * 3.0).length() < 1e-12);
        assert_eq!(of(&out, 4), of(&out, 5), "level bolts go together");
        assert_eq!(of(&out, 1), DVec3::ZERO);
        // In the plane of the base nothing rises; along Z nothing leaves
        // its axis.
        let flat = spread(&pieces, Depth::AllLevels, Way::InPlane(DVec3::Z), 1.0);
        assert!(flat.iter().all(|(_, v)| v.z.abs() < 1e-12));
        assert!(of(&flat, 4).x > 0.0 && of(&flat, 5).x < 0.0);
        let up = spread(&pieces, Depth::AllLevels, Way::Along(DVec3::Z), 1.0);
        assert!(up.iter().all(|(_, v)| v.x.abs() < 1e-12));
    }
}

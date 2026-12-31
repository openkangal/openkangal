// SPDX-License-Identifier: AGPL-3.0-or-later
//! Walls and flanges shorter than their edge, and the reliefs beside them.

use super::tests::{base, bounds, samples, valid};
use super::*;
use std::f64::consts::{FRAC_PI_2, PI};

const T: f64 = 2.0;
const R: f64 = 3.0;

fn tray() -> SheetPart {
    let p = SheetParams::new(T, R);
    base(100.0, 60.0, &p, MaterialSide::Positive).part
}

fn wall(limits: BendLimits) -> WallOnEdgeSpec {
    let edge = EdgeRef { wall: 0, edge: 1 };
    WallOnEdgeSpec::new(edge, 25.0, FRAC_PI_2, BendSide::Positive).with_limits(limits)
}

/// The volume of a square bend `len` long.
fn bend_volume(len: f64) -> f64 {
    FRAC_PI_2 * ((R + T).powi(2) - R * R) / 2.0 * len
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6 * b.abs().max(1.0), "{a} vs {b}");
}

/// Folded and flat hold together: the flat solid is valid and as large as
/// its outline, and points go there and back. A point on one of the
/// `slits` (a `y` where a bend without a relief ends) is on both sides of
/// the slit when flat: it has two folded places, and either may come back.
fn unfolds(part: &SheetPart, flat_area: f64, slits: &[f64]) {
    let flat = part.flat_pattern().unwrap();
    close(valid(&flat.solid), flat_area * T);
    for p in samples(part) {
        let q = flat.to_flat(p).expect("in the sheet");
        let back = flat.to_folded(q).expect("back");
        if slits.iter().any(|y| (p.y - y).abs() < 1e-9) {
            assert!((back.y - p.y).abs() < 1e-6, "{p} {q} {back}");
            continue;
        }
        assert!(back.distance(p) < 1e-6, "{p} {q} {back}");
    }
}

#[test]
fn a_wall_between_limits_has_its_reliefs_folded_and_flat() {
    let len = 60.0 - 10.0 - 15.0;
    let ba = bend_allowance(FRAC_PI_2, R, T, KFactor::din(R, T));
    let (depth, width) = (1.5, 2.0);
    // What each relief takes from the support, measured from the edge: the
    // setback is 5.
    let square = 2.0 * width * (5.0 + depth);
    let round = 2.0 * (width * (5.0 + depth - 1.0) + PI / 2.0);
    for (relief, cut) in [
        (BendRelief::Square { depth, width }, square),
        (BendRelief::Round { depth, width }, round),
        (BendRelief::None, 0.0),
    ] {
        let made = wall_on_edge(
            &tray(),
            &wall(BendLimits {
                start: 10.0,
                end: 15.0,
                relief,
            }),
        )
        .unwrap_or_else(|e| panic!("{relief:?}: {e}"));
        let support = 100.0 * 60.0 - len * 5.0 - cut;
        let volume = valid(&made.solid);
        if relief != BendRelief::None {
            close(volume, support * T + bend_volume(len) + 20.0 * len * T);
        }
        close(made.bend.length(), len);
        let (_, hi) = bounds(&made.solid);
        close(hi.x, 100.0);
        close(hi.z, 25.0);
        let slits: &[f64] = match relief {
            BendRelief::None => &[10.0, 45.0],
            _ => &[],
        };
        unfolds(&made.part, support + len * (ba + 20.0), slits);
    }
}

#[test]
fn a_round_relief_half_as_deep_as_wide_ends_on_the_tangent_line() {
    let relief = BendRelief::Round {
        depth: 1.0,
        width: 2.0,
    };
    let limits = BendLimits {
        start: 12.0,
        end: 0.0,
        relief,
    };
    let made = wall_on_edge(&tray(), &wall(limits)).unwrap();
    let len = 48.0;
    let support = 6000.0 - len * 5.0 - (2.0 * 5.0 + PI / 2.0);
    close(
        valid(&made.solid),
        support * T + bend_volume(len) + 20.0 * len * T,
    );
    // The unlimited end still runs to the end of the edge.
    assert!((made.bend.edge_points[1].y - 60.0).abs() < 1e-9);
}

#[test]
fn flanges_and_hems_between_limits_stand_on_part_of_the_edge() {
    let edge = EdgeRef { wall: 0, edge: 0 };
    for (angle, relief) in [
        (FRAC_PI_2, BendRelief::None),
        (
            FRAC_PI_2,
            BendRelief::Square {
                depth: 3.0,
                width: 2.0,
            },
        ),
        (PI, BendRelief::None),
    ] {
        let limits = BendLimits {
            start: 20.0,
            end: 30.0,
            relief,
        };
        let spec = WallOnEdgeSpec::new(edge, 8.0, angle, BendSide::Positive)
            .with_height_type(HeightType::Straight)
            .keeping_support()
            .with_limits(limits);
        let made = wall_on_edge(&tray(), &spec).unwrap();
        let cut = if relief == BendRelief::None {
            0.0
        } else {
            12.0
        };
        let bent = angle / FRAC_PI_2 * bend_volume(50.0);
        close(
            valid(&made.solid),
            (6000.0 - cut) * T + bent + 8.0 * 50.0 * T,
        );
        let ba = bend_allowance(angle, R, T, KFactor::din(R, T));
        unfolds(&made.part, 6000.0 - cut + 50.0 * (ba + 8.0), &[]);
    }
}

#[test]
fn walls_on_the_neighbouring_edges_follow_a_limited_one() {
    let relief = BendRelief::Square {
        depth: 1.0,
        width: 2.0,
    };
    let limits = BendLimits {
        start: 10.0,
        end: 10.0,
        relief,
    };
    let mut part = wall_on_edge(&tray(), &wall(limits)).unwrap().part;
    // The three other edges of the plate, found by where they lie now.
    for (a, b) in [
        ((10.0, 60.0), (90.0, 60.0)),
        ((0.0, 10.0), (0.0, 50.0)),
        ((10.0, 0.0), (90.0, 0.0)),
    ] {
        let at = |(x, y): (f64, f64)| DVec3::new(x, y, 0.0);
        let edge = part.edge_at(at(a), at(b)).unwrap();
        let spec = WallOnEdgeSpec::new(edge, 20.0, FRAC_PI_2, BendSide::Positive);
        let made = wall_on_edge(&part, &spec).unwrap_or_else(|e| panic!("{a:?}: {e}"));
        valid(&made.solid);
        part = made.part;
    }
    assert_eq!(part.walls.len(), 5);
    close(part.bends[0].length(), 40.0);
    valid(&part.flat_pattern().unwrap().solid);
}

#[test]
fn limits_that_leave_no_room_are_refused_in_words() {
    let relief = BendRelief::Square {
        depth: 1.0,
        width: 4.0,
    };
    let limits = |start, end, relief| BendLimits { start, end, relief };
    for (l, says) in [
        (limits(40.0, 20.0, BendRelief::None), "no room"),
        (limits(3.0, 0.0, relief), "wider"),
        (limits(-1.0, 0.0, BendRelief::None), "negative"),
        (
            limits(
                10.0,
                0.0,
                BendRelief::Round {
                    depth: 1.0,
                    width: 4.0,
                },
            ),
            "half as deep",
        ),
    ] {
        let e = wall_on_edge(&tray(), &wall(l)).unwrap_err().to_string();
        assert!(e.contains(says), "{e}");
    }
}

#[test]
fn a_bend_line_can_be_a_tangent_line_of_its_bend() {
    let p = SheetParams::new(T, R);
    let ba = bend_allowance(FRAC_PI_2, R, T, KFactor::din(R, T));
    for (place, fixed) in [
        (BendLinePlace::Middle, 60.0 - ba / 2.0),
        (BendLinePlace::Fixed, 60.0),
        (BendLinePlace::Moving, 60.0 - ba),
    ] {
        let plate = base(100.0, 40.0, &p, MaterialSide::Positive);
        let spec = BendLineSpec {
            wall: 0,
            line: [DVec2::new(60.0, 0.0), DVec2::new(60.0, 40.0)],
            angle: FRAC_PI_2,
            side: BendSide::Positive,
            radius: None,
            k_factor: None,
            flip_fixed: false,
            place,
        };
        let made = bend_from_flat(&plate.part, &spec).unwrap();
        valid(&made.solid);
        close(made.bend.edge_points[0].x, fixed);
        close(made.part.flat_pattern().unwrap().extent().x, 100.0);
    }
}

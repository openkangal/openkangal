// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stamps against volumes worked out by hand (docs/design/
//! sheetmetal-stamps.md). The sheet is 2 mm thick.

use super::*;
use crate::measure::solid_properties;
use crate::transform::Transform;
use std::f64::consts::{FRAC_PI_2, TAU};

const T: f64 = 2.0;

/// A side of the example: 5 deep at 60 degrees, both radii 2.
fn side() -> Side {
    Side {
        depth: 5.0,
        angle: 60.0_f64.to_radians(),
        foot: 2.0,
        top: 2.0,
    }
}

fn plate(offset: MaterialSide) -> Plate {
    let points = [(0.0, 0.0), (200.0, 0.0), (200.0, 100.0), (0.0, 100.0)];
    let region = Region {
        outer: Loop::polygon(
            points.map(|p| DVec2::new(p.0, p.1)).to_vec(),
            vec![0, 1, 2, 3],
        ),
        holes: Vec::new(),
    };
    super::plate(&Plane::XY, region, &SheetParams::new(T, 3.0), offset).unwrap()
}

fn volume(solid: &Solid) -> f64 {
    solid_properties(solid).unwrap().volume
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-6 * b.abs().max(1.0), "{a} is not {b}");
}

fn at(x: f64, y: f64) -> StampPlace {
    StampPlace {
        at: DVec2::new(x, y),
        turn: 0.0,
    }
}

/// The volume of the plate after the stamp, less that of the plate.
fn gained(shape: &StampShape, back: bool) -> f64 {
    let base = plate(MaterialSide::Positive);
    let places = [at(100.0, 50.0)];
    let (part, solid) = stamp(&base.part, &Plane::XY, shape, &places, back, 0).unwrap();
    assert_eq!(solid.lumps.len(), 1);
    assert_eq!(part.walls[0].stamps.len(), 1);
    volume(&solid) - volume(&base.solid)
}

#[test]
fn a_side_has_the_lengths_of_the_example() {
    let run = side().run(T).unwrap();
    close(run.straight, 2.309401076758503);
    close(run.run, 6.350852961085883);
    let low = Side {
        depth: 1.0,
        ..side()
    };
    assert!(low.run(T).is_err());
    let flat = Side {
        angle: low.steepest(T),
        ..low
    };
    close(flat.run(T).unwrap().straight, 0.0);
}

#[test]
fn a_dimple_has_the_volume_of_its_section_turned() {
    let shape = StampShape::Dimple {
        diameter: 40.0,
        side: side(),
    };
    for back in [false, true] {
        close(gained(&shape, back), 2987.229981 - PI * 400.0 * T);
    }
}

#[test]
fn a_bead_has_the_volume_of_its_section_drawn_along() {
    let run = side().run(T).unwrap();
    let width = 10.0 + 2.0 * run.run;
    let line = |long: f64| StampShape::Bead {
        points: vec![DVec2::new(-long / 2.0, 0.0), DVec2::new(long / 2.0, 0.0)],
        segs: vec![Seg::Line],
        width,
        side: side(),
    };
    let both = [40.0, 100.0].map(|long| gained(&line(long), false));
    close(both[1] - both[0], 3262.220732 - 60.0 * width * T);
    // The metal across it is so much longer.
    let base = plate(MaterialSide::Positive).part;
    let (part, _) = stamp(&base, &Plane::XY, &line(60.0), &[at(100.0, 50.0)], false, 0).unwrap();
    assert!((part.walls[0].stamps[0].stretch - 0.197495).abs() < 1e-6);
}

#[test]
fn a_bridge_and_a_louvre_hang_on_their_uncut_sides() {
    let run = side().run(T).unwrap();
    let span = 10.0 + 2.0 * run.run;
    let gap = 0.2;
    let bridge = StampShape::Bridge {
        width: 60.0,
        span,
        side: side(),
        gap,
    };
    close(
        gained(&bridge, false),
        3262.220732 - (60.0 + 2.0 * gap) * span * T,
    );
    let louvre = |length: f64| StampShape::Louvre {
        length,
        width: 20.0,
        corner: None,
        side: side(),
        gap,
    };
    // One more length has one more piece of the section: a side and a floor.
    let more = gained(&louvre(80.0), false) - gained(&louvre(60.0), false);
    let across = run.middle + 20.0 - run.run;
    close(more, 20.0 * T * (across - 20.0 - gap));
}

#[test]
fn a_tab_is_bent_out_of_its_opening() {
    let turn = 60.0_f64.to_radians();
    let shape = StampShape::Tab {
        width: 20.0,
        straight: 15.0,
        turn,
        radius: 3.0,
        neutral: 3.8,
        gap: 0.2,
    };
    let metal = 20.0 * T * (turn * 4.0 + 15.0);
    let open = 20.4 * (turn * 3.8 + 15.2) * T;
    close(gained(&shape, false), metal - open);
    close(gained(&shape, true), metal - open);
}

#[test]
fn a_collar_comes_from_a_hole_of_the_same_metal() {
    let shape = StampShape::Collar {
        diameter: 10.0,
        height: 6.0,
        radius: 1.0,
    };
    close(gained(&shape, false), 487.567739 - PI * 64.0 * T);
    close(collar_hole(12.0, 6.0, 1.0, T), 3.716815);
    let base = plate(MaterialSide::Positive).part;
    let (part, _) = stamp(&base, &Plane::XY, &shape, &[at(30.0, 30.0)], false, 0).unwrap();
    let flat = part.flat_pattern().unwrap();
    assert_eq!(flat.region.holes.len(), 1);
    let hole = PI * 3.716814692820414_f64.powi(2) / 4.0;
    assert!((volume(&flat.solid) - (20000.0 - hole) * T).abs() < 1e-3);
    // Higher than the metal there is.
    let high = StampShape::Collar {
        diameter: 10.0,
        height: 8.0,
        radius: 1.0,
    };
    assert!(stamp(&base, &Plane::XY, &high, &[at(30.0, 30.0)], false, 0).is_err());
}

#[test]
fn a_pressed_stamp_changes_nothing_in_the_flat() {
    let base = plate(MaterialSide::Symmetric).part;
    let shape = StampShape::Dimple {
        diameter: 40.0,
        side: side(),
    };
    let places = [at(40.0, 50.0), at(120.0, 50.0)];
    let (part, solid) = stamp(&base, &Plane::XY, &shape, &places, false, 3).unwrap();
    let flat = part.flat_pattern().unwrap();
    close(volume(&flat.solid), 200.0 * 100.0 * T);
    // Every face is known as the sheet's or as one of a stamp, and of every
    // stamp all faces but those at its rim are there.
    let faces = part.stamp_faces(&solid);
    for n in 0..2 {
        assert_eq!(faces.iter().filter(|f| f.2 == n).count(), 3 * 6 + 2);
    }
    let caps = (0..solid.faces.len())
        .filter(|f| {
            matches!(
                part.planar_face_record(&solid, *f),
                Some(SheetFace::Cap { .. })
            )
        })
        .count();
    assert_eq!(caps, 2);
    assert!(
        stamp_middle(&part, 3)
            .unwrap()
            .distance(DVec3::new(40.0, 50.0, 0.0))
            < 1e-9
    );
}

#[test]
fn stamps_are_copied_mirrored_and_kept_clear() {
    let base = plate(MaterialSide::Positive).part;
    let shape = StampShape::Dimple {
        diameter: 30.0,
        side: side(),
    };
    let (part, solid) = stamp(&base, &Plane::XY, &shape, &[at(30.0, 30.0)], false, 0).unwrap();
    let one = volume(&solid) - 200.0 * 100.0 * T;
    let copy = |x: f64, tag: usize| CutCopy {
        motion: Transform::translation(DVec3::new(x, 0.0, 0.0)),
        tag,
    };
    // The last one leaves the plate: its middle at 190, its rim at 205 of 200.
    let copies = [copy(40.0, 1), copy(80.0, 2), copy(160.0, 3)];
    let (more, solid, left) = copy_stamps(&part, 0, &copies).unwrap();
    assert_eq!(left, vec![2]);
    assert_eq!(more.walls[0].stamps.len(), 3);
    close(volume(&solid) - 200.0 * 100.0 * T, 3.0 * one);
    let end = Plane {
        origin: DVec3::new(200.0, 0.0, 0.0),
        x: DVec3::Y,
        y: DVec3::Z,
    };
    let both = mirror_sheet(&more, &end, [0, 3, 0], 0).unwrap();
    close(volume(&both.solid) - 400.0 * 100.0 * T, 6.0 * one);
    // Upon each other, over the edge, upon a hole.
    for places in [vec![at(50.0, 50.0), at(60.0, 50.0)], vec![at(10.0, 50.0)]] {
        assert!(stamp(&base, &Plane::XY, &shape, &places, false, 0).is_err());
    }
    let hole = Region {
        outer: Loop::polygon(
            [(20.0, 20.0), (24.0, 20.0), (22.0, 24.0)]
                .map(|p| DVec2::new(p.0, p.1))
                .to_vec(),
            vec![0, 1, 2],
        ),
        holes: Vec::new(),
    };
    assert!(cutout(&part, &Plane::XY, &[hole], 0).is_err());
}

#[test]
fn an_embossed_outline_needs_round_corners() {
    let base = plate(MaterialSide::Positive).part;
    let box_of = |r: f64| {
        let p = [(80.0, 30.0), (140.0, 30.0), (140.0, 70.0), (80.0, 70.0)];
        let points = p.map(|p| DVec2::new(p.0, p.1)).to_vec();
        rounded(&Loop::polygon(points, vec![0, 1, 2, 3]), r).unwrap()
    };
    let field = |outline: Loop| StampShape::Field {
        outline,
        side: side(),
    };
    let sharp = Loop::polygon(
        [(80.0, 30.0), (140.0, 30.0), (140.0, 70.0), (80.0, 70.0)]
            .map(|p| DVec2::new(p.0, p.1))
            .to_vec(),
        vec![0, 1, 2, 3],
    );
    let made = |shape: &StampShape| stamp(&base, &Plane::XY, shape, &[at(0.0, 0.0)], false, 0);
    assert!(made(&field(sharp)).is_err());
    // Rounds too tight for the side.
    assert!(made(&field(box_of(8.0))).is_err());
    let r = 12.0;
    let (_, solid) = made(&field(box_of(r))).unwrap();
    // Straight sides as the section says, four quarters of a dimple.
    let straight = 2.0 * (60.0 - 2.0 * r) + 2.0 * (40.0 - 2.0 * r);
    let run = side().run(T).unwrap();
    let dimple = StampShape::Dimple {
        diameter: 2.0 * r,
        side: side(),
    };
    let more = gained(&dimple, false) + straight * T * (run.middle - run.run);
    close(volume(&solid) - 200.0 * 100.0 * T, more);
    assert!((TAU - 4.0 * FRAC_PI_2).abs() < 1e-12);
}

#[test]
fn marks_are_grooves_or_only_drawn() {
    let base = plate(MaterialSide::Positive).part;
    let line = |a: (f64, f64), b: (f64, f64)| MarkLine {
        ends: [DVec2::new(a.0, a.1), DVec2::new(b.0, b.1)],
        seg: Seg::Line,
    };
    let mark = |lines: Vec<MarkLine>, depth: f64| Mark {
        tag: 0,
        top: true,
        lines,
        areas: Vec::new(),
        texts: Vec::new(),
        width: 1.0,
        depth,
    };
    let full = 200.0 * 100.0 * T;
    // One line, round at its ends.
    let one = mark(vec![line((50.0, 50.0), (150.0, 50.0))], 0.5);
    for back in [false, true] {
        let (part, solid) = engrave(&base, &Plane::XY, &one, back).unwrap();
        close(full - volume(&solid), 0.5 * (100.0 + PI / 4.0));
        close(
            volume(&part.flat_pattern().unwrap().solid),
            200.0 * 100.0 * T,
        );
        let faces = part.mark_faces(&solid);
        assert_eq!(faces.len(), 5);
        assert_eq!(faces.iter().filter(|f| f.3).count(), 1);
    }
    // A corner: the grooves share a quarter ring's worth at the round ends.
    let bent = vec![
        line((50.0, 50.0), (100.0, 50.0)),
        line((100.0, 50.0), (100.0, 80.0)),
    ];
    let area = marks::area_of(&mark(bent, 0.5));
    // Two strips and two half rounds, the shared square once, the outer
    // quarter round.
    close(area, 49.5 + 29.5 + 1.0 - 0.25 + PI / 16.0 + PI / 4.0);
    // Only drawn: the solid stays.
    let drawn = mark(vec![line((50.0, 50.0), (150.0, 50.0))], 0.0);
    let (part, solid) = engrave(&base, &Plane::XY, &drawn, false).unwrap();
    close(volume(&solid), full);
    assert_eq!(part.walls[0].marks.len(), 1);
    // Through the sheet, over its edge.
    let deep = mark(vec![line((50.0, 50.0), (150.0, 50.0))], T);
    let over = mark(vec![line((50.0, 50.0), (250.0, 50.0))], 0.5);
    assert!(engrave(&base, &Plane::XY, &deep, false).is_err());
    assert!(engrave(&base, &Plane::XY, &over, false).is_err());
}

/// The sides of a wall and of its bend lie in one plane, and each keeps its
/// face: a groove brings its own faces and joins none.
#[test]
fn a_groove_joins_no_faces_of_the_sheet() {
    let edge = EdgeRef { wall: 0, edge: 1 };
    let spec = WallOnEdgeSpec::new(edge, 30.0, FRAC_PI_2, BendSide::Positive);
    let bent = wall_on_edge(&plate(MaterialSide::Positive).part, &spec).unwrap();
    let mark = Mark {
        tag: 0,
        top: true,
        lines: vec![MarkLine {
            ends: [DVec2::new(50.0, 50.0), DVec2::new(150.0, 50.0)],
            seg: Seg::Line,
        }],
        areas: Vec::new(),
        texts: Vec::new(),
        width: 1.0,
        depth: 0.5,
    };
    for back in [false, true] {
        let (part, solid) = engrave(&bent.part, &Plane::XY, &mark, back).unwrap();
        close(
            volume(&bent.solid) - volume(&solid),
            0.5 * (100.0 + PI / 4.0),
        );
        // Two sides, two round ends and the floor.
        let own = part.mark_faces(&solid).len();
        assert_eq!(own, 5);
        assert_eq!(solid.faces.len(), bent.solid.faces.len() + own);
    }
}

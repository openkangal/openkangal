// SPDX-License-Identifier: AGPL-3.0-or-later
//! Walls from an open line, against lengths worked out by hand.

use super::tests::{bounds, valid};
use super::*;

const T: f64 = 2.0;
const R: f64 = 4.0;

fn at(points: &[(f64, f64)]) -> Vec<DVec2> {
    points.iter().map(|p| DVec2::new(p.0, p.1)).collect()
}

fn hat() -> Vec<DVec2> {
    at(&[
        (0.0, 0.0),
        (20.0, 0.0),
        (20.0, 30.0),
        (60.0, 30.0),
        (60.0, 0.0),
        (80.0, 0.0),
    ])
}

fn near(a: f64, b: f64) {
    assert!((a - b).abs() < 1e-6, "{a} is not {b}");
}

fn made(line: &LineBends, root: usize) -> (Plate, Vec<usize>, Vec<usize>) {
    let params = SheetParams::new(T, R);
    let factors: Vec<KFactor> = line.bends.iter().map(|_| KFactor::Din).collect();
    bent_line(&Plane::XY, line, &factors, [-10.0, 15.0], &params, root).unwrap()
}

#[test]
fn a_hat_keeps_its_flat_length_whichever_side_the_sheet_lies_on() {
    let points = hat();
    let segs = vec![Seg::Line; 5];
    for (side, straights) in [
        (MaterialSide::Positive, [14.0, 20.0, 32.0, 20.0, 14.0]),
        (MaterialSide::Negative, [16.0, 20.0, 28.0, 20.0, 16.0]),
    ] {
        let line = line_bends(&points, &segs, side, T, R).unwrap();
        for (a, b) in line.straights().iter().zip(straights) {
            near(*a, b);
        }
        let mut volumes = Vec::new();
        for root in 0..5 {
            let (plate, walls, bends) = made(&line, root);
            assert_eq!(walls[0], root);
            assert_eq!((walls.len(), bends.len()), (5, 4));
            volumes.push(valid(&plate.solid));
            let flat = plate.part.flat_pattern().unwrap();
            let size = flat.extent();
            near(size.max_element(), 130.165761);
            near(size.min_element(), 25.0);
            let (lo, hi) = bounds(&plate.solid);
            near(lo.z, -10.0);
            near(hi.z, 15.0);
            near(hi.x, 80.0);
        }
        // Walls and quarter rings.
        let ring = PI / 4.0 * ((R + T).powi(2) - R * R);
        let own = (straights.iter().sum::<f64>() * T + 4.0 * ring) * 25.0;
        for v in volumes {
            assert!((v - own).abs() < 1e-6 * own, "{v} is not {own}");
        }
    }
}

#[test]
fn an_arc_is_a_bend_of_its_own_radius() {
    // Up a quarter round of radius 10 to the left, the sheet on the left: the
    // line is the outer face, so the bend's inner radius is 8.
    let points = at(&[(0.0, 0.0), (30.0, 0.0), (40.0, 10.0), (40.0, 50.0)]);
    let segs = [
        Seg::Line,
        Seg::Arc {
            center: DVec2::new(30.0, 10.0),
            radius: 10.0,
            ccw: true,
        },
        Seg::Line,
    ];
    let line = line_bends(&points, &segs, MaterialSide::Positive, T, R).unwrap();
    assert_eq!(line.bends.len(), 1);
    near(line.bends[0].radius, 8.0);
    near(line.bends[0].turn, PI / 2.0);
    let (plate, ..) = made(&line, 0);
    let (_, hi) = bounds(&plate.solid);
    near(hi.x, 40.0);
    near(hi.y, 50.0);
    // On the other side it is the inner face.
    let line = line_bends(&points, &segs, MaterialSide::Negative, T, R).unwrap();
    near(line.bends[0].radius, 10.0);
}

#[test]
fn a_line_that_cannot_be_bent_is_refused() {
    let line = |points: &[(f64, f64)]| {
        let segs = vec![Seg::Line; points.len() - 1];
        line_bends(&at(points), &segs, MaterialSide::Positive, T, R)
    };
    // The leg of 10 loses 6 at both ends.
    let short = [(0.0, 0.0), (20.0, 0.0), (20.0, 10.0), (0.0, 10.0)];
    assert!(matches!(line(&short), Err(SheetError::Refused(_))));
    let back = [(0.0, 0.0), (20.0, 0.0), (5.0, 0.0)];
    assert!(matches!(line(&back), Err(SheetError::Refused(_))));
    // Two pieces in one line are one wall.
    let straight = line(&[(0.0, 0.0), (20.0, 0.0), (50.0, 0.0)]).unwrap();
    assert_eq!(straight.straights().len(), 1);
    near(straight.straights()[0], 50.0);
}

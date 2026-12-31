// SPDX-License-Identifier: AGPL-3.0-or-later
//! Solids read as sheets (docs/design/sheetmetal-from-solid.md) against flat
//! sizes worked out by hand. The sheet is 2 mm thick, bends have radius 4.

use super::*;
use crate::boolean::{subtract, BooleanResult};
use crate::measure::solid_properties;

const T: f64 = 2.0;
const R: f64 = 4.0;

fn params() -> SheetParams {
    SheetParams::new(T, R)
}

fn close(a: f64, b: f64) {
    assert!((a - b).abs() <= 1e-6 * b.abs().max(1.0), "{a} is not {b}");
}

fn rect(a: (f64, f64), b: (f64, f64)) -> Region {
    let points = [(a.0, a.1), (b.0, a.1), (b.0, b.1), (a.0, b.1)];
    Region {
        outer: Loop::polygon(
            points.map(|p| DVec2::new(p.0, p.1)).to_vec(),
            vec![0, 1, 2, 3],
        ),
        holes: Vec::new(),
    }
}

fn less(a: &Solid, b: &Solid) -> Solid {
    match subtract(a, b).unwrap() {
        BooleanResult::Solid { solid, .. } => solid,
        BooleanResult::Empty => panic!("nothing left"),
    }
}

fn din(radius: f64, _: f64) -> Option<KFactor> {
    Some(KFactor::Value(KFactor::din(radius, T)))
}

fn spec(open: Vec<usize>) -> ReadSpec<'static> {
    ReadSpec {
        base: None,
        open,
        radius: R,
        gap: 0.2,
        k: &din,
    }
}

/// The bracket of the flange tests: a plate with a wall on two edges.
fn bracket() -> SheetPart {
    let base = plate(
        &Plane::XY,
        rect((0.0, 0.0), (60.0, 40.0)),
        &params(),
        MaterialSide::Positive,
    );
    let mut part = base.unwrap().part;
    for (edge, side, height) in [(1, BendSide::Positive, 40.0), (3, BendSide::Negative, 25.0)] {
        let edge = EdgeRef { wall: 0, edge };
        let spec = WallOnEdgeSpec::new(edge, height, PI / 2.0, side);
        part = wall_on_edge(&part, &spec).unwrap().part;
    }
    part
}

#[test]
fn a_bent_part_read_back_has_the_same_flat() {
    let part = bracket();
    let solid = part.solid().unwrap();
    let (read, faces) = read_solid(&solid, &spec(Vec::new()), &params()).unwrap();
    assert_eq!((read.part.walls.len(), read.part.bends.len()), (3, 2));
    assert_eq!(faces.len(), 3);
    let area = |p: &SheetPart| p.flat_pattern().unwrap().region.outer.exact_area();
    close(area(&read.part), area(&part));
    let volume = |s: &Solid| solid_properties(s).unwrap().volume;
    close(volume(&read.solid), volume(&solid));
    // From the other skin too.
    let other = read_solid(
        &solid,
        &ReadSpec {
            base: solid_faces_opposite(&solid, faces[0]),
            ..spec(Vec::new())
        },
        &params(),
    );
    close(area(&other.unwrap().0.part), area(&part));
}

fn solid_faces_opposite(solid: &Solid, face: usize) -> Option<usize> {
    let n = solid.faces[face].plane()?.normal();
    let at = inside(solid, face)? - n * T;
    (0..solid.faces.len()).find(|f| {
        solid.faces[*f]
            .plane()
            .is_some_and(|p| p.normal().dot(n) < -0.999 && (p.origin - at).dot(n).abs() < 1e-9)
    })
}

/// A box 60 x 60 x 30, open above, 2 mm thick, with sharp edges.
fn shelled() -> Solid {
    let block = prism(&Plane::XY, &[rect((0.0, 0.0), (60.0, 60.0))], 0.0, 30.0).0;
    let room = prism(&Plane::XY, &[rect((2.0, 2.0), (58.0, 58.0))], 2.0, 40.0).0;
    less(&block, &room)
}

#[test]
fn a_shelled_box_becomes_a_cross() {
    let solid = shelled();
    let links = solid_links(&solid, None, &[]).unwrap();
    close(links.thickness, 2.0);
    assert_eq!((links.round, links.bent.len(), links.open.len()), (0, 4, 4));
    let (read, _) = read_solid(&solid, &spec(Vec::new()), &params()).unwrap();
    assert_eq!((read.part.walls.len(), read.part.bends.len()), (5, 4));
    let e = read.part.flat_pattern().unwrap().extent();
    close(e.x, 111.082881);
    close(e.y, 111.082881);
    // It stands where the box stood.
    let z = read.solid.vertices.iter().map(|p| p.z);
    close(z.fold(f64::MIN, f64::max), 30.0);
    // One edge of the floor cut open: its wall hangs on the one beside it.
    let floor = solid.edges.iter().position(|e| {
        let (a, b) = (e.eval(e.t0), e.eval(e.t1));
        a.z.abs() + b.z.abs() + a.y.abs() + b.y.abs() < 1e-9
    });
    let picked = vec![floor.unwrap()];
    let before = links;
    let links = solid_links(&solid, None, &picked).unwrap();
    assert_eq!(links.open.len(), 4);
    assert_ne!(links.bent, before.bent);
    let (read, _) = read_solid(&solid, &spec(picked), &params()).unwrap();
    assert_eq!(read.part.bends.len(), 4);
}

#[test]
fn what_is_no_sheet_is_named() {
    let block = prism(&Plane::XY, &[rect((0.0, 0.0), (60.0, 50.0))], 0.0, 40.0).0;
    let read = |s: &Solid| read_solid(s, &spec(Vec::new()), &params()).map(|_| ());
    assert!(matches!(
        read(&block),
        Err(ReadError::Two(_) | ReadError::Thickness(_))
    ));
    // Another thickness than the part has.
    let thick = prism(&Plane::XY, &[rect((0.0, 0.0), (60.0, 50.0))], 0.0, 3.0).0;
    match read(&thick) {
        Err(ReadError::Thickness(t)) => close(t, 3.0),
        other => panic!("{other:?}"),
    }
    // A pocket half way through.
    let sheet = prism(&Plane::XY, &[rect((0.0, 0.0), (60.0, 50.0))], 0.0, 2.0).0;
    let tool = prism(&Plane::XY, &[rect((10.0, 10.0), (20.0, 20.0))], 1.0, 5.0).0;
    assert!(matches!(
        read(&less(&sheet, &tool)),
        Err(ReadError::Faces(..))
    ));
    // One through it is an opening of the wall.
    let tool = prism(&Plane::XY, &[rect((10.0, 10.0), (20.0, 20.0))], -1.0, 5.0).0;
    let (read, _) = read_solid(&less(&sheet, &tool), &spec(Vec::new()), &params()).unwrap();
    assert_eq!(read.part.walls[0].region.holes.len(), 1);
}

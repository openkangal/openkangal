// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a size note measures: the diameter of a round face, or how far two
//! faces are apart (docs/design/part-notes.md, "Sizes").

use super::Face;
use glam::DVec3;
use kangal_notes::motions::Element;

/// Directions whose cross product is shorter than this are parallel.
const PARALLEL: f64 = 1e-6;

/// Which way a size is measured.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Direction {
    /// Across a round face, square to its axis if it has one.
    Across(Option<DVec3>),
    /// Along this direction.
    Along(DVec3),
}

#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Measured {
    /// mm.
    pub value: f64,
    /// What stands before it: `Ø`, `SØ` or nothing.
    pub sign: &'static str,
    pub direction: Direction,
}

/// The size `faces` have, or why they have none (an i18n key).
pub fn measure(faces: &[Face]) -> Result<Measured, &'static str> {
    let first = faces.first().ok_or("err_note_faces")?;
    if let Some(radius) = first.radius {
        // One hole, or several of one size.
        let same = |f: &Face| f.radius.is_some_and(|r| (r - radius).abs() < 1e-6);
        if faces.iter().all(same) && (faces.len() == 1 || faces.len() > 2 || coaxial(faces)) {
            let (sign, axis) = match first.element {
                Some(Element::Axis { along, .. }) => ("\u{d8}", Some(along)),
                _ => ("S\u{d8}", None),
            };
            return Ok(Measured {
                value: 2.0 * radius,
                sign,
                direction: Direction::Across(axis),
            });
        }
    }
    let [a, b] = faces else {
        return Err("err_note_size");
    };
    let (Some(a), Some(b)) = (a.element, b.element) else {
        return Err("err_note_size");
    };
    let apart = between(a, b).ok_or("err_note_level")?;
    let value = apart.length();
    if value < PARALLEL {
        return Err("err_note_level");
    }
    Ok(Measured {
        value,
        sign: "",
        direction: Direction::Along(apart / value),
    })
}

fn coaxial(faces: &[Face]) -> bool {
    match (faces[0].element, faces[1].element) {
        (Some(a), Some(b)) => between(a, b).is_some_and(|d| d.length() < PARALLEL),
        _ => false,
    }
}

/// From `a` square to `b`; `None` when they are not parallel.
fn between(a: Element, b: Element) -> Option<DVec3> {
    use Element::*;
    match (a, b) {
        (Plane { at, normal }, Plane { at: q, normal: m }) => {
            let level = normal.cross(m).length() < PARALLEL;
            level.then(|| normal * (q - at).dot(normal))
        }
        (Axis { at, along }, Axis { at: q, along: e }) => {
            let level = along.cross(e).length() < PARALLEL;
            level.then(|| (q - at) - along * (q - at).dot(along))
        }
        (Axis { at, along }, Plane { at: q, normal }) => {
            let level = along.dot(normal).abs() < PARALLEL;
            level.then(|| normal * (q - at).dot(normal))
        }
        (Plane { .. }, Axis { .. }) => between(b, a).map(|d| -d),
        (Point(p), Plane { at, normal }) => Some(normal * (at - p).dot(normal)),
        (Plane { .. }, Point(_)) => between(b, a).map(|d| -d),
        (Point(p), Point(q)) => Some(q - p),
        (Point(p), Axis { at, along }) => {
            let to = at - p;
            Some(to - along * to.dot(along))
        }
        (Axis { .. }, Point(_)) => between(b, a).map(|d| -d),
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn face(element: Element, radius: Option<f64>) -> Face {
        Face {
            shape: 0,
            face: 0,
            element: Some(element),
            radius,
        }
    }

    fn plane(at: DVec3, normal: DVec3) -> Face {
        face(Element::Plane { at, normal }, None)
    }

    fn bore(x: f64, y: f64, radius: f64) -> Face {
        let at = DVec3::new(x, y, 0.0);
        let along = DVec3::Z;
        face(Element::Axis { at, along }, Some(radius))
    }

    #[test]
    fn sizes_of_a_plate_with_two_bores() {
        let under = plane(DVec3::ZERO, -DVec3::Z);
        let top = plane(DVec3::new(5.0, 5.0, 10.0), DVec3::Z);
        let thick = measure(&[under.clone(), top.clone()]).unwrap();
        assert_eq!((thick.value, thick.sign), (10.0, ""));
        assert_eq!(thick.direction, Direction::Along(DVec3::Z));
        let one = measure(&[bore(30.0, 30.0, 12.5)]).unwrap();
        assert_eq!((one.value, one.sign), (25.0, "\u{d8}"));
        // Two halves of one bore are one bore, two bores a distance.
        let halves = [bore(30.0, 30.0, 12.5), bore(30.0, 30.0, 12.5)];
        assert_eq!(measure(&halves).unwrap().value, 25.0);
        let pair = [bore(30.0, 30.0, 12.5), bore(70.0, 60.0, 12.5)];
        assert_eq!(measure(&pair).unwrap().value, 50.0);
        let side = plane(DVec3::ZERO, -DVec3::X);
        assert_eq!(
            measure(&[side.clone(), bore(30.0, 30.0, 5.0)])
                .unwrap()
                .value,
            30.0
        );
        assert_eq!(measure(&[side, top]), Err("err_note_level"));
        assert_eq!(measure(&[under]), Err("err_note_size"));
    }
}

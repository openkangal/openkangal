// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the filled cut of a body can lie (docs/design/view-display.md,
//! "Live section").

use super::{Cut, Keep, Section};
use glam::DVec3;

/// The part of the plane `cut` of `section` inside the box from `lo` to `hi`
/// where the plane bounds what is left: the corners of a convex face, against
/// the clock seen from the side taken away. Fewer than three: no such part.
pub fn cut_face(section: &Section, cut: &Cut, [lo, hi]: [DVec3; 2]) -> Vec<DVec3> {
    let outward = -cut.kept();
    let middle = 0.5 * (lo + hi);
    let reach = (hi - lo).length();
    if !reach.is_finite() || cut.depth(middle).abs() > 0.5 * reach {
        return Vec::new();
    }
    let on = middle + outward * cut.depth(middle);
    let right = outward.any_orthonormal_vector();
    let up = outward.cross(right);
    let mut face: Vec<DVec3> = [(-1.0, -1.0), (1.0, -1.0), (1.0, 1.0), (-1.0, 1.0)]
        .map(|(x, y)| on + (right * x + up * y) * reach)
        .to_vec();
    for axis in 0..3 {
        clip(&mut face, |p| p[axis] - lo[axis]);
        clip(&mut face, |p| hi[axis] - p[axis]);
    }
    for other in section.active().filter(|c| *c != cut) {
        // Of a corner cut out, what the others take as well.
        let side = match section.keep {
            Keep::Common => 1.0,
            Keep::Any => -1.0,
        };
        clip(&mut face, |p| side * other.depth(p));
    }
    face
}

/// Leaves of a convex face what has a depth of 0 or more.
fn clip(face: &mut Vec<DVec3>, depth: impl Fn(DVec3) -> f64) {
    let mut out = Vec::with_capacity(face.len() + 1);
    for (i, &a) in face.iter().enumerate() {
        let b = face[(i + 1) % face.len()];
        let (da, db) = (depth(a), depth(b));
        if da >= 0.0 {
            out.push(a);
        }
        if (da >= 0.0) != (db >= 0.0) {
            out.push(a.lerp(b, da / (da - db)));
        }
    }
    *face = out;
}

#[cfg(test)]
mod tests {
    use super::*;

    /// The area, positive against the clock seen from the side of `out`.
    fn area(face: &[DVec3], out: DVec3) -> f64 {
        (1..face.len().saturating_sub(1))
            .map(|k| (face[k] - face[0]).cross(face[k + 1] - face[0]).dot(out) / 2.0)
            .sum()
    }

    #[test]
    fn the_face_fills_the_box_and_looks_to_what_is_gone() {
        let bar = [DVec3::ZERO, DVec3::new(10.0, 10.0, 40.0)];
        let mut section = Section {
            on: true,
            ..Section::default()
        };
        section.cuts[0] = Cut::new(DVec3::Z * 15.0, DVec3::Z).unwrap();
        let near = |got: f64, want: f64| assert!((got - want).abs() < 1e-9, "{got}, not {want}");
        let of = |section: &Section, k: usize| cut_face(section, &section.cuts[k], bar);
        near(area(&of(&section, 0), DVec3::Z), 100.0);
        section.cuts[0].flip = true;
        near(area(&of(&section, 0), -DVec3::Z), 100.0);
        section.cuts[0].flip = false;
        // Two planes: what both leave, and a corner cut out.
        section.cuts[1] = Cut::new(DVec3::X * 4.0, DVec3::X).unwrap();
        near(area(&of(&section, 0), DVec3::Z), 40.0);
        near(area(&of(&section, 1), DVec3::X), 150.0);
        section.keep = Keep::Any;
        near(area(&of(&section, 0), DVec3::Z), 60.0);
        near(area(&of(&section, 1), DVec3::X), 250.0);
        // Slanted, and beside the box.
        section.cuts[1].on = false;
        section.cuts[0] = Cut::new(DVec3::splat(5.0), DVec3::new(1.0, 0.0, 1.0)).unwrap();
        let out = section.cuts[0].normal;
        near(area(&of(&section, 0), out), 100.0 * 2.0_f64.sqrt());
        section.cuts[0] = Cut::new(DVec3::Z * 41.0, DVec3::Z).unwrap();
        assert!(of(&section, 0).len() < 3);
    }
}

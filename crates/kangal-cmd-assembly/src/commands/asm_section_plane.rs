// SPDX-License-Identifier: AGPL-3.0-or-later
//! Where the plane of Sectioning stands (docs/design/assembly.md): square to
//! an axis of the product or to a picked element, moved along that
//! direction and tilted about the two directions in the plane; and the cut
//! it makes in the view.

use crate::view_settings::{Cut, Keep, Section, MAX_CUTS};
use glam::{DQuat, DVec2, DVec3};
use kangal_kernel::hlr::ViewFrame;

/// The planes offered: normal to the product's X, Y or Z.
pub const SECTION_PLANES: &[&str] = &["asm_sec_plane_yz", "asm_sec_plane_zx", "asm_sec_plane_xy"];

/// The most a plane is tilted, radians: upright to what it is square to it
/// could not be moved any more.
pub(super) const MOST_TILT: f64 = 85.0 * std::f64::consts::PI / 180.0;

/// The section plane normal to axis `plane` (0 X, 1 Y, 2 Z) at `at`.
pub fn section_frame(plane: usize, at: f64) -> ViewFrame {
    let (x, y) = match plane {
        0 => (DVec3::Y, DVec3::Z),
        1 => (DVec3::Z, DVec3::X),
        _ => (DVec3::X, DVec3::Y),
    };
    let normal = x.cross(y);
    ViewFrame {
        origin: normal * at,
        x,
        y,
    }
}

/// A plane through `origin` normal to `normal`, whose look is against it.
pub(super) fn frame_across(origin: DVec3, normal: DVec3) -> Option<ViewFrame> {
    let n = normal.try_normalize()?;
    let x = n.any_orthonormal_vector();
    Some(ViewFrame {
        origin,
        x,
        y: n.cross(x),
    })
}

/// The way `frame` faces: its positions count along it.
pub(super) fn normal(frame: &ViewFrame) -> DVec3 {
    -frame.look()
}

/// `frame` tilted about its own x by `tilt[0]` and then its new y by
/// `tilt[1]`, round the point of it nearest `middle`.
pub(super) fn tilted(frame: &ViewFrame, tilt: [f64; 2], middle: DVec3) -> ViewFrame {
    if tilt == [0.0; 2] {
        return *frame;
    }
    let n = normal(frame);
    let pivot = middle - n * (middle - frame.origin).dot(n);
    let first = DQuat::from_axis_angle(frame.x, tilt[0]);
    let q = DQuat::from_axis_angle(first * frame.y, tilt[1]) * first;
    ViewFrame {
        origin: pivot + q * (frame.origin - pivot),
        x: q * frame.x,
        y: q * frame.y,
    }
}

/// How far a plane tilted to `now` from `before` moves along `before` when it
/// is dragged by `by`.
pub(super) fn dragged(before: &ViewFrame, now: &ViewFrame, by: DVec3, seen: f64) -> f64 {
    let (a, n) = (normal(before), normal(now));
    // A plane seen at a slant shows only a part of the way.
    by.dot(n) / seen.max(0.05) / a.dot(n).max(MOST_TILT.cos().powi(2))
}

/// The live section that takes away what `frame` faces (`flip`: what is
/// behind it), looking as `like` does. `slice`: only that much, mm, is left
/// behind the plane; 0: all.
pub(super) fn live(frame: &ViewFrame, flip: bool, slice: f64, like: &Section) -> Section {
    let off = Section::default().cuts;
    let mut cuts: [Cut; MAX_CUTS] = off.map(|c| Cut { on: false, ..c });
    cuts[0] = Cut {
        on: true,
        origin: frame.origin,
        normal: normal(frame),
        offset: 0.0,
        flip,
    };
    if slice > 0.0 {
        cuts[1] = Cut {
            offset: if flip { slice } else { -slice },
            flip: !flip,
            ..cuts[0]
        };
    }
    Section {
        on: true,
        cuts,
        keep: Keep::Common,
        ..*like
    }
}

/// The area inside loops in the plane: outer loops counter-clockwise,
/// holes clockwise.
pub(super) fn area(faces: &[Vec<Vec<DVec2>>]) -> f64 {
    faces
        .iter()
        .flatten()
        .map(|lp| {
            let n = lp.len();
            (0..n).map(|i| lp[i].perp_dot(lp[(i + 1) % n])).sum::<f64>() / 2.0
        })
        .sum()
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_frames_look_along_the_axes_and_a_square_has_its_area() {
        for (plane, normal) in [(0, DVec3::X), (1, DVec3::Y), (2, DVec3::Z)] {
            let f = section_frame(plane, 7.0);
            assert!((f.look() + normal).length() < 1e-12);
            assert!((f.origin - normal * 7.0).length() < 1e-12);
        }
        let square = vec![
            DVec2::ZERO,
            DVec2::new(10.0, 0.0),
            DVec2::new(10.0, 10.0),
            DVec2::new(0.0, 10.0),
        ];
        let hole: Vec<DVec2> = square
            .iter()
            .rev()
            .map(|p| *p * 0.2 + DVec2::splat(4.0))
            .collect();
        assert!((area(&[vec![square, hole]]) - 96.0).abs() < 1e-9);
    }

    #[test]
    fn a_tilted_plane_goes_through_the_same_middle_and_follows_the_hand() {
        let middle = DVec3::new(5.0, -3.0, 20.0);
        let flat = section_frame(2, 12.0);
        let tilt = [30f64.to_radians(), -20f64.to_radians()];
        let now = tilted(&flat, tilt, middle);
        // The point of the plane under the middle stays on it.
        let on = DVec3::new(5.0, -3.0, 12.0);
        assert!((on - now.origin).dot(normal(&now)).abs() < 1e-12);
        let turned = normal(&now).dot(DVec3::Z);
        assert!((turned - tilt[0].cos() * tilt[1].cos()).abs() < 1e-12);
        // Dragged along its normal by 4, seen from its side.
        let by = normal(&now) * 4.0;
        let step = dragged(&flat, &now, by, 1.0);
        let moved = tilted(&section_frame(2, 12.0 + step), tilt, middle);
        let gone = (moved.origin - now.origin).dot(normal(&now));
        assert!((gone - 4.0).abs() < 1e-9, "{gone}");
    }

    #[test]
    fn the_view_loses_the_side_the_plane_faces() {
        let f = section_frame(0, 7.0);
        let s = live(&f, false, 0.0, &Section::default());
        assert!(s.keeps(DVec3::X * 6.0, 0.0) && !s.keeps(DVec3::X * 8.0, 0.0));
        let s = live(&f, true, 0.0, &Section::default());
        assert!(!s.keeps(DVec3::X * 6.0, 0.0) && s.keeps(DVec3::X * 8.0, 0.0));
        // A slice 3 thick on either side.
        for (flip, inside, outside) in [(false, 5.0, 3.0), (true, 9.0, 11.0)] {
            let s = live(&f, flip, 3.0, &Section::default());
            assert!(s.keeps(DVec3::X * inside, 0.0) && !s.keeps(DVec3::X * outside, 0.0));
        }
    }
}

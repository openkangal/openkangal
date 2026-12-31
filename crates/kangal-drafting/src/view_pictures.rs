// SPDX-License-Identifier: AGPL-3.0-or-later
//! Pictures from any corner (docs/design/drawing-parts.md, "Pictures"): the
//! frame of an isometric view and of one with the depth at half, and the
//! quarter or half cut away in it.

use crate::drawing::View;
use glam::DVec3;
use kangal_kernel::hlr::{Notch, ViewFrame};
use serde::{Deserialize, Serialize};

/// The corners a picture looks from: to the right (else the left), from
/// above (else below), from the front (else behind).
pub const CORNERS: [[bool; 3]; 8] = [
    [true, true, true],
    [false, true, true],
    [true, true, false],
    [false, true, false],
    [true, false, true],
    [false, false, true],
    [true, false, false],
    [false, false, false],
];
pub const CORNER_KEYS: &[&str] = &[
    "drw_corner_right_above",
    "drw_corner_left_above",
    "drw_corner_right_above_behind",
    "drw_corner_left_above_behind",
    "drw_corner_right_below",
    "drw_corner_left_below",
    "drw_corner_right_below_behind",
    "drw_corner_left_below_behind",
];

/// The frame that looks at what `front` shows from `corner`: all three axes
/// at one length (0.816497), or with `half_depth` the two of the front at
/// 0.942809 and its depth at half of that.
pub fn corner_frame(front: &ViewFrame, corner: [bool; 3], half_depth: bool) -> ViewFrame {
    let [right, above, before] = corner.map(|b| if b { 1.0 } else { -1.0 });
    let depth = if half_depth { 7f64.sqrt() } else { 1.0 };
    let towards = -front.look();
    let e = front.x * right + front.y * above + towards * (before * depth);
    let e = e.normalize();
    let x = front.y.cross(e).normalize();
    ViewFrame {
        origin: front.origin,
        x,
        y: e.cross(x),
    }
}

/// What is cut away.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Default, Serialize, Deserialize)]
pub enum CutAway {
    #[default]
    Quarter,
    /// The half towards the eye along the document's X axis.
    HalfX,
    HalfY,
}

/// The quarter or half towards the eye taken away, down to a point.
#[derive(Clone, Copy, Debug, PartialEq, Serialize, Deserialize)]
pub struct CornerCut {
    /// In the space of the document, mm.
    pub at: [f64; 3],
    #[serde(default)]
    pub away: CutAway,
}

impl CornerCut {
    /// As the kernel cuts it for `view`.
    pub(crate) fn notch(&self, view: &View) -> Notch {
        let eye = -view.frame.view_frame().look();
        let to_eye = |d: DVec3| if d.dot(eye) < 0.0 { -d } else { d };
        let (x, y) = (to_eye(DVec3::X), to_eye(DVec3::Y));
        let (x, y) = match self.away {
            CutAway::Quarter => (x, Some(y)),
            CutAway::HalfX => (x, None),
            CutAway::HalfY => (y, None),
        };
        Notch {
            at: DVec3::from_array(self.at),
            x,
            y,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing_view::{isometric_frame, model_front};
    use glam::DVec2;

    fn axes(f: &ViewFrame) -> [DVec2; 3] {
        [DVec3::X, DVec3::Y, DVec3::Z].map(|a| DVec2::new(a.dot(f.x), a.dot(f.y)))
    }

    #[test]
    fn four_corners_from_above() {
        let front = model_front(DVec3::ZERO);
        let want = [
            ([true, true, true], (-30.0, 30.0)),
            ([true, true, false], (-150.0, -30.0)),
            ([false, true, false], (150.0, -150.0)),
            ([false, true, true], (30.0, 150.0)),
        ];
        for (corner, (x, y)) in want {
            let [ax, ay, az] = axes(&corner_frame(&front, corner, false));
            assert!((ax.to_angle().to_degrees() - x).abs() < 1e-9, "{corner:?}");
            assert!((ay.to_angle().to_degrees() - y).abs() < 1e-9, "{corner:?}");
            assert!((az.to_angle().to_degrees() - 90.0).abs() < 1e-9);
            for a in [ax, ay, az] {
                assert!((a.length() - 0.816497).abs() < 1e-6);
            }
        }
        // The first is the one there always was.
        let (new, old) = (
            corner_frame(&front, CORNERS[0], false),
            isometric_frame(&front),
        );
        assert!((new.x - old.x).length() < 1e-12 && (new.y - old.y).length() < 1e-12);
    }

    #[test]
    fn the_depth_at_half() {
        let front = model_front(DVec3::ZERO);
        let [x, y, z] = axes(&corner_frame(&front, CORNERS[0], true));
        assert!((x.length() - 0.942809).abs() < 1e-6);
        assert!((y.length() - 0.471405).abs() < 1e-6);
        assert!((z.length() - 0.942809).abs() < 1e-6);
        assert!((x.to_angle().to_degrees() + 7.1808).abs() < 1e-4);
        assert!((y.to_angle().to_degrees() - 41.4096).abs() < 1e-4);
    }
}

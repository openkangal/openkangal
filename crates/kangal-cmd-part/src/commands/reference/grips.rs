// SPDX-License-Identifier: AGPL-3.0-or-later
//! The grips of points, lines and planes (docs/design/grips.md), taken from
//! the element the values make.

use super::{Kind, RefCommand};
use crate::command::Cx;
use crate::grip::Grip;
use crate::reference::{part_extent, Resolved};
use glam::DVec3;
use kangal_kernel::geom::Plane;
use std::f64::consts::TAU;

impl RefCommand {
    pub(super) fn own_grips(&self, cx: &Cx) -> Vec<Grip> {
        match (self.kind, self.ty, self.result.made()) {
            (Kind::Point, 0, Some(Resolved::Point(p))) => [
                ("f_pt_x", DVec3::X, self.xyz.x),
                ("f_pt_y", DVec3::Y, self.xyz.y),
                ("f_pt_z", DVec3::Z, self.xyz.z),
            ]
            .map(|(key, dir, v)| Grip::line(key, *p - dir * v, dir))
            .to_vec(),
            (Kind::Line, ty, Some(Resolved::Line { start, end })) => {
                // Between two points (or circles) both lengths go outwards;
                // from one point both are measured along the line.
                match ty {
                    0 | 6 => ends(*start, *end, self.pp_start, self.pp_end, true),
                    _ => ends(*start, *end, self.start, self.end, false),
                }
            }
            (Kind::Plane, 0, Some(Resolved::Plane(plane))) => {
                let n = plane.normal();
                let dir = if self.reversed { -n } else { n };
                let at = on(plane, part_extent(cx).0) - dir * self.offset;
                vec![
                    Grip::line("f_pl_offset", at, dir),
                    Grip::flip("f_pl_reversed", at, -dir),
                ]
            }
            (Kind::Plane, 2, Some(Resolved::Plane(plane))) => {
                // The plane turns about its own x, the axis.
                let (sin, cos) = self.angle.sin_cos();
                let from = plane.y * cos - plane.x.cross(plane.y) * sin;
                let (centre, half) = part_extent(cx);
                let foot = plane.x * plane.x.dot(centre - plane.origin);
                let at = plane.origin + foot;
                vec![Grip::circle("f_pl_angle", at, plane.x, from, half).range(-TAU, TAU)]
            }
            _ => Vec::new(),
        }
    }
}

/// `p` moved onto `plane`.
fn on(plane: &Plane, p: DVec3) -> DVec3 {
    let n = plane.normal();
    p - n * n.dot(p - plane.origin)
}

/// The grips of the two ends of a line of the lengths `from` and `to`.
fn ends(start: DVec3, end: DVec3, from: f64, to: f64, outwards: bool) -> Vec<Grip> {
    let way = end - start;
    // A line whose end is given before its start runs against its direction.
    let dir = match !outwards && to < from {
        true => -way,
        false => way,
    };
    let Some(dir) = dir.try_normalize() else {
        return Vec::new();
    };
    let first = if outwards { -dir } else { dir };
    vec![
        Grip::line("f_ln_start", start - first * from, first),
        Grip::line("f_ln_end", end - dir * to, dir),
    ]
}

#[cfg(test)]
mod tests {
    use super::*;

    fn heads(grips: &[Grip], from: f64, to: f64) -> [DVec3; 2] {
        [grips[0].head(from), grips[1].head(to)]
    }

    #[test]
    fn the_arrows_stand_at_the_ends_of_the_line() {
        // From (10, 0, 0) along x, from -5 to 20; and a line whose end lies
        // before its start.
        let p = |x: f64| DVec3::new(x, 0.0, 0.0);
        let g = ends(p(5.0), p(30.0), -5.0, 20.0, false);
        assert_eq!(heads(&g, -5.0, 20.0), [p(5.0), p(30.0)]);
        assert_eq!(heads(&g, 0.0, 0.0), [p(10.0), p(10.0)]);
        let g = ends(p(30.0), p(5.0), 20.0, -5.0, false);
        assert_eq!(heads(&g, 0.0, 0.0), [p(10.0), p(10.0)]);
        // Between (0, 0, 0) and (10, 0, 0), 2 and 3 longer.
        let g = ends(p(-2.0), p(13.0), 2.0, 3.0, true);
        assert_eq!(heads(&g, 4.0, 0.0), [p(-4.0), p(10.0)]);
    }
}

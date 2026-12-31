// SPDX-License-Identifier: AGPL-3.0-or-later
//! The outline of the live section (docs/design/view-display.md, "Live
//! section"), for the window and for the pictures without one.

use super::{Keep, Section};
use glam::DVec3;
use kangal_kernel::geom::Mesh;

/// The lines in which the planes of `section` cut the triangles of `mesh`,
/// each only where it bounds what is left.
pub fn outline(mesh: &Mesh, section: &Section, out: &mut Vec<[DVec3; 2]>) {
    let cuts: Vec<_> = section.active().collect();
    let keeps = section.keep == Keep::Common;
    for (i, cut) in cuts.iter().enumerate() {
        for t in &mesh.tris {
            let d = t.p.map(|p| cut.depth(p));
            let mut ends = [DVec3::ZERO; 2];
            let mut n = 0;
            for k in 0..3 {
                let (a, b) = (k, (k + 1) % 3);
                // Each side counts its first end and not its second, so a
                // corner in the plane is met once.
                if (d[a] < 0.0) != (d[b] < 0.0) && n < 2 {
                    ends[n] = t.p[a].lerp(t.p[b], d[a] / (d[a] - d[b]));
                    n += 1;
                }
            }
            if n < 2 {
                continue;
            }
            // Of it, what the other planes leave (or, where a corner is
            // cut out, what they take as well).
            let (mut lo, mut hi) = (0.0f64, 1.0f64);
            for (_, other) in cuts.iter().enumerate().filter(|(j, _)| *j != i) {
                let side = if keeps { 1.0 } else { -1.0 };
                let (a, b) = (side * other.depth(ends[0]), side * other.depth(ends[1]));
                match (a >= 0.0, b >= 0.0) {
                    (true, true) => {}
                    (false, false) => hi = -1.0,
                    (true, false) => hi = hi.min(a / (a - b)),
                    (false, true) => lo = lo.max(a / (a - b)),
                }
            }
            if lo < hi {
                out.push([ends[0].lerp(ends[1], lo), ends[0].lerp(ends[1], hi)]);
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::super::Cut;
    use super::*;

    /// A square bar along Z, 10 wide and 40 long, as triangles.
    fn bar() -> Mesh {
        let mut m = Mesh::default();
        let c = |i: usize| {
            DVec3::new(
                if i & 1 == 0 { 0.0 } else { 10.0 },
                if i & 2 == 0 { 0.0 } else { 10.0 },
                if i & 4 == 0 { 0.0 } else { 40.0 },
            )
        };
        let faces = [
            [0, 2, 3, 1],
            [4, 5, 7, 6],
            [0, 1, 5, 4],
            [2, 6, 7, 3],
            [0, 4, 6, 2],
            [1, 3, 7, 5],
        ];
        for (f, q) in faces.iter().enumerate() {
            m.push_tri(c(q[0]), c(q[1]), c(q[2]), f as u32);
            m.push_tri(c(q[0]), c(q[2]), c(q[3]), f as u32);
        }
        m
    }

    fn length(lines: &[[DVec3; 2]]) -> f64 {
        lines.iter().map(|[a, b]| a.distance(*b)).sum()
    }

    #[test]
    fn the_outline_goes_round_the_cut_and_ends_at_another_plane() {
        let mut section = Section {
            on: true,
            ..Section::default()
        };
        section.cuts[0] = Cut::new(DVec3::new(0.0, 0.0, 15.0), DVec3::Z).unwrap();
        let mut lines = Vec::new();
        outline(&bar(), &section, &mut lines);
        assert!((length(&lines) - 40.0).abs() < 1e-9);
        // A second plane halves the bar: round the first cut 5 + 10 + 5 is
        // left, round the second 15 + 5... of the part below the first.
        section.cuts[1] = Cut::new(DVec3::new(5.0, 0.0, 0.0), DVec3::X).unwrap();
        lines.clear();
        outline(&bar(), &section, &mut lines);
        assert!((length(&lines) - (20.0 + 40.0)).abs() < 1e-9);
        // The corner cut out: the same planes, the parts above 15.
        section.keep = Keep::Any;
        lines.clear();
        outline(&bar(), &section, &mut lines);
        assert!((length(&lines) - (20.0 + 60.0)).abs() < 1e-9);
    }
}

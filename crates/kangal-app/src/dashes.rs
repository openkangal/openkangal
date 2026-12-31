// SPDX-License-Identifier: AGPL-3.0-or-later
//! Paths on the screen cut into the dashes of a pattern, by the walk the
//! writers of drawings share (docs/design/drafting.md §5): it ends for a path
//! of any length, as a line zoomed in on has.

use eframe::egui::{Pos2, Shape, Stroke};
use kangal_core::export::dashes::Dashes;

/// The dashes of one line of a path, each from where to where, and whether
/// one of them reaches the end of the line.
struct Line {
    dashes: Vec<[Pos2; 2]>,
    /// The first dash begins where the line does.
    from_start: bool,
    to_end: bool,
}

fn lines<'a>(path: &'a [Pos2], pattern: &'a [f64]) -> impl Iterator<Item = Line> + 'a {
    let mut walk = Dashes::new(pattern);
    path.windows(2).map(move |w| {
        let (a, b) = (w[0], w[1]);
        let long = f64::from(a.distance(b));
        let cuts = walk.whole(long);
        let at = |d: f64| a + (b - a) * (d / long) as f32;
        Line {
            from_start: cuts.first().is_some_and(|c| c[0] <= 0.0),
            to_end: cuts.last().is_some_and(|c| c[1] >= long),
            dashes: cuts.into_iter().map(|c| c.map(at)).collect(),
        }
    })
}

/// The dashes of `path` with `pattern` (dash, gap, dash ..., points), each a
/// straight piece.
pub(crate) fn straight(path: &[Pos2], pattern: &[f64]) -> Vec<[Pos2; 2]> {
    lines(path, pattern).flat_map(|l| l.dashes).collect()
}

/// The dashes of `path`; one that goes round a corner is one piece.
pub(crate) fn joined(path: &[Pos2], pattern: &[f64]) -> Vec<Vec<Pos2>> {
    let mut out: Vec<Vec<Pos2>> = Vec::new();
    let mut open = false;
    for line in lines(path, pattern) {
        let goes_on = open && line.from_start;
        for (k, [a, b]) in line.dashes.into_iter().enumerate() {
            match out.last_mut().filter(|_| k == 0 && goes_on) {
                Some(last) => last.push(b),
                None => out.push(vec![a, b]),
            }
        }
        open = line.to_end;
    }
    out
}

/// `path` as dashed lines to paint.
pub(crate) fn shapes(path: &[Pos2], pattern: &[f64], stroke: Stroke) -> Vec<Shape> {
    let pieces = straight(path, pattern).into_iter();
    pieces
        .map(|dash| Shape::line_segment(dash, stroke))
        .collect()
}

#[cfg(test)]
mod tests {
    use super::*;

    const CORNER: [Pos2; 3] = [
        Pos2::new(0.0, 0.0),
        Pos2::new(10.0, 0.0),
        Pos2::new(10.0, 10.0),
    ];

    #[test]
    fn a_dash_round_a_corner_is_one_piece_or_two_straight_ones() {
        // 0-4, 6-12 round the corner, 14-18.
        let pieces = joined(&CORNER, &[4.0, 2.0, 6.0, 2.0]);
        assert_eq!(pieces.len(), 3);
        let round = [(6.0, 0.0), (10.0, 0.0), (10.0, 2.0)].map(|(x, y)| Pos2::new(x, y));
        assert_eq!(pieces[1], round);
        assert_eq!(straight(&CORNER, &[4.0, 2.0, 6.0, 2.0]).len(), 4);
    }

    /// A step along it is lost in the rounding of the screen's numbers.
    #[test]
    fn a_line_zoomed_in_on_ends() {
        let far = [Pos2::new(-1e9, 5.0), Pos2::new(1e9, 5.0)];
        assert!(!joined(&far, &[7.0, 4.0]).is_empty());
        assert!(straight(&[far[0], Pos2::new(f32::INFINITY, 5.0)], &[7.0, 4.0]).is_empty());
    }
}

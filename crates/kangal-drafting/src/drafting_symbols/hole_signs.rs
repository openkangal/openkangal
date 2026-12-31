// SPDX-License-Identifier: AGPL-3.0-or-later
//! The signs of a hole note: the bore of a head, a sink and a depth. They
//! are drawn, since few fonts have them, and written with their characters in
//! texts.

use super::TextBlock;
use glam::DVec2;

/// A sign of a hole note.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum HoleSign {
    /// A wider bore at the top.
    Bore,
    /// A cone at the top.
    Sink,
    /// What follows is a depth.
    Depth,
}

impl HoleSign {
    /// Its character.
    pub fn letter(self) -> char {
        match self {
            HoleSign::Bore => '\u{2334}',
            HoleSign::Sink => '\u{2335}',
            HoleSign::Depth => '\u{21a7}',
        }
    }

    /// It among letters of cap height `h`, standing on the baseline.
    pub fn block(self, h: f64) -> TextBlock {
        let p = |x: f64, y: f64| DVec2::new(x, y) * h;
        let lines = match self {
            HoleSign::Bore => vec![vec![p(0.0, 0.8), p(0.0, 0.0), p(1.1, 0.0), p(1.1, 0.8)]],
            HoleSign::Sink => vec![vec![p(0.0, 0.8), p(0.5, 0.0), p(1.0, 0.8)]],
            HoleSign::Depth => vec![
                vec![p(0.0, 1.0), p(0.7, 1.0)],
                vec![p(0.35, 1.0), p(0.35, 0.0)],
                vec![p(0.1, 0.35), p(0.35, 0.0), p(0.6, 0.35)],
            ],
        };
        TextBlock {
            lines,
            ..TextBlock::default()
        }
    }
}

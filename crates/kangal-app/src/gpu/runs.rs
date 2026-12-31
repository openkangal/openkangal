// SPDX-License-Identifier: AGPL-3.0-or-later
//! Drawing only some stretches of the buffers of the scene. The buffers stay
//! as they are on the card: what is left out costs no upload when it leaves
//! or comes back.

use super::*;
use std::ops::Range;

/// The stretches of each buffer that are drawn, in vertices, one after the
/// other and none empty.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Runs {
    pub faces: Vec<Range<usize>>,
    pub sheets: Vec<Range<usize>>,
    pub clear: Vec<Range<usize>>,
    pub edges: Vec<Range<usize>>,
    pub curves: Vec<Range<usize>>,
    pub points: Vec<Range<usize>>,
}

/// Vertices on the card and what is drawn of them (`None`: all).
#[derive(Clone, Copy)]
pub(super) struct Part<'a, T> {
    of: &'a Cached<T>,
    runs: Option<&'a [Range<usize>]>,
}

impl<T> Cached<T> {
    pub(super) fn all(&self) -> Part<'_, T> {
        Part {
            of: self,
            runs: None,
        }
    }

    pub(super) fn only<'a>(&'a self, runs: Option<&'a Vec<Range<usize>>>) -> Part<'a, T> {
        Part {
            of: self,
            runs: runs.map(Vec::as_slice),
        }
    }
}

impl<'a, T> Part<'a, T> {
    /// Each buffer with the stretches of it that are drawn.
    pub(super) fn buffers(self) -> impl Iterator<Item = (&'a wgpu::Buffer, Vec<Range<u32>>)> + 'a {
        let mut before = 0;
        self.of.buffers.iter().map(move |(buffer, count)| {
            let own = before..before + *count as usize;
            before = own.end;
            (buffer, within(self.runs, own))
        })
    }
}

/// What `runs` have of the vertices `own` of one buffer, counted from its
/// first one.
fn within(runs: Option<&[Range<usize>]>, own: Range<usize>) -> Vec<Range<u32>> {
    let whole = [own.clone()];
    (runs.unwrap_or(&whole).iter())
        .map(|r| r.start.max(own.start)..r.end.min(own.end))
        .filter(|r| r.start < r.end)
        .map(|r| (r.start - own.start) as u32..(r.end - own.start) as u32)
        .collect()
}

#[cfg(test)]
#[allow(clippy::single_range_in_vec_init)]
mod tests {
    use super::*;

    #[test]
    fn stretches_are_cut_where_a_buffer_ends() {
        // One stretch over the end of the first buffer, one in the second.
        let runs = [6..18, 24..30];
        assert_eq!(within(Some(&runs), 0..12), [6..12]);
        assert_eq!(within(Some(&runs), 12..36), [0..6, 12..18]);
        assert_eq!(within(None, 12..36), [0..24]);
        assert!(within(Some(&[]), 0..12).is_empty());
        assert!(within(None, 0..0).is_empty());
    }
}

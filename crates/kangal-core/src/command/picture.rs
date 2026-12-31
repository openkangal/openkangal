// SPDX-License-Identifier: AGPL-3.0-or-later
//! A small picture in a row of a dialog's list (the families of the
//! standard parts, docs/design/standard-parts.md section 5).

/// A square picture; every pixel red, green, blue and how much it covers,
/// row by row from the top.
#[derive(Clone, Debug, Default, PartialEq, Eq)]
pub struct Picture {
    pub side: usize,
    pub rgba: Vec<u8>,
}

impl Picture {
    /// One that shows nothing yet.
    pub fn clear(side: usize) -> Picture {
        Picture {
            side,
            rgba: vec![0; 4 * side * side],
        }
    }

    /// Sets the pixel with number `k`.
    pub fn set(&mut self, k: usize, rgba: [u8; 4]) {
        self.rgba[4 * k..4 * k + 4].copy_from_slice(&rgba);
    }
}

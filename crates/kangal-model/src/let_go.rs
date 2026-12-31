// SPDX-License-Identifier: AGPL-3.0-or-later
//! What was computed is kept for the whole program, not for a document: the
//! results of the last long operations on solids, of the nodes of graphs, of
//! textures. It is bounded in number, but holds on to the solids of documents
//! that are closed, with all that was worked out for their surfaces.
//!
//! Decision: the program that shows documents says when one closed, and the
//! core does not do it by itself. A script that closes a part and opens it again
//! finds its results as before, and nothing computed is ever lost but time.

/// Lets go of the results of operations on solids; with `all`, when no
/// document is open any more, of everything that can be made again. May take
/// long where there is much: on a thread of its own.
pub fn computed(all: bool) {
    kangal_kernel::recent::forget();
    if all {
        crate::artisan::forget();
        crate::implicit::last::forget();
        crate::layup::out_of::forget();
    }
}

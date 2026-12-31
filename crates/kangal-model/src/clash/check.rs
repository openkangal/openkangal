// SPDX-License-Identifier: AGPL-3.0-or-later
//! A whole check of a product (docs/design/clash.md): the pairs sorted by the
//! rules, screws in their threads left out, every conflict with its place in
//! the axes of its first part, so that it can be told from another one later.

use super::rules::{self, Parts, Rule};
use super::run::compute_asked;
use super::{Conflict, Options, Threads};
use crate::build::Shape;
use crate::product::{part_of, ComponentId};

/// What of a product's view a check looks at.
#[derive(Clone, Copy)]
pub struct Seen<'a> {
    pub shapes: &'a [Shape],
    pub threads: &'a Threads,
    pub parts: &'a Parts,
}

impl<'a> Seen<'a> {
    pub fn of(cx: &'a dyn crate::command::ModelCx) -> Seen<'a> {
        let live = cx.constraints();
        Seen {
            shapes: &cx.build().shapes,
            threads: &live.threads,
            parts: &live.parts,
        }
    }
}

/// What a check found.
#[derive(Clone, Debug, Default)]
pub struct Checked {
    pub conflicts: Vec<Conflict>,
    /// The pairs that were looked at.
    pub pairs: Vec<(ComponentId, ComponentId)>,
    /// How many pairs each rule took.
    pub taken: Vec<usize>,
    /// How many pairs are a screw in its thread.
    pub in_threads: usize,
}

/// Checks `pairs` by `rules`. `as_drawn`: a screw in its thread is told as a
/// clash as well.
pub fn check(
    seen: &Seen,
    pairs: &[(ComponentId, ComponentId)],
    rules: &[Rule],
    options: &Options,
    as_drawn: bool,
    name: &(dyn Fn(ComponentId) -> String + Sync),
) -> Checked {
    let (asked, taken) = rules::sort(pairs, rules, seen.parts);
    let none = Threads::new();
    let threads = if as_drawn { &none } else { seen.threads };
    let (mut conflicts, in_threads) = compute_asked(seen.shapes, &asked, options, threads, name);
    for c in &mut conflicts {
        let at = seen.parts.get(&c.a).map(|p| p.at.inverse());
        c.place = c.place.map(|p| at.map_or(p, |at| at.point(p)));
    }
    Checked {
        conflicts,
        pairs: asked.iter().map(|k| (k.a, k.b)).collect(),
        taken,
        in_threads,
    }
}

/// A short text that changes when a part comes, goes, moves or changes its
/// size or its faces: whether a kept check still speaks of what is there.
pub fn state_of(seen: &Seen) -> String {
    // FNV-1a: the same on every machine and in every version.
    let mut hash: u64 = 0xcbf2_9ce4_8422_2325;
    let mut add = |v: u64| {
        for byte in v.to_le_bytes() {
            hash = (hash ^ u64::from(byte)).wrapping_mul(0x0100_0000_01b3);
        }
    };
    for s in seen.shapes {
        let part = part_of(s.feature);
        let path = seen.parts.get(&part).map_or(&[][..], |p| &p.path);
        path.iter().for_each(|c| add(*c));
        add(s.solid.faces.len() as u64);
        if let Some((lo, hi)) = s.mesh.bounds() {
            // To a thousandth: what is only computed again is the same.
            let all = lo.to_array().into_iter().chain(hi.to_array());
            all.for_each(|v| add((v * 1e3).round() as i64 as u64));
        }
    }
    format!("{hash:016x}")
}

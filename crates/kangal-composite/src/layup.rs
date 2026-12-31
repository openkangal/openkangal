// SPDX-License-Identifier: AGPL-3.0-or-later
//! The plies of a part. `S` is what the caller keeps as the shape of a ply: a
//! list of curves in a document, contours on a surface in a calculation.

use crate::error::CompositeError;
use crate::stack::{Layer, Stack};
use serde::{Deserialize, Serialize};

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Ply<S> {
    pub name: String,
    pub layer: Layer,
    /// In the list of rosettes of the part; that of the group when absent.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub rosette: Option<usize>,
    pub shape: S,
}

/// Plies laid at the same height: pieces of one layer.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Sequence<S> {
    pub plies: Vec<Ply<S>>,
}

/// Sequences on one surface with one draping direction, from the surface up.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Group<S> {
    pub name: String,
    #[serde(default)]
    pub rosette: usize,
    pub sequences: Vec<Sequence<S>>,
}

/// A ply by group, sequence and place in the sequence.
pub type PlyId = [usize; 3];

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Layup<S> {
    pub groups: Vec<Group<S>>,
}

impl<S> Default for Layup<S> {
    fn default() -> Self {
        Layup { groups: Vec::new() }
    }
}

const PLY: CompositeError = CompositeError::Reference("ply");
const GROUP: CompositeError = CompositeError::Reference("ply group");
const SEQUENCE: CompositeError = CompositeError::Reference("sequence");

impl<S: Clone> Layup<S> {
    pub fn plies(&self) -> impl Iterator<Item = (PlyId, &Ply<S>)> {
        self.groups.iter().enumerate().flat_map(|(g, group)| {
            group.sequences.iter().enumerate().flat_map(move |(s, q)| {
                let plies = q.plies.iter().enumerate();
                plies.map(move |(p, ply)| ([g, s, p], ply))
            })
        })
    }

    pub fn ply(&self, [g, s, p]: PlyId) -> Result<&Ply<S>, CompositeError> {
        let group = self.groups.get(g).ok_or(GROUP)?;
        let sequence = group.sequences.get(s).ok_or(SEQUENCE)?;
        sequence.plies.get(p).ok_or(PLY)
    }

    pub fn ply_mut(&mut self, [g, s, p]: PlyId) -> Result<&mut Ply<S>, CompositeError> {
        let group = self.groups.get_mut(g).ok_or(GROUP)?;
        let sequence = group.sequences.get_mut(s).ok_or(SEQUENCE)?;
        sequence.plies.get_mut(p).ok_or(PLY)
    }

    /// Moves a sequence so that it stands at `to` afterwards.
    pub fn reorder(&mut self, group: usize, from: usize, to: usize) -> Result<(), CompositeError> {
        let own = &mut self.groups.get_mut(group).ok_or(GROUP)?.sequences;
        if from >= own.len() || to >= own.len() {
            return Err(SEQUENCE);
        }
        let moved = own.remove(from);
        own.insert(to, moved);
        Ok(())
    }

    /// Lays a group again in reverse on top of itself. With `pivot` its last
    /// sequence is the middle and stays single. Later changes of one half do
    /// not reach the other.
    pub fn mirror(&mut self, group: usize, pivot: bool) -> Result<(), CompositeError> {
        let own = &mut self.groups.get_mut(group).ok_or(GROUP)?.sequences;
        let copies: Vec<_> = own.iter().rev().skip(usize::from(pivot)).cloned().collect();
        own.extend(copies);
        self.number_repeated();
        Ok(())
    }

    /// Gives names that occur twice a number behind them.
    fn number_repeated(&mut self) {
        let mut used = std::collections::HashSet::new();
        for group in &mut self.groups {
            for ply in group.sequences.iter_mut().flat_map(|s| &mut s.plies) {
                let base = ply.name.clone();
                let mut n = 2;
                while !used.insert(ply.name.clone()) {
                    ply.name = format!("{base} ({n})");
                    n += 1;
                }
            }
        }
    }

    /// Names the chosen plies after a pattern: `{n}` the number from the tool,
    /// `{angle}` the direction, `{group}` the name of the group.
    pub fn rename(&mut self, chosen: &[PlyId], pattern: &str) -> Result<(), CompositeError> {
        for id in chosen {
            self.ply(*id)?;
        }
        let mut number = 0;
        for (g, group) in self.groups.iter_mut().enumerate() {
            for (s, sequence) in group.sequences.iter_mut().enumerate() {
                for (p, ply) in sequence.plies.iter_mut().enumerate() {
                    number += 1;
                    if chosen.contains(&[g, s, p]) {
                        ply.name = pattern
                            .replace("{n}", &number.to_string())
                            .replace("{angle}", &format!("{}", ply.layer.angle))
                            .replace("{group}", &group.name);
                    }
                }
            }
        }
        self.number_repeated();
        Ok(())
    }

    /// The laminate where `covers` says which plies lie there, with the plies.
    pub fn at(&self, covers: impl Fn(&Ply<S>) -> bool) -> (Stack, Vec<PlyId>) {
        let there = self.plies().filter(|(_, p)| covers(p));
        let (ids, layers) = there.map(|(id, p)| (id, p.layer)).unzip();
        (Stack { layers }, ids)
    }
}

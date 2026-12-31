// SPDX-License-Identifier: AGPL-3.0-or-later
//! Bringing rows and twins to what they want: the first thing Update does,
//! and again after the constraints moved the originals.

use super::places::{of_row, of_twin};
use super::{Followed, ProductFeature, Row, RowCopy, RowId, Twin};
use crate::asm_constraint::State;
use crate::asm_flexible::AsBuilt;
use crate::product::{ComponentId, Placement, Product};
use kangal_kernel::transform::Transform;

/// What [`settle`] did.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Settled {
    /// How each feature stood before.
    pub states: Vec<(RowId, State)>,
    /// Components came or went.
    pub restructured: bool,
    /// The constraints that went with copies taken away, by name.
    pub lost: Vec<String>,
}

impl Settled {
    /// Everything was as it should be.
    pub fn is_still(&self) -> bool {
        let moved = |s: &State| *s == State::NotSatisfied;
        !self.states.iter().any(|(_, s)| moved(s))
    }
}

fn same(a: &Transform, b: &Transform) -> bool {
    a.rot.abs_diff_eq(b.rot, 1e-9) && a.translation.abs_diff_eq(b.translation, 1e-7)
}

/// Puts `c` at `to` in the frame of the top; false when it is there.
fn put(p: &mut Product, c: ComponentId, to: &Transform) -> bool {
    if p.world(c).is_some_and(|now| same(&now, to)) {
        return false;
    }
    p.set_world(c, to)
}

/// Brings the components of all rows and twins of `p` to their places, makes
/// the copies that are missing and takes away those whose place is gone. A
/// feature that cannot tell its places leaves its components where they are.
pub fn settle(p: &mut Product, known: &Followed, built: &AsBuilt) -> Settled {
    let mut out = Settled::default();
    let ids: Vec<RowId> = p.features.iter().map(ProductFeature::id).collect();
    if ids.is_empty() {
        return out;
    }
    let names: Vec<(u64, String)> = (p.constraints.iter())
        .map(|k| (k.id, k.name.clone()))
        .collect();
    let mut states: Vec<(RowId, State)> = ids.iter().map(|id| (*id, State::Satisfied)).collect();
    // One may follow what another makes: again until all stand still.
    for _ in 0..=ids.len() {
        let mut changed = false;
        for (id, state) in &mut states {
            let done = match p.feature_of(*id).cloned() {
                Some(ProductFeature::Row(row)) => settle_row(p, &row, known, built, &mut out),
                Some(ProductFeature::Twin(twin)) => settle_twin(p, &twin, known, built),
                None => Ok(false),
            };
            match done {
                Ok(true) => {
                    changed = true;
                    if *state == State::Satisfied {
                        *state = State::NotSatisfied;
                    }
                }
                Ok(false) => {}
                Err(key) => *state = State::Broken(key),
            }
        }
        if !changed {
            break;
        }
    }
    out.states = states;
    out.lost = (names.into_iter())
        .filter(|(id, _)| p.constraint(*id).is_none())
        .map(|(_, name)| name)
        .collect();
    out
}

fn settle_row(
    p: &mut Product,
    row: &Row,
    known: &Followed,
    built: &AsBuilt,
    out: &mut Settled,
) -> Result<bool, &'static str> {
    let Some(places) = of_row(p, row, known, built)? else {
        return Ok(false);
    };
    let mut changed = false;
    let mut copies: Vec<RowCopy> = Vec::new();
    for (place, worlds) in places {
        if row.left_out.contains(&place) {
            continue;
        }
        let known = row.copies.iter().find(|k| k.place == place);
        let components = match known {
            Some(k) => k.components.clone(),
            None => {
                changed = true;
                out.restructured = true;
                let copy = |c: &ComponentId| p.copy_component(*c, Placement::IDENTITY);
                let made: Option<Vec<ComponentId>> = row.of.iter().map(copy).collect();
                made.ok_or("err_asm_mi_component")?
            }
        };
        for (c, to) in components.iter().zip(&worlds) {
            changed |= put(p, *c, to);
        }
        copies.push(RowCopy { place, components });
    }
    let kept = |c: &ComponentId| copies.iter().any(|k| k.components.contains(c));
    let gone: Vec<ComponentId> = (row.copies.iter())
        .flat_map(|k| k.components.iter().copied())
        .filter(|c| !kept(c))
        .collect();
    if let Some(r) = p.row_mut(row.id) {
        r.copies = copies;
    }
    for c in gone {
        p.remove(c);
        changed = true;
        out.restructured = true;
    }
    Ok(changed)
}

fn settle_twin(
    p: &mut Product,
    twin: &Twin,
    known: &Followed,
    built: &AsBuilt,
) -> Result<bool, &'static str> {
    let to = of_twin(p, twin, known, built)?;
    Ok(to.is_some_and(|to| put(p, twin.image, &to)))
}

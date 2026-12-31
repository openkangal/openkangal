// SPDX-License-Identifier: AGPL-3.0-or-later
//! Other glasses for a lens: each piece tries those next to its own by index
//! and Abbe number; the best single exchange is kept, and again, until
//! nothing is won.

use super::improve::Wish;
use super::rows::{medium, LensRow};
use crate::error::OpticsError;
use crate::glass::{glasses, Medium, LINE_D};

/// Glasses tried for each piece.
const NEAREST: usize = 5;
/// What counts as one step on the map of glasses: index and Abbe number.
const STEP: [f64; 2] = [0.05, 5.0];
/// Steps down for a first look at an exchange, and for the one kept.
const LOOK: usize = 5;
const KEEP: usize = 30;
const ROUNDS: usize = 20;
/// A round has to win this part at least.
const WORTH: f64 = 0.01;

/// Glass for lenses, not crystals, liquids and plastics: these are chosen for
/// other reasons than their place on the map.
fn is_glass(name: &str) -> bool {
    name.starts_with("N-") || ["F2", "SF10"].contains(&name)
}

fn place(m: &Medium) -> Option<[f64; 2]> {
    Some([m.index(LINE_D).ok()?, m.abbe().ok()?])
}

/// The glasses next to `name` on the map, the nearest first.
pub(super) fn next_to(name: &str) -> Vec<&'static str> {
    let Some(own) = medium(name).ok().as_ref().and_then(place) else {
        return Vec::new();
    };
    let mut all: Vec<(f64, &'static str)> = glasses()
        .iter()
        .filter(|g| is_glass(g.name) && g.name != name.trim())
        .filter_map(|g| {
            let [n, v] = place(&g.into())?;
            let far = ((n - own[0]) / STEP[0]).hypot((v - own[1]) / STEP[1]);
            Some((far, g.name))
        })
        .collect();
    all.sort_by(|a, b| a.0.total_cmp(&b.0));
    all.into_iter()
        .take(NEAREST)
        .map(|(_, name)| name)
        .collect()
}

/// `row` with `glass` in the piece behind surface `i`; the faces towards air
/// keep their power.
fn put(row: &LensRow, i: usize, glass: &str) -> Option<LensRow> {
    let index = |name: &str| medium(name).ok()?.index(LINE_D).ok();
    let by = (index(glass)? - 1.0) / (index(&row.rows[i].glass)? - 1.0);
    let mut out = row.clone();
    out.rows[i].glass = glass.to_owned();
    if i == 0 || !row.rows[i - 1].has_glass() {
        out.rows[i].radius *= by;
    }
    if let Some(back) = out.rows.get_mut(i + 1).filter(|r| !r.has_glass()) {
        back.radius *= by;
    }
    Some(out)
}

impl Wish {
    /// `row`, whose spots have the mean radius `now`, with the glasses that
    /// make them smaller, and their radius then.
    pub(super) fn exchanged(
        &self,
        row: LensRow,
        now: f64,
        told: &mut dyn FnMut(f64),
        stopped: &dyn Fn() -> bool,
    ) -> Result<(LensRow, f64), OpticsError> {
        let mut best = (now, row);
        for _ in 0..ROUNDS {
            let mut found: Option<(f64, LensRow)> = None;
            for i in 0..best.1.rows.len() {
                if !best.1.rows[i].has_glass() {
                    continue;
                }
                for glass in next_to(&best.1.rows[i].glass) {
                    if stopped() {
                        return Err(OpticsError::Stopped);
                    }
                    // Two pieces of one glass that touch are one piece.
                    let beside = [i.checked_sub(1), Some(i + 1)];
                    let mut beside = beside.into_iter().flatten();
                    if beside.any(|k| best.1.rows.get(k).is_some_and(|r| r.glass.trim() == glass)) {
                        continue;
                    }
                    let Some(tried) = put(&best.1, i, glass) else {
                        continue;
                    };
                    // Some cannot have the focal length, or let no light through.
                    let Ok(own) = self.descend(&tried, LOOK, stopped) else {
                        continue;
                    };
                    if found.as_ref().is_none_or(|f| own.0 < f.0) {
                        found = Some(own);
                    }
                }
            }
            let Some(found) = found else { break };
            let made = self.descend(&found.1, KEEP, stopped)?;
            let before = best.0;
            if made.0 < before {
                best = made;
                told(best.0);
            }
            if best.0 > (1.0 - WORTH) * before {
                break;
            }
        }
        Ok((best.1, best.0))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn neighbours_on_the_map_of_glasses_come_first() {
        let near = next_to("N-SF5");
        assert_eq!(near.len(), NEAREST);
        assert!(!near.contains(&"N-SF5") && !near.contains(&"Sapphire"));
        // F2, N-F2 and N-SF5 are flints side by side; N-BK7 is a crown.
        assert!(
            near[..2].iter().all(|g| ["F2", "N-F2", "SF10"].contains(g)),
            "{near:?}"
        );
        assert!(next_to("no glass").is_empty());
    }

    #[test]
    fn a_face_keeps_its_power_with_another_glass() {
        let row = LensRow::single();
        let new = put(&row, 0, "N-SF11").unwrap();
        let power = |r: &LensRow, i: usize| {
            let n = medium(&r.rows[0].glass).unwrap().index(LINE_D).unwrap();
            (n - 1.0) / r.rows[i].radius
        };
        for i in 0..2 {
            assert!((power(&new, i) / power(&row, i) - 1.0).abs() < 1e-12);
        }
    }
}

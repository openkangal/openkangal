// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bodies that should hold what flies in an impact: a liner and the
//! casing around it, a guard and its frame (docs/design/impact-cases.md,
//! "Shields").

use crate::analysis::ItemId;
use serde::{Deserialize, Serialize};

/// A few bodies, in the order they were named. Kinds of study are copied
/// freely, so it has a fixed size.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(try_from = "Vec<ItemId>", into = "Vec<ItemId>")]
pub struct Shields([Option<ItemId>; Shields::MOST]);

impl Shields {
    pub const MOST: usize = 8;
    pub const NONE: Shields = Shields([None; Shields::MOST]);

    pub fn ids(&self) -> impl Iterator<Item = ItemId> + '_ {
        self.0.iter().flatten().copied()
    }

    pub fn is_empty(&self) -> bool {
        self.ids().next().is_none()
    }

    pub fn contains(&self, id: ItemId) -> bool {
        self.ids().any(|own| own == id)
    }

    /// Takes `id` in, or out when it was in. False when there is no room.
    pub fn turn(&mut self, id: ItemId) -> bool {
        let mut own: Vec<ItemId> = self.ids().collect();
        match own.iter().position(|o| *o == id) {
            Some(at) => {
                own.remove(at);
            }
            None => own.push(id),
        }
        match Shields::try_from(own) {
            Ok(next) => {
                *self = next;
                true
            }
            Err(_) => false,
        }
    }
}

impl TryFrom<Vec<ItemId>> for Shields {
    type Error = String;

    fn try_from(ids: Vec<ItemId>) -> Result<Shields, String> {
        if ids.len() > Shields::MOST {
            return Err(format!("at most {} shields", Shields::MOST));
        }
        let mut out = Shields::NONE;
        for (own, id) in out.0.iter_mut().zip(ids) {
            *own = Some(id);
        }
        Ok(out)
    }
}

impl From<Shields> for Vec<ItemId> {
    fn from(shields: Shields) -> Vec<ItemId> {
        shields.ids().collect()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn bodies_go_in_and_out_and_no_more_than_fit() {
        let mut own = Shields::NONE;
        assert!(own.is_empty());
        for id in 1..=8 {
            assert!(own.turn(id));
        }
        assert!(!own.turn(9) && !own.contains(9));
        assert!(own.turn(3) && !own.contains(3));
        assert_eq!(own.ids().collect::<Vec<_>>(), [1, 2, 4, 5, 6, 7, 8]);
        let text = serde_json::to_string(&own).unwrap();
        assert_eq!(text, "[1,2,4,5,6,7,8]");
        assert_eq!(serde_json::from_str::<Shields>(&text).unwrap(), own);
        assert!(serde_json::from_str::<Shields>("[1,2,3,4,5,6,7,8,9]").is_err());
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Elements a part offers to others by a name (docs/design/in-context.md,
//! "Offered elements"): a link that took one finds it again by that name, also
//! in another part put in the place of this one.

use crate::doc::FeatureId;
use crate::naming::SubName;
use serde::{Deserialize, Serialize};

/// An element with a name for others.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Offer {
    /// Never used again in this part: a new name keeps it.
    pub id: u32,
    /// No two of a part have the same.
    pub name: String,
    pub feature: FeatureId,
    /// The face, edge or vertex; `None`: the feature itself.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub element: Option<SubName>,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub note: String,
}

/// What a part offers.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Offers {
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub list: Vec<Offer>,
    /// Others may take nothing else.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub only: bool,
    /// The id of the next one.
    #[serde(default)]
    pub next: u32,
}

/// Which offer a link took.
#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct OfferRef {
    pub id: u32,
    pub name: String,
}

impl Offers {
    pub fn is_empty(&self) -> bool {
        *self == Offers::default()
    }

    /// Adds one; false when the name is empty or taken.
    pub fn add(&mut self, name: &str, feature: FeatureId, element: Option<SubName>) -> bool {
        let name = name.trim();
        if name.is_empty() || self.list.iter().any(|o| o.name == name) {
            return false;
        }
        self.list.push(Offer {
            id: self.next,
            name: name.to_owned(),
            feature,
            element,
            note: String::new(),
        });
        self.next += 1;
        true
    }

    /// The offer of an element, if it is offered.
    pub fn of(&self, feature: FeatureId, element: Option<&SubName>) -> Option<&Offer> {
        let same = |o: &&Offer| o.feature == feature && o.element.as_ref() == element;
        self.list.iter().find(same)
    }

    /// The one a link took. `same_part`: in the very part it was taken from,
    /// where a new name keeps the number; in another part put in its place only
    /// the name counts. A copy of a file keeps its numbers too: where another
    /// offer has the name now, the name counts.
    pub fn find(&self, taken: &OfferRef, same_part: bool) -> Option<&Offer> {
        let named = self.list.iter().find(|o| o.name == taken.name);
        let numbered = || self.list.iter().find(|o| o.id == taken.id);
        named.or_else(|| numbered().filter(|_| same_part))
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_name_is_found_in_another_part_and_a_number_in_the_same() {
        let mut offers = Offers::default();
        assert!(offers.add("Seat", FeatureId(3), None));
        assert!(offers.add("Axis", FeatureId(4), None));
        assert!(!offers.add(" Axis ", FeatureId(5), None));
        let axis = OfferRef {
            id: 1,
            name: "Axis".into(),
        };
        assert_eq!(offers.find(&axis, false).unwrap().feature, FeatureId(4));
        // Renamed: the same part still knows it by its number.
        offers.list[1].name = "Shaft axis".into();
        assert_eq!(offers.find(&axis, true).unwrap().feature, FeatureId(4));
        assert_eq!(offers.find(&axis, false), None);
        // Another took the name.
        offers.list[0].name = "Axis".into();
        assert_eq!(offers.find(&axis, true).unwrap().feature, FeatureId(3));
    }
}

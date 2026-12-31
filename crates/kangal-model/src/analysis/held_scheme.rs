// SPDX-License-Identifier: AGPL-3.0-or-later
//! The reaction scheme a flame burns by, as the text of its file, so that the study stays
//! whole where the file is not (docs/design/reaction-schemes.md).

use super::Study;
use serde::{Deserialize, Serialize};

/// Bytes of both texts together.
const LONGEST: usize = 8 << 20;

#[derive(Clone, Debug, PartialEq, Eq, Serialize, Deserialize)]
pub struct HeldScheme {
    /// What it is called, such as the name of its file.
    pub name: String,
    pub text: String,
    /// The text of a second file with the heats of its gases; empty: it has them itself.
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub heats: String,
}

impl HeldScheme {
    pub fn is_usable(&self) -> bool {
        !self.text.is_empty() && self.text.len() + self.heats.len() <= LONGEST
    }
}

impl Study {
    /// Is it set to burn by a scheme of its own?
    pub fn burns_by_scheme(&self) -> bool {
        self.kind.asks_scheme()
    }

    /// The scheme as the stamps write it; empty when it does not count.
    pub fn scheme_print(&self) -> String {
        let own = self.scheme.as_ref().filter(|_| self.burns_by_scheme());
        own.map_or_else(String::new, |s| format!("scheme {}\n{}", s.text, s.heats))
    }
}

impl super::StudyKind {
    /// A flame that burns by one, or a cylinder whose gas may ignite by it: does it ask for a
    /// reaction scheme with its settings as they are?
    pub fn asks_scheme(self) -> bool {
        self.form().is_some_and(|f| {
            (f.of.id == super::FLAME.id && super::forms::by_scheme(&f.settings))
                || (f.of.id == super::CYLINDER.id && super::forms::ignites_by_scheme(&f.settings))
        })
    }
}

#[cfg(test)]
mod tests {
    use super::super::{Analysis, Filled, StudyKind, FLAME};
    use super::*;

    #[test]
    fn a_scheme_counts_only_where_it_is_asked_for() {
        let mut a = Analysis::with_static_case();
        let mesh = a.studies[0].mesh;
        let usual = Filled::usual(&FLAME);
        let id = a.add_study(StudyKind::Form(usual), mesh, None);
        let study = a.study_mut(id).unwrap();
        study.scheme = Some(HeldScheme {
            name: "small.dat".to_owned(),
            text: "ELEMENTS H END".to_owned(),
            heats: String::new(),
        });
        assert_eq!(study.scheme_print(), "");
        let by = usual.with("scheme", 1.0).unwrap();
        study.kind = StudyKind::Form(by);
        assert!(study.scheme_print().contains("ELEMENTS"));
        // Kerosene is no gas of such a file.
        study.kind = StudyKind::Form(by.with("fuel", 3.0).unwrap());
        assert_eq!(study.scheme_print(), "");
        assert!(!HeldScheme {
            name: String::new(),
            text: String::new(),
            heats: String::new()
        }
        .is_usable());
    }
}

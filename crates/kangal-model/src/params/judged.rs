// SPDX-License-Identifier: AGPL-3.0-or-later
//! What became of the checks of a document (docs/design/check-list.md): each
//! with its state, the values its condition reads now, and its place.

use super::expr::FormulaError;
use super::value::Held;
use super::{condition, CheckKind, ParamKind, ParamRef};
use crate::doc::{Document, FeatureId};

/// A check that has been asked.
#[derive(Clone, Debug, PartialEq)]
pub struct Judged {
    /// The permanent id and the name of the document it stands in.
    pub document: String,
    pub part: String,
    pub name: String,
    pub kind: CheckKind,
    /// As shown, with names.
    pub condition: String,
    /// What the person wants said when it does not hold.
    pub message: String,
    /// Whether it holds, or why it cannot be asked. One that cannot be asked
    /// never counts as held.
    pub state: Result<bool, FormulaError>,
    /// The values the condition reads, by name.
    pub values: Vec<(String, ParamKind, Held)>,
    /// The features whose numbers it reads; for a parameter of the person's own,
    /// the features that follow it.
    pub place: Vec<FeatureId>,
}

impl Judged {
    pub fn holds(&self) -> bool {
        self.state == Ok(true)
    }

    pub fn is_broken(&self) -> bool {
        self.state == Ok(false)
    }
}

impl Document {
    /// Every active check, asked now.
    pub fn judged_checks(&self) -> Vec<Judged> {
        let results = self.check_results().into_iter();
        let judged = results.filter_map(|(id, state)| {
            let check = self.state.parameters.checks.iter().find(|c| c.id == id)?;
            let read = condition::parse(&check.condition, &|_| None);
            let refs = read.map(|c| c.refs()).unwrap_or_default();
            let value = |r: &ParamRef| {
                let (held, kind) = self.param_held(r)?;
                Some((self.param_label(r), kind, held))
            };
            Some(Judged {
                document: self.meta.id.clone(),
                part: self.state.name.clone(),
                name: check.name.clone(),
                kind: check.kind,
                condition: self.knowledge_text(id),
                message: check.message.clone(),
                state,
                values: refs.iter().filter_map(value).collect(),
                place: self.place_of(&refs),
            })
        });
        judged.collect()
    }

    /// The features `refs` are numbers of, each once.
    fn place_of(&self, refs: &[ParamRef]) -> Vec<FeatureId> {
        let mut out = Vec::new();
        let mut add = |r: &ParamRef| {
            if let ParamRef::Feature { feature, .. } = r {
                if self.feature(*feature).is_some() && !out.contains(feature) {
                    out.push(*feature);
                }
            }
        };
        for r in refs {
            match r {
                ParamRef::Feature { .. } => add(r),
                ParamRef::User(_) => {
                    let after = self.dependent_params(r, true);
                    after.iter().for_each(|(p, _)| add(p));
                }
            }
        }
        out
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    /// Three checks over two values, the second one broken.
    fn three() -> Document {
        let mut doc = Document::default();
        for (name, value) in [("Wall", 2.0), ("Width", 40.0)] {
            doc.add_user_param(ParamKind::Length, Some(name), value)
                .unwrap();
        }
        for text in ["Width <= 50mm", "Wall >= 3mm", "Width > Wall"] {
            doc.set_check(None, CheckKind::Warning, text, "").unwrap();
        }
        doc
    }

    #[test]
    fn one_of_three_checks_is_broken_and_says_its_value() {
        let all = three().judged_checks();
        assert_eq!(all.len(), 3);
        let broken: Vec<_> = all.iter().filter(|j| !j.holds()).collect();
        assert_eq!(broken.len(), 1);
        assert_eq!(broken[0].name, "Check.2");
        assert_eq!(broken[0].values.len(), 1);
        assert_eq!(broken[0].values[0].0, "Wall");
        assert_eq!(broken[0].values[0].2.number(), 2.0);
    }

    #[test]
    fn a_check_over_a_value_that_is_gone_does_not_hold() {
        let mut doc = three();
        doc.state.parameters.user.retain(|p| p.name != "Width");
        let all = doc.judged_checks();
        assert!(all[0].state.is_err() && !all[0].holds() && !all[0].is_broken());
        assert!(all[1].is_broken());
        assert!(all[2].state.is_err());
    }
}

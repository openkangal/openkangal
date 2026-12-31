// SPDX-License-Identifier: AGPL-3.0-or-later
//! What an inserted template remembers of where it came from, and whether
//! there is a newer one (docs/design/feature-templates.md, section 7).

use super::TemplateSource;
use crate::body::Failure;
use crate::doc::{Document, FeatureId, FeatureKind, Reference};
use crate::links::Swap;
use crate::params::{fields, ParamKind, ParamRef};
use serde::{Deserialize, Serialize};

/// One place a template was inserted at.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct Origin {
    /// The id of the template.
    pub template: String,
    pub name: String,
    pub version: u32,
    pub mark: String,
    /// The mark without the usual values.
    pub frame: String,
    /// What was picked for each input.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub inputs: Vec<OriginInput>,
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub values: Vec<OriginValue>,
    pub features: Vec<OriginFeature>,
}

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OriginInput {
    pub name: String,
    pub element: Reference,
}

/// A value of the template and the number it drives here.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OriginValue {
    pub name: String,
    pub param: ParamRef,
}

/// A feature made from the template, by place in its order.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct OriginFeature {
    pub id: FeatureId,
    /// The feature of the template it was made from.
    pub was: FeatureId,
    /// Its settings when it was made: what tells whether the person or the
    /// template changed one since.
    pub as_inserted: FeatureKind,
}

/// How an inserted template stands to the one at hand.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Standing {
    UpToDate,
    /// A newer version; `values`: only usual values differ.
    Newer {
        values: bool,
    },
    /// Another content but no higher version: two people changed it.
    Differs,
    /// The template is not at hand.
    Missing,
}

impl Standing {
    /// The word for it.
    pub fn key(self) -> &'static str {
        match self {
            Standing::UpToDate => "tpl_up_to_date",
            Standing::Newer { values: false } => "tpl_newer",
            Standing::Newer { values: true } => "tpl_newer_values",
            Standing::Differs => "tpl_differs",
            Standing::Missing => "tpl_missing",
        }
    }

    /// Is there something to take over?
    pub fn offers(self) -> bool {
        matches!(self, Standing::Newer { .. } | Standing::Differs)
    }
}

impl Origin {
    /// The template of this id among `sources`, the highest version of it.
    pub fn source<'a>(&self, sources: &'a [TemplateSource]) -> Option<&'a TemplateSource> {
        if self.template.is_empty() {
            return None;
        }
        let same = sources.iter().filter(|s| s.template.id == self.template);
        // The first of equal ones: open parts come before the folder.
        same.rev().max_by_key(|s| s.head().version)
    }

    pub fn standing(&self, sources: &[TemplateSource]) -> Standing {
        let Some(source) = self.source(sources) else {
            return Standing::Missing;
        };
        let head = source.head();
        if head.mark == self.mark {
            Standing::UpToDate
        } else if head.version > self.version {
            Standing::Newer {
                values: head.frame == self.frame,
            }
        } else {
            Standing::Differs
        }
    }
}

/// A value of a closed block as it is now.
#[derive(Clone, Debug, PartialEq)]
pub struct BlockValue {
    pub name: String,
    pub param: ParamRef,
    pub kind: ParamKind,
    pub now: f64,
}

impl Document {
    /// The values of group `id` its template asks for, as they are here. With
    /// several places the number of the place stands before the name.
    pub fn block_values(&self, id: u32) -> Vec<BlockValue> {
        let Some(group) = self.state.organisation.group(id) else {
            return Vec::new();
        };
        let many = group.origins.len() > 1;
        let mut out = Vec::new();
        for (at, origin) in group.origins.iter().enumerate() {
            for value in &origin.values {
                let ParamRef::Feature { feature, path } = &value.param else {
                    continue;
                };
                let here = self.feature(*feature);
                let Some((kind, now)) = here.and_then(|f| fields::get(&f.kind, path)) else {
                    continue;
                };
                out.push(BlockValue {
                    name: match many {
                        true => format!("{}: {}", at + 1, value.name),
                        false => value.name.clone(),
                    },
                    param: value.param.clone(),
                    kind,
                    now,
                });
            }
        }
        out
    }
}

impl Document {
    /// Puts other elements under place `at` of group `id`: `changes` gives the
    /// number of an input and what it is to stand on. Refused when an element
    /// does not fit every place it goes to.
    pub fn block_stands_on(
        &mut self,
        id: u32,
        at: usize,
        changes: &[(usize, Reference)],
    ) -> Result<(), Failure> {
        let group = self.state.organisation.groups.iter_mut();
        let origin = group
            .filter(|g| g.id == id)
            .find_map(|g| g.origins.get_mut(at));
        let origin = origin.ok_or("err_block_none")?;
        let mut pairs = Vec::new();
        for (n, new) in changes {
            if let Some(input) = origin.inputs.get_mut(*n) {
                pairs.push((input.element.clone(), new.clone()));
                input.element = new.clone();
            }
        }
        let mut misfit = false;
        let mut swap = |kind: &mut FeatureKind| {
            let mut same = |id: FeatureId| id;
            let mut swap = Swap::new(&pairs, &mut same);
            kind.visit_links(&mut swap);
            misfit |= !swap.misfits.is_empty();
        };
        let mut ids = Vec::new();
        for feature in &mut origin.features {
            // What was picked is no change of the person's to a setting.
            swap(&mut feature.as_inserted);
            ids.push(feature.id);
        }
        for id in ids {
            if let Some(feature) = self.feature_mut(id) {
                swap(&mut feature.kind);
            }
        }
        // It is read in the order of the tree: nothing below can be used.
        let first = |doc: &Document, id| doc.state.features.iter().position(|f| f.id == id);
        let reads = |new: &Reference, user: FeatureId| {
            (new.features().iter()).all(|&f| first(self, f) < first(self, user))
        };
        let group = self.state.organisation.group(id);
        let members = group.and_then(|g| g.origins.get(at));
        let below = members.is_some_and(|origin| {
            let users = origin.features.iter().map(|f| f.id);
            let mut users = users.filter(|&f| self.feature(f).is_some());
            users.any(|user| {
                let own = self.feature(user).map(|f| f.kind.depends_on());
                let own = own.unwrap_or_default();
                changes.iter().any(|(_, new)| {
                    new.features().iter().any(|f| own.contains(f)) && !reads(new, user)
                })
            })
        });
        if misfit {
            return Err("err_template_misfit".into());
        }
        if below {
            return Err("err_block_below".into());
        }
        Ok(())
    }
}

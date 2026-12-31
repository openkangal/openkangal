// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a part remembers of a plugin that made features in it
//! (docs/design/plugin-results.md): which plugin and version, what its dialog
//! was given, and which features came of it. The features are ordinary ones and
//! need no plugin; this only lets its dialog open on them again.

mod again;
mod by_hand;
mod change;
#[cfg(test)]
mod tests;

pub use change::{Placed, ResultChange};

use crate::command::SelItem;
use crate::doc::{Document, FeatureId};
use crate::graphics::Graphics;
use crate::naming::SubName;
use crate::params::ParamId;
use crate::reference::FrameRef;
use crate::sketch::ElementId;
use serde::{Deserialize, Serialize};
use serde_json::{Map, Value};

/// One use of a plugin's command.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct PluginResult {
    /// The id of the plugin and its name, for people without it.
    pub plugin: String,
    pub plugin_name: String,
    pub version: String,
    /// The command within the plugin, and its name.
    pub command: String,
    pub command_name: String,
    /// The rows of the dialog that hold something.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub rows: Vec<RowValue>,
    /// The features it made that were there when it ended, in the order it
    /// made them. One deleted since stays in the list.
    pub made: Vec<MadeFeature>,
    /// The parameters and formulas it made.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub parameters: Vec<MadeParameter>,
    #[serde(flatten, default, skip_serializing_if = "Map::is_empty")]
    pub extra: Map<String, Value>,
}

/// What a row of the dialog held; one of `value`, `pick` and `picks`.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct RowValue {
    pub row: String,
    /// A number (mm, degrees), a text (also the text of a file) or whether a
    /// box is ticked.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub value: Option<Value>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub pick: Option<Picked>,
    /// What a row that takes several held.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub picks: Vec<Picked>,
    /// The name of the file `value` is the text of.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub file: Option<String>,
}

/// A pick by lasting names.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub enum Picked {
    Feature(FeatureId),
    Sub {
        feature: FeatureId,
        name: SubName,
    },
    Element {
        sketch: FeatureId,
        element: ElementId,
    },
    Frame(FrameRef),
}

impl Picked {
    pub fn of(item: &SelItem) -> Option<Picked> {
        Some(match item {
            SelItem::Feature(f) => Picked::Feature(*f),
            SelItem::Sub { feature, name } => Picked::Sub {
                feature: *feature,
                name: name.clone(),
            },
            SelItem::Element { sketch, id } => Picked::Element {
                sketch: *sketch,
                element: *id,
            },
            SelItem::Frame(frame) => Picked::Frame(*frame),
            _ => return None,
        })
    }

    pub fn item(&self) -> SelItem {
        match self {
            Picked::Feature(f) => SelItem::Feature(*f),
            Picked::Sub { feature, name } => SelItem::Sub {
                feature: *feature,
                name: name.clone(),
            },
            Picked::Element { sketch, element } => SelItem::Element {
                sketch: *sketch,
                id: *element,
            },
            Picked::Frame(frame) => SelItem::Frame(*frame),
        }
    }
}

/// A feature a plugin made.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MadeFeature {
    pub feature: FeatureId,
    /// Its kind, as the file names it (`Pad`).
    pub kind: String,
    /// The name it had when the plugin ended: another one now is the user's.
    pub name: String,
    /// The look it had then.
    #[serde(default, skip_serializing_if = "Graphics::is_empty")]
    pub look: Graphics,
    /// A sum of what it was then (`by_hand.rs`).
    #[serde(default)]
    pub state: String,
}

/// A user parameter or a formula a plugin made.
#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct MadeParameter {
    pub id: ParamId,
    /// The name it had when the plugin ended.
    pub name: String,
    #[serde(default)]
    pub state: String,
}

impl MadeParameter {
    fn new(id: ParamId, name: &str) -> MadeParameter {
        MadeParameter {
            id,
            name: name.to_owned(),
            state: String::new(),
        }
    }
}

impl PluginResult {
    pub fn holds_parameter(&self, id: ParamId) -> bool {
        self.parameters.iter().any(|m| m.id == id)
    }

    pub fn holds(&self, id: FeatureId) -> bool {
        self.made.iter().any(|m| m.feature == id)
    }
}

impl Document {
    /// The result of a plugin that feature `id` is of.
    pub fn plugin_result(&self, id: FeatureId) -> Option<&PluginResult> {
        self.state.plugin_results.iter().find(|r| r.holds(id))
    }

    /// Keeps `result`, whose features and parameters are those from
    /// `feature` and `parameter` on. False, and nothing kept, when there is
    /// no such feature.
    pub fn remember_result(&mut self, mut result: PluginResult, from: FromIds) -> bool {
        let mut made: Vec<MadeFeature> = (self.state.features.iter())
            .filter(|f| f.id.0 >= from.feature)
            .map(|f| MadeFeature {
                feature: f.id,
                kind: f.kind.tag().to_owned(),
                name: f.name.clone(),
                look: self.state.graphics.of(f.id),
                state: String::new(),
            })
            .collect();
        made.sort_by_key(|m| m.feature);
        if made.is_empty() {
            return false;
        }
        result.made = made;
        let table = &self.state.parameters;
        let user = table.user.iter().map(|p| (p.id, &p.name));
        let relations = table.relations.iter().map(|r| (r.id, &r.name));
        let all = user.chain(relations);
        result.parameters = all
            .filter(|(id, _)| id.0 >= from.parameter)
            .map(|(id, name)| MadeParameter::new(id, name))
            .collect();
        self.note_states(&mut result);
        self.state.plugin_results.push(result);
        true
    }

    /// The features of the result that `id` is of are the user's own from
    /// now on.
    pub fn forget_result(&mut self, id: FeatureId) -> bool {
        let results = &mut self.state.plugin_results;
        let before = results.len();
        results.retain(|r| !r.holds(id));
        results.len() != before
    }

    /// Results nothing is left of are forgotten (after features were
    /// deleted).
    pub(crate) fn drop_empty_results(&mut self) {
        if self.state.plugin_results.is_empty() {
            return;
        }
        let features = &self.state.features;
        let there = |id: FeatureId| features.iter().any(|f| f.id == id);
        let results = &mut self.state.plugin_results;
        results.retain(|r| r.made.iter().any(|m| there(m.feature)));
    }
}

/// The first ids a run gave out: all from them on are of it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct FromIds {
    pub feature: u64,
    pub parameter: u64,
}

impl FromIds {
    /// What a run that begins now will give out.
    pub fn now(doc: &Document) -> FromIds {
        FromIds {
            feature: doc.state.next_id,
            parameter: doc.state.parameters.next_id.max(1),
        }
    }
}

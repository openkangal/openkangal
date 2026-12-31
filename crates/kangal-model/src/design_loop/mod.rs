// SPDX-License-Identifier: AGPL-3.0-or-later
//! The document of a design graph (docs/design/design-loop.md): the graph
//! of `kangal-loop`, its rounds, and the analyses it works with, named by
//! links. Parts, products and analyses know nothing of it.

mod edit;
mod file;
mod names;

pub use edit::{LoopEdit, Names};
pub use file::{read, to_json_at};
pub use kangal_loop as engine;
pub use names::{DimensionRef, StudyRef, NUMBER, OF, RESULT, STUDY, STUDY_BLOCK, VALUE};

use crate::product::Link;
use kangal_loop::{DesignGraph, History};
use serde::{Deserialize, Serialize};

/// The file format's name (the `format` member).
pub const FORMAT_NAME: &str = crate::name::ending::GRAPH;
/// The file extension, without the dot.
pub const EXTENSION: &str = crate::name::ending::GRAPH;
/// The media type of a design graph's file.
pub const MEDIA_TYPE: &str = crate::name::media_type!("graph");
/// The uniform type identifier (Apple).
pub const UTI: &str = crate::name::type_identifier!("graph");
/// The name of the file type in dialogs.
pub const FILE_TYPE_NAME: &str = concat!(crate::name::shown!(), " design graph");
/// Version of the `.kgraph` format written by this build.
pub const FORMAT_VERSION: u32 = 1;

/// What the document holds.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct DesignLoop {
    /// The analyses its blocks read, and through them the designs.
    #[serde(default, skip_serializing_if = "Vec::is_empty")]
    pub documents: Vec<Link>,
    pub graph: DesignGraph,
    #[serde(default)]
    pub history: History,
    #[serde(default)]
    pub same: Same,
}

/// The designs of one series differ in the values of the variables alone.
/// A design given to the model is one of them, so the rounds still hold
/// after Apply: each design computed leaves the stamp of its documents.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Same {
    pub stamp: u64,
    pub sources: Vec<u64>,
}

impl Same {
    /// The stamp of the series `source` belongs to: the known one, or
    /// `source` itself, which then begins another.
    pub fn stamp_of(&self, source: u64) -> u64 {
        match self.sources.contains(&source) {
            true => self.stamp,
            false => source,
        }
    }

    /// Begins with the documents as they are, unless they are one of the
    /// designs known.
    pub fn begin(&mut self, source: u64) {
        if !self.sources.contains(&source) {
            *self = Same {
                stamp: source,
                sources: vec![source],
            };
        }
    }

    pub fn add(&mut self, source: u64) {
        if !self.sources.contains(&source) {
            self.sources.push(source);
        }
    }
}

#[cfg(test)]
mod tests;

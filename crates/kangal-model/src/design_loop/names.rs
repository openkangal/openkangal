// SPDX-License-Identifier: AGPL-3.0-or-later
//! What blocks keep of the documents they name: permanent ids, so that a
//! rename breaks nothing.

use crate::analysis::ItemId;
use crate::artisan::parameter_in;
use crate::params::{expr, ParamRef};
use std::fmt;

/// The block that asks for a number of a study.
pub const RESULT: &str = "design.study_result@1";
/// The blocks that compute a study begin so, whatever its kind; which one
/// stands in their setting [`STUDY`] too.
pub const STUDY_BLOCK: &str = "study.";
/// Its settings: the study, and which number of it.
pub const STUDY: &str = "study";
pub const NUMBER: &str = "number";

/// The block that asks for a value of a part or product: a cost, or what a
/// formula gives; and its setting.
pub const VALUE: &str = "design.part_value@1";
pub const OF: &str = "of";

/// Between the document and what is in it.
const IN: char = '|';

/// A dimension of a document: `<document>|{f:12:FirstLimit\Length}`.
#[derive(Clone, Debug, PartialEq)]
pub struct DimensionRef {
    pub document: String,
    pub parameter: ParamRef,
}

impl DimensionRef {
    pub fn parse(text: &str) -> Option<DimensionRef> {
        let (document, parameter) = text.split_once(IN)?;
        Some(DimensionRef {
            document: document.to_owned(),
            parameter: parameter_in(parameter)?,
        })
    }
}

impl fmt::Display for DimensionRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(
            f,
            "{}{IN}{}",
            self.document,
            expr::stored_ref(&self.parameter)
        )
    }
}

/// A study of an analysis: `<document>|3`.
#[derive(Clone, Debug, PartialEq, Eq, PartialOrd, Ord)]
pub struct StudyRef {
    pub document: String,
    pub study: ItemId,
}

impl StudyRef {
    pub fn parse(text: &str) -> Option<StudyRef> {
        let (document, study) = text.split_once(IN)?;
        Some(StudyRef {
            document: document.to_owned(),
            study: study.parse().ok()?,
        })
    }
}

impl fmt::Display for StudyRef {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        write!(f, "{}{IN}{}", self.document, self.study)
    }
}

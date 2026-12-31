// SPDX-License-Identifier: AGPL-3.0-or-later
//! Exchange files, all of them as bytes or text in memory so that they work
//! in the browser too. See docs/design/field-exchange.md.
//!
//! * [`write_vtu`], [`read_vtu`]: mesh and fields in the open VTK XML
//!   unstructured grid format.
//! * [`write_series`], [`write_collection`], [`read_collection`]: one such
//!   file per step and the list of them.
//! * [`write_mesh_text`], [`read_mesh_text`]: a mesh with its sets as text.

use std::fmt;

use crate::{ElementType, FieldKind, FieldLocation, MeshFault};

mod collection;
mod mesh_text;
mod mesh_text_read;
mod vtu_read;
mod vtu_write;
mod xml;

pub use collection::{read_collection, write_collection, write_series, CollectionEntry};
pub use mesh_text::{write_mesh_text, LengthUnit};
pub use mesh_text_read::read_mesh_text;
pub use vtu_read::{read_vtu, VtuFile};
pub use vtu_write::{write_vtu, NamedField, VtuEncoding, VtuOptions};

#[derive(Clone, Debug, PartialEq)]
pub enum ExchangeError {
    Mesh(MeshFault),
    /// The file is not what its format asks for.
    Malformed(String),
    /// A line of a text file cannot be read; lines count from one.
    Line {
        line: usize,
        reason: String,
    },
    /// Correct perhaps, but nothing this reader or writer handles.
    Unsupported(String),
    /// Two fields, or two sets of a kind, have the same name.
    DuplicateName(String),
    /// A name is empty or holds control characters.
    BadName(String),
    WrongSize {
        name: String,
        expected: usize,
        got: usize,
    },
    /// The field holds a value that is not a finite number.
    NotFinite {
        name: String,
    },
    /// A set names a node, element or face that does not exist.
    BadSet(String),
    /// The series do not have the same steps.
    DifferentSteps,
    /// The receiver of the files refused one.
    Sink(String),
}

impl fmt::Display for ExchangeError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ExchangeError::Mesh(e) => write!(f, "{e}"),
            ExchangeError::Malformed(s) => write!(f, "the file is damaged: {s}"),
            ExchangeError::Line { line, reason } => write!(f, "line {line}: {reason}"),
            ExchangeError::Unsupported(s) => write!(f, "not supported: {s}"),
            ExchangeError::DuplicateName(s) => write!(f, "the name \"{s}\" is used twice"),
            ExchangeError::BadName(s) => write!(f, "{s:?} cannot be used as a name"),
            ExchangeError::WrongSize {
                name,
                expected,
                got,
            } => write!(f, "\"{name}\" needs {expected} values and has {got}"),
            ExchangeError::NotFinite { name } => {
                write!(f, "\"{name}\" holds a value that is not a finite number")
            }
            ExchangeError::BadSet(s) => {
                write!(f, "the set \"{s}\" names something that does not exist")
            }
            ExchangeError::DifferentSteps => write!(f, "the fields do not have the same steps"),
            ExchangeError::Sink(s) => write!(f, "{s}"),
        }
    }
}

impl std::error::Error for ExchangeError {}

impl From<MeshFault> for ExchangeError {
    fn from(e: MeshFault) -> ExchangeError {
        ExchangeError::Mesh(e)
    }
}

fn malformed(s: impl Into<String>) -> ExchangeError {
    ExchangeError::Malformed(s.into())
}

fn unsupported(s: impl Into<String>) -> ExchangeError {
    ExchangeError::Unsupported(s.into())
}

fn check_name(name: &str) -> Result<(), ExchangeError> {
    if name.is_empty() || name.trim() != name || name.chars().any(char::is_control) {
        return Err(ExchangeError::BadName(name.to_string()));
    }
    Ok(())
}

/// VTK cell type numbers and our element types. The node orders agree: VTK
/// too puts the middle nodes on edges 01, 12, 20, 03, 13, 23.
const CELL_TYPES: [(u8, ElementType); 2] = [(10, ElementType::Tet4), (24, ElementType::Tet10)];

/// Our tensor component (`xx yy zz yz xz xy`) at each place of the VTK order
/// `xx yy zz xy yz xz`.
const TENSOR_ORDER: [usize; 6] = [0, 1, 2, 5, 3, 4];

const TENSOR_NAMES: [&str; 6] = ["XX", "YY", "ZZ", "XY", "YZ", "XZ"];
const VECTOR_NAMES: [&str; 3] = ["X", "Y", "Z"];

/// Start of the array name of a node set and of an element set.
const NODE_SET: &str = "node_set:";
const ELEMENT_SET: &str = "element_set:";

/// Name of the one-value array that holds the value of the step.
const STEP_VALUE: &str = "StepValue";

/// Array name of a field: `stress [MPa]`, or the bare name without a unit.
fn label(name: &str, unit: &str) -> String {
    if unit.is_empty() {
        name.to_string()
    } else {
        format!("{name} [{unit}]")
    }
}

/// Name and unit of an array name.
fn split_label(label: &str) -> (&str, &str) {
    label
        .strip_suffix(']')
        .and_then(|s| s.rsplit_once(" ["))
        .filter(|(name, unit)| !name.is_empty() && !unit.is_empty())
        .unwrap_or((label, ""))
}

fn kind_of(components: usize) -> Option<FieldKind> {
    [FieldKind::Scalar, FieldKind::Vector, FieldKind::Tensor]
        .into_iter()
        .find(|k| k.components() == components)
}

fn section(location: FieldLocation) -> &'static str {
    match location {
        FieldLocation::Node => "PointData",
        FieldLocation::Element => "CellData",
    }
}

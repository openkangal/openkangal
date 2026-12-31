// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a family of standard parts is, and what a user chooses in it.

use crate::part::{Data, RollingRow};
use crate::shape::Shape;
use kangal_kernel::profile::Region;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::fmt;

/// The groups the catalogue is shown in.
#[derive(Clone, Copy, Debug, PartialEq, Eq, Hash)]
pub enum Group {
    Screws,
    Nuts,
    Washers,
    Spacers,
    Rivets,
    Inserts,
    Pins,
    Rings,
    Keys,
    Seals,
    Bearings,
    Profiles,
    Springs,
    Cells,
    Gears,
}

impl Group {
    pub const ALL: [Group; 15] = [
        Group::Screws,
        Group::Nuts,
        Group::Washers,
        Group::Spacers,
        Group::Rivets,
        Group::Inserts,
        Group::Pins,
        Group::Rings,
        Group::Keys,
        Group::Seals,
        Group::Bearings,
        Group::Profiles,
        Group::Springs,
        Group::Cells,
        Group::Gears,
    ];

    pub fn name(self) -> &'static str {
        match self {
            Group::Screws => "Screws and studs",
            Group::Nuts => "Nuts",
            Group::Washers => "Washers",
            Group::Spacers => "Stand-offs and spacers",
            Group::Rivets => "Rivets",
            Group::Inserts => "Rivet nuts and inserts",
            Group::Pins => "Pins",
            Group::Rings => "Retaining rings",
            Group::Keys => "Keys",
            Group::Seals => "Seals",
            Group::Bearings => "Bearings",
            Group::Profiles => "Profiles",
            Group::Springs => "Springs",
            Group::Cells => "Battery cells",
            Group::Gears => "Gears and pulleys",
        }
    }
}

/// Where the numbers of a family come from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Source {
    /// The published data the table was compared with.
    pub compared: &'static [&'static str],
    /// The symbols of dimensions not confirmed by two of them: shown as
    /// "to be checked".
    pub to_check: &'static [&'static str],
}

/// What a family is called and by which words it is found.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct About {
    /// Kept in documents: never changed.
    pub id: &'static str,
    pub name: &'static str,
    /// The standard the dimensions follow, as in the designation; empty for
    /// what has none: its sizes are the usual ones, and the user can change
    /// them ([`Family::inputs`]).
    pub standard: &'static str,
    pub group: Group,
    /// Further words of the search, in lower case.
    pub words: &'static [&'static str],
    pub source: Source,
}

/// The lengths of a size.
#[derive(Clone, Debug, PartialEq)]
pub struct Lengths {
    /// Those in stock, rising; never empty.
    pub usual: Vec<f64>,
    /// The one taken when none is named.
    pub start: f64,
    /// Any length from here to there can be made.
    pub least: f64,
    pub most: f64,
}

/// A value the user gives freely (the coils of a spring, the width of a
/// stand-off).
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Input {
    pub key: &'static str,
    pub name: &'static str,
    /// A length in mm; else a plain number.
    pub length: bool,
    pub usual: f64,
}

/// How a thread is shown in the solid.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
#[serde(rename_all = "snake_case")]
pub enum ThreadLook {
    /// The plain cylinder; the thread is data and lines, teeth are data.
    #[default]
    Cosmetic,
    /// The grooves or teeth themselves.
    Modelled,
}

/// What a user chose: the whole definition of a standard part.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct Choice {
    pub family: String,
    #[serde(default, skip_serializing_if = "String::is_empty")]
    pub size: String,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub length: Option<f64>,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub class: Option<String>,
    #[serde(default, skip_serializing_if = "is_cosmetic")]
    pub thread: ThreadLook,
    /// Values of [`Input`]s that differ from the usual ones.
    #[serde(default, skip_serializing_if = "BTreeMap::is_empty")]
    pub values: BTreeMap<String, f64>,
}

fn is_cosmetic(look: &ThreadLook) -> bool {
    *look == ThreadLook::Cosmetic
}

impl Choice {
    pub fn new(family: &str, size: &str) -> Choice {
        Choice {
            family: family.to_owned(),
            size: size.to_owned(),
            ..Choice::default()
        }
    }

    pub fn long(mut self, length: f64) -> Choice {
        self.length = Some(length);
        self
    }

    pub fn class(mut self, class: &str) -> Choice {
        self.class = Some(class.to_owned());
        self
    }

    pub fn with(mut self, key: &str, value: f64) -> Choice {
        self.values.insert(key.to_owned(), value);
        self
    }

    /// The value of a free input, the usual one if none is given.
    pub fn value(&self, input: &Input) -> f64 {
        self.values.get(input.key).copied().unwrap_or(input.usual)
    }
}

/// Why a choice makes no part, in words.
#[derive(Clone, Debug, PartialEq)]
pub enum Refusal {
    Family(String),
    Size(String),
    Class(String),
    Length { least: f64, most: f64 },
    Value(&'static str),
    Shape(String),
}

impl fmt::Display for Refusal {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Refusal::Family(id) => write!(f, "There is no standard part \"{id}\""),
            Refusal::Size(size) => write!(f, "This part has no size {size}"),
            Refusal::Class(class) => write!(f, "This part has no class {class}"),
            Refusal::Length { least, most } => {
                write!(f, "The length must be from {least} to {most} mm")
            }
            Refusal::Value(why) => write!(f, "{why}"),
            Refusal::Shape(why) => write!(f, "The solid cannot be built: {why}"),
        }
    }
}

impl std::error::Error for Refusal {}

/// One kind of standard part. Its functions take a choice whose size, class
/// and length [`crate::catalogue`] has completed and checked.
pub trait Family: Sync {
    fn about(&self) -> &About;

    fn sizes(&self) -> Vec<&'static str>;

    /// The lengths of a size with the free values given; `None`: the part has
    /// no length of its own, or the values make no part.
    fn lengths(&self, _choice: &Choice) -> Option<Lengths> {
        None
    }

    /// What the length is called.
    fn length_name(&self) -> &'static str {
        "Length"
    }

    /// The classes offered, the usual one first.
    fn classes(&self) -> &'static [&'static str] {
        &[]
    }

    /// The values a user can give, with the usual ones of `size`.
    fn inputs(&self, _size: &str) -> Vec<Input> {
        Vec::new()
    }

    /// It can be drawn with its teeth, as a screw with its thread.
    fn has_teeth(&self) -> bool {
        false
    }

    /// The number a size goes by where neither its thread nor its seat is
    /// that number.
    fn number(&self, _size: &str) -> Option<f64> {
        None
    }

    /// Of a bearing: its balls or straight rollers in size `size`.
    fn rolling_row(&self, _size: &str) -> Option<RollingRow> {
        None
    }

    fn data(&self, choice: &Choice) -> Result<Data, Refusal>;

    fn shape(&self, choice: &Choice) -> Result<Shape, Refusal>;

    /// Of a profile that comes by length: the section of size `size`.
    fn section(&self, _size: &str) -> Result<Option<Region>, Refusal> {
        Ok(None)
    }
}

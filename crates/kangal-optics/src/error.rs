// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why light cannot be followed.

use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum OpticsError {
    /// There is no glass of this name.
    Glass(String),
    /// This value is out of its range.
    Value(&'static str),
    /// A lens needs a surface at least.
    Empty,
    /// The glass has no index for light of this wavelength (nm).
    Colour {
        glass: String,
        nm: f64,
    },
    /// The lens neither gathers nor spreads light: it has no focus.
    NoPower,
    /// Too few rays came through to say anything.
    NoRays,
    /// No light source, or one without light.
    Dark,
    /// The search has nothing to change or a wrong range.
    Search(String),
    Stopped,
}

impl fmt::Display for OpticsError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            OpticsError::Glass(name) => write!(f, "there is no glass {name}"),
            OpticsError::Value(what) => write!(f, "{what} is out of its range"),
            OpticsError::Empty => write!(f, "there is no surface"),
            OpticsError::Colour { glass, nm } => {
                write!(f, "the index of {glass} is not known at {nm:.0} nm")
            }
            OpticsError::NoPower => write!(f, "the lens has no focus: it bends no light"),
            OpticsError::NoRays => write!(f, "too few rays come through the lens"),
            OpticsError::Dark => write!(f, "there is no source with light"),
            OpticsError::Search(why) => write!(f, "{why}"),
            OpticsError::Stopped => write!(f, "stopped"),
        }
    }
}

impl std::error::Error for OpticsError {}

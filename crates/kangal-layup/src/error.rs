// SPDX-License-Identifier: AGPL-3.0-or-later
//! Why something could not be laid.

use glam::DVec3;
use kangal_composite::CompositeError;
use std::fmt;

#[derive(Clone, Debug, PartialEq)]
pub enum LayupError {
    /// The body is no sheet, or one of its faces cannot be read.
    Skin(String),
    /// A value outside of what it may be.
    Value(&'static str),
    /// A point that should lie on the skin and does not, with its distance.
    OffSkin {
        at: DVec3,
        distance: f64,
        /// How far it may.
        allowed: f64,
        /// Outside of the edge, not above or below.
        beside: bool,
    },
    /// The seed lies outside of the ply.
    SeedOutside,
    /// A contour that is not closed: the gap.
    Open {
        at: DVec3,
        gap: f64,
    },
    /// A contour without an inside.
    NoArea,
    /// The cloth locks before it covers the ply: the first place it misses.
    NotCovered {
        at: DVec3,
    },
    /// The meshes of the cloth are too wide for a bend there: its radius, the
    /// mesh, and one that follows it.
    TooCoarse {
        at: DVec3,
        radius: f64,
        mesh: f64,
        finer: f64,
    },
    /// The threads lie on each other before the ply is covered: where.
    Locked {
        places: Vec<DVec3>,
    },
    /// A cut that begins or ends within the ply.
    CutEnds {
        at: DVec3,
    },
    /// A cut that leaves the ply in one piece, as one along a tube does.
    OnePiece,
    /// More threads than can be computed.
    TooFine,
    /// The edges of a ply moved so far that they cross.
    Crossed {
        at: DVec3,
    },
    /// The body could not be made.
    Body(String),
    Laminate(CompositeError),
}

/// A length with two digits that count, however small: 0.000 would say that
/// nothing is wrong.
fn length(v: f64) -> String {
    let digits = match v {
        v if v >= 1.0 || v <= 0.0 => 2,
        v => (1.0 - v.log10().floor()).min(9.0) as usize,
    };
    let text = format!("{v:.digits$}");
    text.trim_end_matches('0').trim_end_matches('.').to_owned()
}

impl fmt::Display for LayupError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        use LayupError::*;
        let place = |p: &DVec3| format!("({:.2}, {:.2}, {:.2})", p.x, p.y, p.z);
        match self {
            Skin(why) => write!(f, "the surface cannot be laid on: {why}"),
            Value(what) => write!(f, "{what}"),
            OffSkin {
                at,
                distance,
                allowed,
                beside,
            } => write!(
                f,
                "{} lies {} mm {} the surface, more than the {} mm it may",
                place(at),
                length(*distance),
                match beside {
                    true => "outside of the edge of",
                    false => "off",
                },
                length(*allowed)
            ),
            SeedOutside => write!(f, "the seed point lies outside of the ply"),
            Open { at, gap } => write!(f, "the contour is open by {gap:.3} at {}", place(at)),
            NoArea => write!(f, "the contour has no inside"),
            NotCovered { at } => write!(
                f,
                "the cloth cannot shear far enough to reach {}: a dart, a split ply, or another start point or direction helps",
                place(at)
            ),
            TooCoarse {
                at,
                radius,
                mesh,
                finer,
            } => write!(
                f,
                "a mesh of {mesh} mm is too wide for the bend of radius {radius:.1} mm at {}: a \
                 mesh of {finer} mm follows it, or a ply that ends before the bend",
                place(at)
            ),
            Locked { places } => {
                // As many as can be read; the view shows all of them.
                let first: Vec<String> = places.iter().take(5).map(place).collect();
                let more = if places.len() > 5 { " and more" } else { "" };
                write!(
                    f,
                    "not to be cut: the cloth locks at {}{more}. A dart there, a split ply, or \
                     another start point or direction helps",
                    first.join(", ")
                )
            }
            CutEnds { at } => write!(
                f,
                "a cut ends within the ply at {}: it has to run from edge to edge. A dart that \
                 ends in the cloth does not free the threads behind it",
                place(at)
            ),
            OnePiece => write!(f, "a cut leaves the ply in one piece: a second one is needed"),
            TooFine => write!(f, "the mesh of the cloth is too fine for this ply"),
            Crossed { at } => write!(f, "the edges of a ply cross at {}", place(at)),
            Body(why) => write!(f, "the body cannot be made: {why}"),
            Laminate(e) => e.fmt(f),
        }
    }
}

impl std::error::Error for LayupError {}

impl From<CompositeError> for LayupError {
    fn from(e: CompositeError) -> Self {
        LayupError::Laminate(e)
    }
}

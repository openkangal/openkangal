// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the checkers found, in words: refusals show them to people, who
//! know no names of the program's own types.

use super::{Defect, Entity};
use crate::brep::BodyKind;
use crate::uv::UvError;
use std::fmt;

/// The defects of a body in one sentence without its full stop: the first,
/// and how many more there are.
pub fn said(defects: &[Defect]) -> String {
    match defects {
        [] => "it does not hold together".to_owned(),
        [one] => one.to_string(),
        [first, more @ ..] => format!("{first} (and {} more faults)", more.len()),
    }
}

impl fmt::Display for Entity {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match *self {
            Entity::Solid => write!(f, "the body"),
            Entity::Vertex(v) => write!(f, "vertex {v}"),
            Entity::Edge(e) => write!(f, "edge {e}"),
            Entity::Face(face) => write!(f, "face {face}"),
            Entity::Loop { face, lp } => write!(f, "boundary {lp} of face {face}"),
            Entity::CoEdge { face, lp, index } => {
                write!(f, "piece {index} of boundary {lp} of face {face}")
            }
            Entity::Shell(s) => write!(f, "shell {s}"),
            Entity::Lump(l) => write!(f, "piece of material {l}"),
        }
    }
}

fn kind(k: BodyKind) -> &'static str {
    match k {
        BodyKind::Solid => "a solid",
        BodyKind::Sheet => "a surface",
        BodyKind::Wire => "a curve",
        BodyKind::Point => "a point",
    }
}

impl fmt::Display for UvError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        f.write_str(match self {
            UvError::OnlyPoles => "the boundary of a face is a single point",
            UvError::AdjacentPoles => "the boundary of a face runs from pole to pole",
            UvError::NotClosed => "the boundary of a face does not close on its surface",
        })
    }
}

impl fmt::Display for Defect {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            Defect::Empty => write!(f, "there is nothing in it"),
            Defect::Kind { expected, found } => {
                write!(f, "it is {}, not {}", kind(*found), kind(*expected))
            }
            Defect::NotFinite(at) => write!(f, "{at} has a number that is infinite or none"),
            Defect::BadReference { at, what } => {
                write!(f, "{at} points to something that is not there ({what})")
            }
            Defect::BadGeometry { at, what } => {
                write!(f, "the shape of {at} cannot be used ({what})")
            }
            Defect::BadRange { edge } => {
                write!(f, "edge {edge} does not run from its start to its end")
            }
            Defect::EdgeUse {
                edge,
                forward,
                reversed,
            } => match forward + reversed {
                0 => write!(f, "edge {edge} bounds no face"),
                1 => write!(f, "it is open at edge {edge}: only one face ends there"),
                2 => write!(
                    f,
                    "the two faces at edge {edge} are turned against each other"
                ),
                n => write!(f, "{n} faces meet at edge {edge}, not two"),
            },
            Defect::SeamFlag { edge } => {
                write!(f, "edge {edge} is wrongly taken for the seam of a closed face, or not taken for it")
            }
            Defect::OpenLoop { face, .. } => write!(f, "the boundary of face {face} has a gap"),
            Defect::NonManifoldVertex { vertex } => {
                write!(f, "parts of it touch at vertex {vertex} only")
            }
            Defect::UnusedVertex { vertex } => write!(f, "vertex {vertex} belongs to no edge"),
            Defect::FaceShells { face, count } => {
                write!(f, "face {face} belongs to {count} shells, not one")
            }
            Defect::ShellLumps { shell, count } => {
                write!(
                    f,
                    "shell {shell} bounds {count} pieces of material, not one"
                )
            }
            Defect::ShellDisconnected { shell } => write!(f, "shell {shell} is in separate pieces"),
            Defect::EdgeAcrossShells { edge } => {
                write!(f, "the two faces at edge {edge} belong to different shells")
            }
            Defect::Euler { shell, .. } => {
                write!(
                    f,
                    "the faces, edges and vertices of shell {shell} do not add up"
                )
            }
            Defect::VertexOffCurve {
                edge,
                vertex,
                distance,
            } => write!(
                f,
                "vertex {vertex} lies {distance:.3e} mm beside its edge {edge}"
            ),
            Defect::DegenerateEdge { edge, length } => {
                write!(f, "edge {edge} is only {length:.3e} mm long")
            }
            Defect::EdgeOffSurface {
                edge,
                face,
                distance,
            } => write!(f, "edge {edge} lies {distance:.3e} mm off its face {face}"),
            Defect::EdgeThroughPole { edge, face } => {
                write!(f, "edge {edge} runs through a pole of face {face}")
            }
            Defect::LoopParameters { face, error, .. } => write!(f, "at face {face} {error}"),
            Defect::LoopOrientation { face, .. } => {
                write!(f, "a boundary of face {face} runs the wrong way round")
            }
            Defect::InnerLoopOutside { face, .. } => {
                write!(f, "a hole of face {face} lies outside it")
            }
            Defect::LoopsCross { face } => write!(f, "the boundaries of face {face} cross"),
            Defect::ZeroAreaFace { face } => write!(f, "face {face} has no area"),
            Defect::ShellOrientation { shell, .. } => write!(f, "shell {shell} is inside out"),
            Defect::VoidOutside { shell } => {
                write!(f, "the hollow of shell {shell} lies outside the material")
            }
            Defect::FacesCross { a, b } => write!(f, "faces {a} and {b} go through each other"),
            Defect::ShellsTouch { a, b } => write!(f, "shells {a} and {b} touch"),
            Defect::LumpsOverlap { a, b } => {
                write!(f, "the pieces of material {a} and {b} lie in each other")
            }
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_defect_is_said_in_words() {
        let first = Defect::NotFinite(Entity::Vertex(4));
        assert_eq!(
            said(&[first.clone()]),
            "vertex 4 has a number that is infinite or none"
        );
        let open = Defect::EdgeUse {
            edge: 7,
            forward: 1,
            reversed: 0,
        };
        let both = said(&[open, first]);
        assert!(
            both.contains("open at edge 7") && both.contains("1 more"),
            "{both}"
        );
        for d in [
            Defect::LoopParameters {
                face: 1,
                lp: 0,
                error: UvError::NotClosed,
            },
            Defect::Kind {
                expected: BodyKind::Solid,
                found: BodyKind::Sheet,
            },
            Defect::BadReference {
                at: Entity::CoEdge {
                    face: 1,
                    lp: 0,
                    index: 2,
                },
                what: "edge",
            },
        ] {
            let text = d.to_string();
            assert!(
                !text.contains(['{', '(', '_']) || text.contains("(edge)"),
                "{text}"
            );
        }
    }
}

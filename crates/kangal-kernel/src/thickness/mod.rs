// SPDX-License-Identifier: AGPL-3.0-or-later
//! Thickness: chosen faces of a solid moved along their normal, the kernel
//! operation of the Thickness feature (docs/design/thickness.md).
//!
//! Every chosen face moves by its own thickness: a positive one adds
//! material (the face moves out), a negative one removes it (the face moves
//! in). The neighbouring faces are extended or trimmed to meet the moved
//! faces: the operation is the topology-keeping solid offset of the Shell
//! ([`offset_solid_stepped`]) with a distance of zero on every other face. The
//! result has the same faces, edges and vertices as the input, and a step
//! wall where a moved face is tangent to one that moves differently
//! ([`offset_solid_stepped`]); a thickness that would change the topology in
//! another way (a face vanishing, walls crossing) is an error.

mod ignore;
#[cfg(test)]
mod tests;

use crate::brep::{FaceId, Solid};
use crate::check::{check_solid, Defect};
use crate::shell::{offset_solid_stepped, OffsetError};
use crate::tol;
use std::fmt;

/// A thickness request: faces and their thicknesses (positive adds
/// material). A face listed twice takes its last thickness.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct ThicknessSpec {
    pub faces: Vec<(FaceId, f64)>,
    /// Faces left out before the others move: their neighbours are carried
    /// on until they meet. One that is also in `faces` is ignored.
    pub ignored: Vec<FaceId>,
}

impl ThicknessSpec {
    pub fn new() -> ThicknessSpec {
        ThicknessSpec::default()
    }

    /// Face `face` moves by `thickness`.
    pub fn with_face(mut self, face: FaceId, thickness: f64) -> ThicknessSpec {
        self.faces.push((face, thickness));
        self
    }

    /// Face `face` is ignored.
    pub fn with_ignored(mut self, face: FaceId) -> ThicknessSpec {
        self.ignored.push(face);
        self
    }

    fn validate(&self) -> Result<(), ThicknessError> {
        if self.faces.is_empty() {
            return Err(ThicknessError::NoFaces);
        }
        for &(_, t) in &self.faces {
            if !t.is_finite() || t.abs() >= tol::MODEL_SIZE {
                return Err(ThicknessError::BadValue(
                    "a thickness must be a finite length",
                ));
            }
            if t.abs() <= 10.0 * tol::LINEAR {
                return Err(ThicknessError::BadValue("a thickness must not be zero"));
            }
        }
        Ok(())
    }
}

/// Where a face of the result comes from: an input face, `moved` when it
/// was offset; or the `step` ending the thickness of moved face `face`
/// beside a tangent neighbour.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct ThicknessFace {
    pub face: FaceId,
    pub moved: bool,
    pub step: bool,
}

/// The thickened solid. Passes [`check_solid`]; it has the faces of the
/// input that are not ignored, in the same order unless some are, then the
/// steps.
#[derive(Clone, Debug, PartialEq)]
pub struct Thickened {
    pub solid: Solid,
    pub faces: Vec<ThicknessFace>,
}

/// Why a thickness could not be applied. Variants name input faces.
#[derive(Clone, Debug, PartialEq)]
pub enum ThicknessError {
    NoFaces,
    BadValue(&'static str),
    UnknownFace(FaceId),
    InvalidInput(Vec<Defect>),
    /// The face's surface has no offset (a free-form offset that
    /// could not be fitted).
    UnsupportedSurface {
        face: FaceId,
        what: &'static str,
    },
    /// The faces beside these ignored ones do not meet when carried on.
    CannotIgnore {
        faces: Vec<FaceId>,
    },
    /// The thickness reaches the face's radius of curvature (a convex
    /// round thinner than a negative thickness, a hole smaller than a
    /// positive one).
    Curvature {
        face: FaceId,
        radius: f64,
    },
    /// Two faces tangent along an edge get different thicknesses, and no
    /// step can end there (three thicknesses meet at one vertex).
    TangentFaces {
        faces: [FaceId; 2],
    },
    /// The moved faces and their neighbours do not meet where they should.
    Unsupported {
        faces: Vec<FaceId>,
        what: &'static str,
    },
    /// The thickness changes the part's topology: a face would vanish or
    /// faces cross (a negative thickness larger than the part allows).
    DoesNotFit {
        faces: Vec<FaceId>,
    },
    /// The input has an edge of `length` between `faces` too short to
    /// offset, left by an earlier feature: not a matter of the value.
    ShortEdge {
        faces: [FaceId; 2],
        length: f64,
    },
    InvalidResult(Vec<Defect>),
}

impl fmt::Display for ThicknessError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ThicknessError::NoFaces => write!(f, "no face to thicken"),
            ThicknessError::BadValue(what) => write!(f, "{what}"),
            ThicknessError::UnknownFace(face) => {
                write!(f, "face {face} is not a face of the solid")
            }
            ThicknessError::InvalidInput(d) => {
                write!(f, "the input is not a valid solid ({} defects)", d.len())
            }
            ThicknessError::UnsupportedSurface { face, what } => write!(f, "face {face}: {what}"),
            ThicknessError::CannotIgnore { faces } => {
                write!(f, "faces {faces:?} cannot be left out")
            }
            ThicknessError::Curvature { face, radius } => write!(
                f,
                "face {face}: the thickness reaches its radius of curvature {radius}"
            ),
            ThicknessError::TangentFaces { faces } => write!(
                f,
                "faces {} and {} are tangent but have different thicknesses",
                faces[0], faces[1]
            ),
            ThicknessError::Unsupported { faces, what } => write!(f, "faces {faces:?}: {what}"),
            ThicknessError::DoesNotFit { faces } => {
                write!(f, "the thickness does not fit at faces {faces:?}")
            }
            ThicknessError::ShortEdge { faces, length } => write!(
                f,
                "faces {} and {} meet along an edge only {length:.1e} long",
                faces[0], faces[1]
            ),
            ThicknessError::InvalidResult(d) => {
                write!(f, "the result is not a valid solid ({} defects)", d.len())
            }
        }
    }
}

impl std::error::Error for ThicknessError {}

impl ThicknessError {
    /// The same for a solid whose face `i` is the input face `from[i]`.
    fn named(mut self, from: &[FaceId]) -> ThicknessError {
        let faces: &mut [FaceId] =
            match &mut self {
                ThicknessError::UnsupportedSurface { face, .. }
                | ThicknessError::Curvature { face, .. } => std::slice::from_mut(face),
                ThicknessError::TangentFaces { faces }
                | ThicknessError::ShortEdge { faces, .. } => faces,
                ThicknessError::Unsupported { faces, .. }
                | ThicknessError::DoesNotFit { faces } => faces,
                _ => &mut [],
            };
        for f in faces {
            *f = from[*f];
        }
        self
    }
}

impl From<OffsetError> for ThicknessError {
    fn from(e: OffsetError) -> ThicknessError {
        match e {
            OffsetError::UnsupportedSurface { face, what } => {
                ThicknessError::UnsupportedSurface { face, what }
            }
            OffsetError::Curvature { face, radius } => ThicknessError::Curvature { face, radius },
            OffsetError::TangentFaces { faces, .. } => ThicknessError::TangentFaces { faces },
            OffsetError::Vertex { faces, .. } => ThicknessError::Unsupported {
                faces,
                what: "the faces around a vertex do not meet in one point",
            },
            OffsetError::Edge { faces, what, .. } => ThicknessError::Unsupported {
                faces: faces.to_vec(),
                what,
            },
            OffsetError::DoesNotFit { faces } => ThicknessError::DoesNotFit { faces },
            OffsetError::ShortEdge { faces, length, .. } => {
                ThicknessError::ShortEdge { faces, length }
            }
        }
    }
}

/// `solid` with the faces of `spec` moved by their thicknesses (see the
/// module documentation).
pub fn thickness(solid: &Solid, spec: &ThicknessSpec) -> Result<Thickened, ThicknessError> {
    crate::diag::refused(module_path!(), "thickness", thickness_in(solid, spec))
}

/// [`thickness`] without the log line of a refusal.
fn thickness_in(solid: &Solid, spec: &ThicknessSpec) -> Result<Thickened, ThicknessError> {
    spec.validate()?;
    check_solid(solid).map_err(ThicknessError::InvalidInput)?;
    let given = spec.faces.iter().map(|x| x.0).chain(spec.ignored.clone());
    if let Some(f) = given.into_iter().find(|&f| f >= solid.faces.len()) {
        return Err(ThicknessError::UnknownFace(f));
    }
    let (solid, from) = ignore::without(solid, &spec.ignored)?;
    let n = solid.faces.len();
    let mut d = vec![0.0; n];
    let mut moved = vec![false; n];
    for &(f, t) in &spec.faces {
        if let Some(i) = from.iter().position(|&g| g == f) {
            d[i] = t;
            moved[i] = true;
        }
    }
    if !moved.contains(&true) {
        return Err(ThicknessError::NoFaces);
    }
    let out = offset_solid_stepped(&solid, &d).map_err(|e| ThicknessError::from(e).named(&from))?;
    check_solid(&out.solid).map_err(ThicknessError::InvalidResult)?;
    let own = (0..n).map(|i| ThicknessFace {
        face: from[i],
        moved: moved[i],
        step: false,
    });
    let steps = out.steps.iter().map(|&[a, b]| ThicknessFace {
        face: from[if d[a].abs() >= d[b].abs() { a } else { b }],
        moved: true,
        step: true,
    });
    Ok(Thickened {
        faces: own.chain(steps).collect(),
        solid: out.solid,
    })
}

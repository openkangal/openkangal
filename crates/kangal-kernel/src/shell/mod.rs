// SPDX-License-Identifier: AGPL-3.0-or-later
//! Shell: a solid hollowed into walls of a given thickness, some faces
//! removed to open it, the kernel operation of the Shell feature
//! (docs/design/shell.md).
//!
//! The result is `outer − cavity`, computed by the kernel booleans:
//!
//! - **outer** is the solid itself, or, with an outside thickness, the
//!   solid with every kept face moved out by it ([`offset_solid`]; removed
//!   faces stay where they are);
//! - **cavity** is the solid with every kept face moved in by its inside
//!   thickness and every removed face moved *out* by a small reach, so the
//!   cavity pokes through the removed faces and the boolean opens them
//!   without coincident faces.
//!
//! Both offsets keep the topology of the solid and meet at sharp edges (the
//! offset faces are extended and intersected). Every face of the result
//! comes from an input face: its outer wall ([`ShellFace::Outer`], the rim
//! of a removed face too) or its inner wall ([`ShellFace::Inner`]).
//!
//! Tangent faces whose walls differ (another thickness, or one of them
//! removed) are joined by a step along their common normals
//! ([`offset_solid_stepped`]).
//!
//! Faces to ignore ([`ShellSpec::ignore`]) are left out of the offsets: the
//! solid is first rebuilt without them, their neighbours extended over them
//! ([`remove_faces`]), and the walls are made from that. An ignored face keeps
//! its outer side when there is no outside thickness, and has no inner wall.

mod border;
mod gapped;
pub(crate) mod ignore;
pub(crate) mod offset;
mod spline_offset;
mod steps;
#[cfg(test)]
pub(crate) mod tests;
#[cfg(test)]
mod tests_flask;
#[cfg(test)]
mod tests_freeform;
#[cfg(test)]
mod tests_parts;

pub use border::offset_corners;
pub use ignore::{remove_faces, RemoveFaceError, Removed};
pub use offset::{
    offset_solid, offset_solid_stepped, offset_surface, OffsetError, OffsetSteps,
    SurfaceOffsetError,
};

use crate::boolean::{subtract, BooleanError, BooleanResult, Operand};
use crate::brep::{FaceId, Solid};
use crate::check::{check_solid, Defect};
use crate::tol;
use std::fmt;
pub(crate) use steps::tangent_edge;

/// A shell request (Shell Definition).
#[derive(Clone, Debug, PartialEq)]
pub struct ShellSpec {
    /// Default inside thickness: kept faces move this far into the material.
    pub inside: f64,
    /// Default outside thickness: kept faces move this far out of it.
    pub outside: f64,
    /// Faces to remove: the shell is open there. Empty: a closed hollow
    /// solid (a void inside).
    pub remove: Vec<FaceId>,
    /// Faces with an inside thickness of their own.
    pub other: Vec<(FaceId, f64)>,
    /// Faces with an outside thickness of their own (an other
    /// thickness face has both values).
    pub other_outside: Vec<(FaceId, f64)>,
    /// Faces to ignore: left out of the offsets,
    /// their neighbours extended over them (a round thinner than the wall).
    pub ignore: Vec<FaceId>,
}

impl ShellSpec {
    /// `inside` and `outside` thicknesses, nothing removed.
    pub fn new(inside: f64, outside: f64) -> ShellSpec {
        ShellSpec {
            inside,
            outside,
            remove: Vec::new(),
            other: Vec::new(),
            other_outside: Vec::new(),
            ignore: Vec::new(),
        }
    }

    pub fn with_removed(self, remove: Vec<FaceId>) -> ShellSpec {
        ShellSpec { remove, ..self }
    }

    /// Face `face` gets the inside thickness `thickness`.
    pub fn with_other(mut self, face: FaceId, thickness: f64) -> ShellSpec {
        self.other.push((face, thickness));
        self
    }

    /// Face `face` is ignored: left out of the offsets.
    pub fn with_ignored(mut self, face: FaceId) -> ShellSpec {
        self.ignore.push(face);
        self
    }

    /// Face `face` gets the outside thickness `thickness`.
    pub fn with_other_outside(mut self, face: FaceId, thickness: f64) -> ShellSpec {
        self.other_outside.push((face, thickness));
        self
    }

    fn validate(&self) -> Result<(), ShellError> {
        let value = |v: f64| (0.0..tol::MODEL_SIZE).contains(&v);
        if !value(self.inside) || !value(self.outside) {
            return Err(ShellError::BadValue("a thickness must be zero or positive"));
        }
        if self
            .other
            .iter()
            .chain(&self.other_outside)
            .any(|o| !value(o.1))
        {
            return Err(ShellError::BadValue("a thickness must be zero or positive"));
        }
        if self.ignore.iter().any(|f| self.remove.contains(f)) {
            return Err(ShellError::BadValue(
                "a face cannot be both removed and ignored",
            ));
        }
        Ok(())
    }

    /// The inside thickness of face `f`.
    fn inside_of(&self, f: FaceId) -> f64 {
        self.other
            .iter()
            .rev()
            .find(|o| o.0 == f)
            .map_or(self.inside, |o| o.1)
    }

    /// The outside thickness of face `f`.
    fn outside_of(&self, f: FaceId) -> f64 {
        self.other_outside
            .iter()
            .rev()
            .find(|o| o.0 == f)
            .map_or(self.outside, |o| o.1)
    }
}

/// Where a face of the shell comes from.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum ShellFace {
    /// The outer side of input face `face` (moved out by the outside
    /// thickness), or the rim left of a removed face. `split`: only a part
    /// of it.
    Outer { face: FaceId, split: bool },
    /// The inner wall made from input face `face`.
    Inner { face: FaceId, split: bool },
}

/// The shelled solid. Passes [`check_solid`].
#[derive(Clone, Debug, PartialEq)]
pub struct Shelled {
    pub solid: Solid,
    /// For every face of `solid`, where it comes from.
    pub faces: Vec<ShellFace>,
}

/// Why a shell could not be made. Variants name input faces.
#[derive(Clone, Debug, PartialEq)]
pub enum ShellError {
    BadValue(&'static str),
    UnknownFace(FaceId),
    /// Every face is removed: nothing would be left.
    AllFacesRemoved,
    /// A kept face with neither inside nor outside thickness.
    NoWall {
        face: FaceId,
    },
    InvalidInput(Vec<Defect>),
    /// The face's surface has no offset (a free-form offset that
    /// could not be fitted).
    UnsupportedSurface {
        face: FaceId,
        what: &'static str,
    },
    /// The thickness of the face reaches its radius of curvature (a convex
    /// round of `radius` thinner than the wall; a concave one for the
    /// outside thickness).
    Curvature {
        face: FaceId,
        radius: f64,
    },
    /// Tangent faces with different thicknesses (a removed face tangent to
    /// a kept one, an other-thickness face tangent to its neighbour).
    TangentFaces {
        faces: [FaceId; 2],
    },
    /// The offset faces do not meet where they should (around a vertex,
    /// along an edge).
    Unsupported {
        faces: Vec<FaceId>,
        what: &'static str,
    },
    /// The walls do not fit: faces would vanish or walls cross (a thickness
    /// larger than the part is thick there).
    DoesNotFit {
        faces: Vec<FaceId>,
    },
    /// The input has an edge of `length` between `faces` too short to
    /// offset, left by an earlier feature: not a matter of the value.
    ShortEdge {
        faces: [FaceId; 2],
        length: f64,
    },
    /// The faces to ignore cannot be left out: one is not a strip between
    /// two faces, or their neighbours do not close over them.
    CannotIgnore {
        faces: Vec<FaceId>,
    },
    Boolean(BooleanError),
    InvalidResult(Vec<Defect>),
}

impl fmt::Display for ShellError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            ShellError::BadValue(what) => write!(f, "{what}"),
            ShellError::UnknownFace(face) => write!(f, "face {face} is not a face of the solid"),
            ShellError::AllFacesRemoved => write!(f, "every face is removed"),
            ShellError::NoWall { face } => write!(f, "face {face} has no thickness"),
            ShellError::InvalidInput(d) => {
                write!(f, "the input is not a valid solid ({} defects)", d.len())
            }
            ShellError::UnsupportedSurface { face, what } => write!(f, "face {face}: {what}"),
            ShellError::Curvature { face, radius } => write!(
                f,
                "face {face}: the thickness reaches its radius of curvature {radius}"
            ),
            ShellError::TangentFaces { faces } => write!(
                f,
                "faces {} and {} are tangent but have different thicknesses",
                faces[0], faces[1]
            ),
            ShellError::Unsupported { faces, what } => write!(f, "faces {faces:?}: {what}"),
            ShellError::DoesNotFit { faces } => {
                write!(f, "the walls do not fit at faces {faces:?}")
            }
            ShellError::ShortEdge { faces, length } => write!(
                f,
                "faces {} and {} meet along an edge only {length:.1e} long",
                faces[0], faces[1]
            ),
            ShellError::CannotIgnore { faces } => {
                write!(f, "faces {faces:?} cannot be ignored")
            }
            ShellError::Boolean(e) => write!(f, "{e}"),
            ShellError::InvalidResult(d) => {
                write!(f, "the result is not a valid solid ({} defects)", d.len())
            }
        }
    }
}

impl std::error::Error for ShellError {}

impl From<RemoveFaceError> for ShellError {
    fn from(e: RemoveFaceError) -> ShellError {
        match e {
            RemoveFaceError::UnknownFace(f) => ShellError::UnknownFace(f),
            RemoveFaceError::NotAStrip { face } => ShellError::CannotIgnore { faces: vec![face] },
            RemoveFaceError::DoesNotClose { faces } => ShellError::CannotIgnore { faces },
        }
    }
}

impl From<OffsetError> for ShellError {
    fn from(e: OffsetError) -> ShellError {
        match e {
            OffsetError::UnsupportedSurface { face, what } => {
                ShellError::UnsupportedSurface { face, what }
            }
            OffsetError::Curvature { face, radius } => ShellError::Curvature { face, radius },
            OffsetError::TangentFaces { faces, .. } => ShellError::TangentFaces { faces },
            OffsetError::Vertex { faces, .. } => ShellError::Unsupported {
                faces,
                what: "the walls around a vertex do not meet in one point",
            },
            OffsetError::Edge { faces, what, .. } => ShellError::Unsupported {
                faces: faces.to_vec(),
                what,
            },
            OffsetError::DoesNotFit { faces } => ShellError::DoesNotFit { faces },
            OffsetError::ShortEdge { faces, length, .. } => ShellError::ShortEdge { faces, length },
        }
    }
}

/// `solid` hollowed as `spec` asks (see the module documentation).
pub fn shell(solid: &Solid, spec: &ShellSpec) -> Result<Shelled, ShellError> {
    crate::diag::refused(module_path!(), "shell", shell_around(solid, spec))
}

/// [`shell_in`]; where that fails and there are bosses too thin to be hollow,
/// with these left solid on the wall they stand on.
fn shell_around(solid: &Solid, spec: &ShellSpec) -> Result<Shelled, ShellError> {
    let made = shell_in(solid, spec);
    let refused = match &made {
        Err(
            ShellError::Curvature { .. }
            | ShellError::DoesNotFit { .. }
            | ShellError::Unsupported { .. }
            | ShellError::Boolean(_)
            | ShellError::InvalidResult(_),
        ) => true,
        _ => false,
    };
    // An outer side that moves takes the boss with it.
    let moves_out = spec.outside > 0.0 || spec.other_outside.iter().any(|o| o.1 > 0.0);
    if !refused || moves_out {
        return made;
    }
    let free = |f: &FaceId| !spec.remove.contains(f) && !spec.ignore.contains(f);
    let mut wider = spec.clone();
    for boss in ignore::solid_bosses(solid, &|f| spec.inside_of(f)) {
        if boss.iter().all(free) {
            wider.ignore.extend(
                boss.iter()
                    .filter(|f| !wider.ignore.contains(f))
                    .copied()
                    .collect::<Vec<_>>(),
            );
        }
    }
    if wider.ignore.len() == spec.ignore.len() {
        return made;
    }
    shell_in(solid, &wider).or(made)
}

/// [`shell`] without the log line of a refusal.
fn shell_in(solid: &Solid, spec: &ShellSpec) -> Result<Shelled, ShellError> {
    let input = solid;
    spec.validate()?;
    check_solid(solid).map_err(ShellError::InvalidInput)?;
    let n = solid.faces.len();
    for &f in spec
        .remove
        .iter()
        .chain(spec.other.iter().chain(&spec.other_outside).map(|o| &o.0))
        .chain(&spec.ignore)
    {
        if f >= n {
            return Err(ShellError::UnknownFace(f));
        }
    }
    let mut removed = vec![false; n];
    for &f in &spec.remove {
        removed[f] = true;
    }
    let mut ignored = vec![false; n];
    for &f in &spec.ignore {
        ignored[f] = true;
    }
    if (0..n).all(|f| removed[f] || ignored[f]) {
        return Err(ShellError::AllFacesRemoved);
    }
    let min = 10.0 * tol::LINEAR;
    for f in 0..n {
        if !removed[f] && !ignored[f] && spec.inside_of(f) + spec.outside_of(f) <= min {
            return Err(ShellError::NoWall { face: f });
        }
    }
    // The solid the walls are made from: without the ignored faces, and
    // for each of its faces the input face it is.
    let (base, origin): (Solid, Vec<FaceId>) = if spec.ignore.is_empty() {
        (solid.clone(), (0..n).collect())
    } else {
        let r = remove_faces(solid, &spec.ignore)?;
        (r.solid, r.faces)
    };
    let solid = &base;
    let input_removed = removed;
    let removed: Vec<bool> = origin.iter().map(|&f| input_removed[f]).collect();
    let inside: Vec<f64> = origin.iter().map(|&f| spec.inside_of(f)).collect();
    let outside: Vec<f64> = origin.iter().map(|&f| spec.outside_of(f)).collect();
    let carried = tangent_removed(solid, &removed);
    let d: Vec<f64> = (0..solid.faces.len())
        .map(|f| {
            if removed[f] && !carried[f] {
                0.0
            } else {
                outside[f]
            }
        })
        .collect();
    // The outer side: the input itself (ignored faces kept) when nothing
    // moves out, else the base offset (`outer_origin` maps its faces).
    let (outer, outer_origin) = if d.iter().any(|&t| t > min) {
        let o = offset_solid_stepped(solid, &d).map_err(|e| unmap(e.into(), &origin))?;
        // A step of the outer side belongs to the wall it is the end of.
        let faces = (0..solid.faces.len()).chain(o.steps.iter().map(|s| s[0]));
        (o.solid, faces.map(|f| origin[f]).collect::<Vec<FaceId>>())
    } else {
        (input.clone(), (0..n).collect())
    };
    let (cavity, labels) = cavity(solid, &removed, &inside, &d).map_err(|e| unmap(e, &origin))?;
    let (result, history) = match subtract(&outer, &cavity).map_err(ShellError::Boolean)? {
        BooleanResult::Solid { solid, history } => (solid, history),
        BooleanResult::Empty => return Err(ShellError::DoesNotFit { faces: Vec::new() }),
    };
    let faces: Vec<ShellFace> = history
        .faces
        .iter()
        .map(|o| {
            let split = o.split;
            match o.source.operand {
                Operand::A => ShellFace::Outer {
                    face: outer_origin[o.source.face],
                    split,
                },
                Operand::B => match labels[o.source.face] {
                    CavityFace::Wall(face) => ShellFace::Inner {
                        face: origin[face],
                        split,
                    },
                    // The end of a thicker wall beside a thinner one.
                    CavityFace::Step(face) => ShellFace::Inner {
                        face: origin[face],
                        split: true,
                    },
                    // The rim of an opening through a tangent removed face.
                    CavityFace::Rim(face) => ShellFace::Outer {
                        face: origin[face],
                        split: true,
                    },
                },
            }
        })
        .collect();
    check_solid(&result).map_err(ShellError::InvalidResult)?;
    // Every kept face has its outer side and its inner wall; no removed
    // face leaves a wall.
    let has = |pred: &dyn Fn(&ShellFace) -> bool| faces.iter().any(pred);
    let missing: Vec<FaceId> = (0..n)
        .filter(|&f| {
            let inner = has(&|x| matches!(x, ShellFace::Inner { face, .. } if *face == f));
            let outer = has(&|x| matches!(x, ShellFace::Outer { face, .. } if *face == f));
            if ignored[f] {
                inner
            } else if input_removed[f] {
                inner
            } else {
                !inner || !outer
            }
        })
        .collect();
    if !missing.is_empty() {
        return Err(ShellError::DoesNotFit { faces: missing });
    }
    Ok(Shelled {
        solid: result,
        faces,
    })
}

/// `e` with the faces of the base solid named as input faces (`origin`
/// maps them).
fn unmap(e: ShellError, origin: &[FaceId]) -> ShellError {
    let at = |f: FaceId| origin.get(f).copied().unwrap_or(f);
    let all = |fs: Vec<FaceId>| fs.into_iter().map(at).collect();
    match e {
        ShellError::UnknownFace(f) => ShellError::UnknownFace(at(f)),
        ShellError::NoWall { face } => ShellError::NoWall { face: at(face) },
        ShellError::UnsupportedSurface { face, what } => ShellError::UnsupportedSurface {
            face: at(face),
            what,
        },
        ShellError::Curvature { face, radius } => ShellError::Curvature {
            face: at(face),
            radius,
        },
        ShellError::TangentFaces { faces } => ShellError::TangentFaces {
            faces: faces.map(at),
        },
        ShellError::Unsupported { faces, what } => ShellError::Unsupported {
            faces: all(faces),
            what,
        },
        ShellError::DoesNotFit { faces } => ShellError::DoesNotFit { faces: all(faces) },
        ShellError::ShortEdge { faces, length } => ShellError::ShortEdge {
            faces: faces.map(at),
            length,
        },
        other => other,
    }
}

/// Where a face of the cavity comes from: the inner wall of an input
/// face, the step between two of different thickness, or the rim of an
/// opening cut through a tangent removed face.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
enum CavityFace {
    Wall(FaceId),
    Step(FaceId),
    Rim(FaceId),
}

/// The removed faces the offsets carry along: those tangent to a kept face
/// (a top whose rim is rounded), directly or through other removed faces.
/// On the outer side they move with their neighbours, so the offsets stay
/// tangent there; the cavity passes through them with a step wall
/// (docs/design/shell.md §1.3).
fn tangent_removed(solid: &Solid, removed: &[bool]) -> Vec<bool> {
    let pairs: Vec<[FaceId; 2]> = (0..solid.edges.len())
        .filter(|&e| !solid.edges[e].seam)
        .filter_map(|e| {
            let faces = solid.edge_faces(e);
            let [a, b] = [faces[0], faces[faces.len() - 1]];
            (a != b && (removed[a] || removed[b]) && tangent_edge(solid, e, a, b)).then_some([a, b])
        })
        .collect();
    let mut out = vec![false; solid.faces.len()];
    loop {
        let mut grown = false;
        for &[a, b] in &pairs {
            for (r, k) in [(a, b), (b, a)] {
                if removed[r] && !out[r] && (!removed[k] || out[k]) {
                    out[r] = true;
                    grown = true;
                }
            }
        }
        if !grown {
            return out;
        }
    }
}

/// The solid to subtract: kept faces moved in by their thickness, removed
/// faces moved out by a reach that makes the cavity pass through them (past
/// their outer side: `outside` where that moves). A removed face that
/// cannot move out that far (a small hole) is tried with shorter reaches.
fn cavity(
    solid: &Solid,
    removed: &[bool],
    inside: &[f64],
    outside: &[f64],
) -> Result<(Solid, Vec<CavityFace>), ShellError> {
    let n = solid.faces.len();
    let reach = inside.iter().chain(outside).copied().fold(0.0, f64::max);
    let mut k = 0;
    let done = loop {
        let ext = reach / 4f64.powi(k);
        let d: Vec<f64> = (0..n)
            .map(|f| {
                if removed[f] {
                    outside[f] + ext
                } else {
                    -inside[f]
                }
            })
            .collect();
        match offset_solid_stepped(solid, &d) {
            Ok(c) => break c,
            Err(e) => {
                // Only a failure at a removed face can be helped by a
                // shorter reach.
                let at_removed = match &e {
                    OffsetError::Curvature { face, .. } => removed[*face],
                    OffsetError::DoesNotFit { faces } => faces.iter().any(|&f| removed[f]),
                    _ => false,
                };
                k += 1;
                if !at_removed || k == 3 {
                    return Err(e.into());
                }
            }
        }
    };
    let labels = (0..n)
        .map(CavityFace::Wall)
        .chain(done.steps.iter().map(|&[out, inner]| {
            if removed[out] {
                CavityFace::Rim(out)
            } else {
                CavityFace::Step(inner)
            }
        }))
        .collect();
    Ok((done.solid, labels))
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Chamfers swept along a chain: the section, and the chamfer that stops on
//! the way (docs/design/fillet-options.md §9).

use super::{ChamferError, ChamferFace, ChamferMode, ChamferSpec, Chamfered, Propagation};
use crate::brep::{EdgeId, Solid};
use crate::fillet::{general, shaped, FilletError, FilletFace};

/// The section swept along `chain`: length 1 on the reference face, else on
/// the face using the chain in its direction; `reversed` swaps.
pub(super) fn kind_along(
    solid: &Solid,
    chain: &general::Chain,
    spec: &ChamferSpec,
) -> general::Kind {
    let first = usize::from(spec.reference.is_some_and(|r| chain.on_side(1, r)))
        ^ usize::from(spec.swaps(chain.edges.iter().copied()));
    // The angle between the faces in the middle of the first edge.
    let path = general::Ctx::new(solid, chain, general::Kind::Fillet(1.0), true);
    let (q, t) = path.at(0.5);
    let [na, nb] = [0, 1].map(|side| general::foot(path.chain_face(side, 0.5), q).1);
    let between = na.cross(t).angle_between(nb.cross(-t));
    let (length, other) = match spec.mode.on_faces(between) {
        ChamferMode::TwoLengths { length1, length2 } => {
            (length1, general::ChamferEnd::Length(length2))
        }
        ChamferMode::LengthAngle { length, angle }
        | ChamferMode::ChordAngle {
            chord: length,
            angle,
        }
        | ChamferMode::HeightAngle {
            height: length,
            angle,
        } => (length, general::ChamferEnd::Angle(angle)),
    };
    general::Kind::Chamfer {
        first,
        length,
        other,
    }
}

/// The chamfer that stops on the way, at a limit or where only some edges
/// of a chain are asked for: laid on the body as the fillets of other shapes
/// are (docs/design/fillet-options.md §9).
pub(super) fn stopped(
    solid: &Solid,
    edges: &[EdgeId],
    spec: &ChamferSpec,
) -> Result<Chamfered, ChamferError> {
    let made = shaped::chamfer(
        solid,
        edges,
        &|chain| kind_along(solid, chain, spec),
        &spec.limits,
        spec.propagation == Propagation::Minimal,
    )
    .map_err(|e| match e {
        FilletError::NoEdges => ChamferError::NoEdges,
        FilletError::UnknownEdge(e) => ChamferError::UnknownEdge(e),
        FilletError::Unsupported { edge, faces, what } => {
            ChamferError::Unsupported { edge, faces, what }
        }
        FilletError::DoesNotFit { faces } => ChamferError::DoesNotFit { faces },
        FilletError::InvalidInput(d) => ChamferError::InvalidInput(d),
        FilletError::InvalidResult(d) => ChamferError::InvalidResult(d),
        _ => ChamferError::Unsupported {
            edge: edges[0],
            faces: solid.edge_faces(edges[0]),
            what: "the chamfer cannot be laid along these edges",
        },
    })?;
    let faces = made
        .faces
        .into_iter()
        .map(|f| match f {
            FilletFace::Input { face, modified } => ChamferFace::Input { face, modified },
            FilletFace::Fillet { edge, merged } => ChamferFace::Chamfer { edge, merged },
            FilletFace::Corner { vertex } => ChamferFace::Corner { vertex },
            FilletFace::End { edge, vertex } => ChamferFace::End { edge, vertex },
            FilletFace::Stop { edge, limit, side } => ChamferFace::Stop { edge, limit, side },
        })
        .collect();
    Ok(Chamfered {
        solid: made.solid,
        faces,
        edges: made.edges,
    })
}

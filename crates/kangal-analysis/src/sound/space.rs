// SPDX-License-Identifier: AGPL-3.0-or-later
//! The mesh of a fluid as the space its sound is in.

use crate::supports::face_of_set;
use crate::{AnalysisError, Meshed};
use kangal_geom::brep::FaceId;
use kangal_sound::{Medium, SoundError, Space};

pub fn sound_error(e: SoundError) -> AnalysisError {
    match e {
        SoundError::Stopped => AnalysisError::Stopped,
        e @ (SoundError::BadValue(_)
        | SoundError::BadReference(_)
        | SoundError::BadSkin(_)
        | SoundError::AtResonance(_)) => AnalysisError::Condition(e.to_string()),
        e => AnalysisError::Solve(e.to_string()),
    }
}

/// The space of a mesh of the fluid; `medium` in t/mm³ and mm/s
/// ([`Medium::in_mm`]).
pub fn space_of<'m>(
    meshed: &'m Meshed,
    medium: Medium,
    stopped: &dyn Fn() -> bool,
) -> Result<Space<'m>, AnalysisError> {
    Space::of(&meshed.mesh, medium, stopped).map_err(sound_error)
}

/// The element faces on `faces` of the solid it was meshed from.
pub fn sides_on(meshed: &Meshed, faces: &[FaceId]) -> Vec<(u32, u8)> {
    let sets = meshed.mesh.side_sets.iter();
    let own = sets.filter(|(name, _)| face_of_set(name).is_some_and(|f| faces.contains(&f)));
    own.flat_map(|(_, sides)| sides.iter().copied()).collect()
}

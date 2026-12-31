// SPDX-License-Identifier: AGPL-3.0-or-later
//! The notes of a part in its views (docs/design/part-notes.md, "In a
//! drawing"): which view shows one, and what a note taken over says now. A
//! drawing keeps only the place on the sheet.

use crate::drawing::View;
use crate::drawing_dim::{Attach, NoteKind};
use glam::DVec3;

/// How far a direction may be off the sheet, as the sine of half a degree.
const LEVEL: f64 = 0.008_726_535;

/// What a note is about, for the views that can show it.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum About {
    /// A size measured along this direction.
    Along(DVec3),
    /// A flat face with this normal.
    Flat(DVec3),
    /// A round face about this direction.
    Round(DVec3),
    /// Anything else.
    Other,
}

/// A note of a part as a drawing takes it.
#[derive(Clone, Debug, PartialEq)]
pub struct PartNote {
    pub id: u32,
    /// The part says it is not for drawings.
    pub stays: bool,
    pub kind: NoteKind,
    /// Where it points, in the part.
    pub at: DVec3,
    pub about: About,
}

/// Can a view that looks along `sight` show a note about `about`? A size
/// lies in the sheet, a face is seen as an edge, a round one from its end or
/// its side.
pub fn shows(about: About, sight: DVec3) -> bool {
    let Some(s) = sight.try_normalize() else {
        return false;
    };
    match about {
        About::Along(d) | About::Flat(d) => d.normalize_or_zero().dot(s).abs() < LEVEL,
        About::Round(d) => {
            let along = d.normalize_or_zero().dot(s).abs();
            along < LEVEL || along > (1.0 - LEVEL * LEVEL).sqrt()
        }
        About::Other => true,
    }
}

/// The best of `views` for `note`: a round face from its end before its
/// side, else the first that shows it.
pub fn best_view<'a>(note: &PartNote, views: impl Iterator<Item = &'a View>) -> Option<&'a View> {
    let sight = |v: &View| v.frame.view_frame().look();
    let end = |v: &View| match note.about {
        About::Round(d) => d.normalize_or_zero().dot(sight(v)).abs() > 0.5,
        _ => false,
    };
    let fits: Vec<&View> = views.filter(|v| shows(note.about, sight(v))).collect();
    let first = fits.first().copied();
    fits.into_iter().find(|v| end(v)).or(first)
}

/// Takes what the notes of `v` say from `notes` of its part again; one the
/// part no longer has, or whose face is gone, is lost and stays as it was.
pub fn refresh(v: &mut View, notes: &[PartNote]) {
    let frame = v.frame.view_frame();
    for n in &mut v.gdt {
        let Attach::Part { note, at } = &mut n.attach else {
            continue;
        };
        match notes.iter().find(|p| p.id == *note) {
            Some(now) => {
                n.kind = now.kind.clone();
                *at = frame.to_plane(now.at).to_array();
                n.lost = false;
            }
            None => n.lost = true,
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_size_lies_in_the_sheet_and_a_face_is_seen_as_an_edge() {
        let (x, z) = (DVec3::X, DVec3::Z);
        assert!(shows(About::Along(x), z));
        assert!(!shows(About::Along(z), z));
        assert!(shows(About::Flat(x), -z));
        assert!(!shows(About::Flat(z), z));
        // From its end and from its side, not from a corner.
        assert!(shows(About::Round(z), z));
        assert!(shows(About::Round(z), x));
        assert!(!shows(About::Round(z), DVec3::ONE));
        // A tenth of a degree off is level, one degree is not.
        let turned = |degrees: f64| DVec3::new(f64::to_radians(degrees).sin(), 0.0, 1.0);
        assert!(shows(About::Along(x), turned(0.1)));
        assert!(!shows(About::Along(x), turned(1.0)));
    }
}

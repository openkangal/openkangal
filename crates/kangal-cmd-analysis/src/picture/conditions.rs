// SPDX-License-Identifier: AGPL-3.0-or-later
//! The part with what holds and loads it: the faces in colour and the
//! symbols of the window on them.

use super::scene::Scene;
use super::PLAIN;
use crate::analysis::{Analysis, Study, Support};
use crate::analysis_bodies::{is_structure, taking};
use crate::analysis_source::Source;
use crate::analysis_state::face_of;
use crate::analysis_symbols::{glyphs_on, Glyph};
use crate::build::Shape;
use glam::DVec3;

const HELD: [u8; 3] = [90, 150, 235];
const LOADED: [u8; 3] = [240, 150, 60];

/// Which of the conditions of a study are drawn.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub(crate) enum Conditions {
    Restraints,
    Loads,
}

/// The restraints or the loads of `study` with all faces they stand on.
fn standing(a: &Analysis, study: &Study, which: Conditions) -> Vec<(Vec<Support>, Glyph)> {
    match which {
        Conditions::Restraints => (study.restraints.iter())
            .map(|i| {
                let on = a.with_groups(&i.supports, &i.groups);
                (on, Glyph::Restraint(i.what))
            })
            .collect(),
        Conditions::Loads => (study.loads.iter())
            .map(|i| (a.with_groups(&i.supports, &i.groups), Glyph::Load(i.what)))
            .collect(),
    }
}

/// Draws the restraints or the loads of `study` on the solids it is
/// computed on.
pub(crate) fn conditions(a: &Analysis, study: &Study, source: &Source, which: Conditions) -> Scene {
    let body = a.mesh_of(study).body;
    let solids: Vec<&Shape> = if is_structure(a) {
        taking(a, source).iter().map(|t| t.solid).collect()
    } else {
        source.solid(body).into_iter().collect()
    };
    let on = standing(a, study, which);
    let own = match which {
        Conditions::Restraints => HELD,
        Conditions::Loads => LOADED,
    };
    let mut scene = Scene::default();
    for solid in solids {
        let all = on.iter().flat_map(|i| &i.0);
        let faces: Vec<usize> = all.filter_map(|s| face_of(solid, s)).collect();
        for t in &solid.mesh.tris {
            let chosen = faces.contains(&(t.face as usize));
            scene.add_solid(&[t.p], DVec3::ZERO, if chosen { own } else { PLAIN });
        }
        scene.outline.extend(&solid.mesh.edges);
    }
    let symbols = on
        .iter()
        .flat_map(|(on, glyph)| glyphs_on(source, body, on, *glyph));
    scene.outline.extend(symbols);
    scene
}

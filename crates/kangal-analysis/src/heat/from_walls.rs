// SPDX-License-Identifier: AGPL-3.0-or-later
//! Temperatures inside a body from those a flow has on its walls
//! (docs/design/design-loop.md, "Results that travel"): heat passes only
//! through the faces the flow touches, nothing is made inside, and the body
//! conducts alike everywhere. How well it conducts then does not count.

use super::compute::{heat_error, options};
use crate::supports::face_of_set;
use crate::{AnalysisError, Meshed};
use glam::DVec3;
use kangal_field::{Mesh, SkinValues};
use kangal_heat::{Condition, Face, FaceAction, FilmField, HeatBody, HeatMaterial, HeatModel};
use std::borrow::Cow;

/// How far a face may lie beside the skin, in sizes of its triangles.
const REACH: f64 = 0.5;
/// A face belongs to the skin where both look the same way, by the cosine
/// between them.
const ALIKE: f64 = 0.5;
/// How much better heat passes the wall than an element-sized piece of the
/// body: the face then has the temperature led in within this part.
const TIGHT: f64 = 1e5;

/// Values (K) at the nodes of `triangles`, a skin in the place of the body.
#[derive(Clone, Copy, Debug)]
pub struct WarmSkin<'a> {
    pub nodes: &'a [DVec3],
    pub triangles: &'a [[u32; 3]],
    pub kelvin: &'a [f64],
}

/// The temperatures at the nodes of `body` that settle under those of
/// `skin`. Faces away from it pass no heat.
pub fn from_walls(
    skin: WarmSkin,
    body: &Meshed,
    stopped: &fn() -> bool,
) -> Result<Vec<f64>, AnalysisError> {
    let nodes: Vec<[f64; 3]> = skin.nodes.iter().map(|n| n.to_array()).collect();
    let values = SkinValues::new(&nodes, skin.triangles, skin.kelvin)
        .map_err(|e| AnalysisError::Condition(format!("the temperatures of the walls: {e}")))?;
    let reach = REACH * values.size();
    let mesh = &*body.mesh;
    let sets = mesh.side_sets.keys();
    let sets: Vec<&String> = sets.filter(|s| face_of_set(s).is_some()).collect();
    let own: Vec<SkinValues> = sets
        .iter()
        .map(|s| skin_of(mesh, s))
        .collect::<Result<_, _>>()?;
    // The film is asked for at places on the faces: which way these look there
    // says their own skin.
    let held = move |face: usize, place: [f64; 3]| {
        let normal = own.get(face)?.near(place)?.normal;
        let near = values.near(place)?;
        let alike = DVec3::from(near.normal).dot(normal.into()) >= ALIKE;
        (near.away <= reach && alike).then_some(near.value)
    };
    let middles = |(i, s): (usize, &&String)| {
        let sides = mesh.side_sets[*s].iter();
        let at = sides.map(|side| middle(mesh, *side)).collect::<Vec<_>>();
        at.into_iter().any(|p| held(i, p).is_some())
    };
    if !sets.iter().enumerate().any(middles) {
        return Err(AnalysisError::Condition(
            "the walls with temperatures touch none of the faces: is the part where the other \
             computation had it?"
                .into(),
        ));
    }
    // With a conductivity of 1 this is the film of a wall that holds.
    let size = (body.volume() / body.elements().max(1) as f64).cbrt();
    let film = TIGHT / size;
    let faces = sets.iter().map(|s| Face::new(0, s.as_str())).collect();
    let field = FilmField::new(move |face, place| {
        Some(held(face, place).map_or([0.0, 0.0], |kelvin| [film, kelvin]))
    });
    let model = HeatModel {
        bodies: vec![HeatBody {
            name: "the body".into(),
            mesh: Cow::Borrowed(mesh),
            material: HeatMaterial::new(1.0),
        }],
        conditions: vec![Condition {
            name: "the temperatures of the walls".into(),
            faces,
            action: FaceAction::ConvectionBy(field),
        }],
        ..HeatModel::default()
    };
    let state = kangal_heat::steady(&model, &options(stopped)).map_err(heat_error)?;
    let own = state.temperature.into_iter().next();
    own.ok_or(AnalysisError::BadInput("the body"))
}

fn middle(mesh: &Mesh, (element, side): (u32, u8)) -> [f64; 3] {
    let own = mesh.element(element as usize);
    let corners = mesh.element_type(element as usize).faces()[side as usize];
    let at = corners
        .iter()
        .map(|i| DVec3::from(mesh.nodes[own[*i] as usize]));
    (at.sum::<DVec3>() / corners.len() as f64).to_array()
}

/// The triangles of face set `set`, for the way they look.
fn skin_of(mesh: &Mesh, set: &str) -> Result<SkinValues, AnalysisError> {
    let sides = mesh.side_sets[set].iter();
    let cut = sides.flat_map(|(e, side)| mesh.corner_triangles(*e as usize, *side as usize));
    let triangles: Vec<[u32; 3]> = cut.collect();
    SkinValues::new(&mesh.nodes, &triangles, &vec![0.0; mesh.nodes.len()])
        .map_err(|e| AnalysisError::Condition(format!("the faces of the body: {e}")))
}

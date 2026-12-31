// SPDX-License-Identifier: AGPL-3.0-or-later
//! Fillets of the harder kinds as blocks (artisan-core.md §18): a radius that
//! changes along the edges, a round between two faces and one that takes a
//! face's place. Each calls the operation of the command.

use crate::artisan_nodes::{list, node, num, opt, port};
use crate::artisan_solids::{body_in, choice, face_ids, set_body};
use crate::artisan_topology::edge_ids;
use kangal_artisan::node::{Call, Group, NodeDef, PortSpec};
use kangal_artisan::{Value, ValueType as T};
use kangal_kernel::brep::Solid;
use kangal_kernel::fillet::{
    fillet_faces, fillet_tritangent, fillet_variable, FaceFillet, FilletOptions, LawKind,
    SectionShape, VariableRadius,
};

fn variable(c: &mut Call) -> Result<(), String> {
    let body = body_in(c, 0)?;
    let edges = edge_ids(c, 1, &body)?;
    let (points, radii) = (c.list(3), c.list(4));
    if points.len() != radii.len() {
        return Err(format!(
            "every point needs one radius: there are {} points and {} radii",
            points.len(),
            radii.len()
        ));
    }
    let at = points
        .iter()
        .zip(&radii)
        .map(|(p, r)| match (p, r.as_number()) {
            (Value::Point(p), Some(r)) => Ok((*p, r)),
            _ => Err("points and their radii are needed".to_owned()),
        })
        .collect::<Result<Vec<_>, _>>()?;
    let law = choice(
        c,
        "law",
        &[("smooth", LawKind::Cubic), ("linear", LawKind::Linear)],
    )?;
    let spec = VariableRadius {
        radius: c.num(2)?,
        points: at,
        law,
    };
    let options = FilletOptions {
        minimal: c.option_bool("minimal"),
        ..FilletOptions::default()
    };
    let made =
        fillet_variable(&body, &edges, &spec, &options).map_err(|e| format!("no fillet: {e}"))?;
    set_body(c, made.solid)
}

/// The one face named on input `i`.
fn one_face(c: &Call, i: usize, body: &Solid) -> Result<usize, String> {
    match face_ids(c, i, body)?[..] {
        [face] => Ok(face),
        _ => Err(format!("input '{}' takes one face", c.port(i))),
    }
}

fn between_faces(c: &mut Call) -> Result<(), String> {
    let body = body_in(c, 0)?;
    let faces = [one_face(c, 1, &body)?, one_face(c, 2, &body)?];
    let spec = FaceFillet {
        radius: c.num(3)?,
        shape: SectionShape::Circular,
    };
    let made = fillet_faces(&body, faces, &spec).map_err(|e| format!("no fillet: {e}"))?;
    set_body(c, made.solid)
}

fn over_face(c: &mut Call) -> Result<(), String> {
    let body = body_in(c, 0)?;
    let keep = [one_face(c, 1, &body)?, one_face(c, 2, &body)?];
    let removed = one_face(c, 3, &body)?;
    let made = fillet_tritangent(&body, keep, removed).map_err(|e| format!("no fillet: {e}"))?;
    set_body(c, made.solid)
}

/// The fillet blocks of this file, for the part's registry.
pub fn round_nodes() -> Vec<NodeDef> {
    let g = Group::Solids;
    let body = || port("body", T::Body, "The body.");
    let out = || vec![port("body", T::Body, "The rounded body.")];
    let face = |name, summary| -> PortSpec { port(name, T::Integer, summary) };
    let radius = |summary| port("radius", T::Number, summary).default(num(2.0));
    vec![
        node(
            "solid.fillet_variable@1",
            "Variable fillet",
            g,
            "Rounds edges of a body with a radius that changes along them.",
            vec![
                body(),
                list("edges", T::Integer, "The indices of the edges."),
                radius("The radius where no point gives one."),
                list("points", T::Point, "Points on the edges.").optional(),
                list("radii", T::Number, "The radius at each point.").optional(),
            ],
            out(),
            vec![
                opt(
                    "law",
                    Value::Text("smooth".into()),
                    "How the radius goes from point to point: smooth or linear.",
                ),
                opt(
                    "minimal",
                    Value::Bool(false),
                    "Leave out the edges that go on smoothly from the given ones.",
                ),
            ],
            variable,
        ),
        node(
            "solid.fillet_faces@1",
            "Fillet between faces",
            g,
            "Rolls a ball between two faces of a body, also where they share no edge.",
            vec![
                body(),
                face("face_a", "The index of the first face."),
                face("face_b", "The index of the second face."),
                radius("The radius of the ball."),
            ],
            out(),
            vec![],
            between_faces,
        ),
        node(
            "solid.fillet_over@1",
            "Fillet over a face",
            g,
            "Puts a round in the place of a face, tangent to it and to the faces on both sides.",
            vec![
                body(),
                face("face_a", "The index of the face on one side."),
                face("face_b", "The index of the face on the other side."),
                face("removed", "The index of the face the round replaces."),
            ],
            out(),
            vec![],
            over_face,
        ),
    ]
}

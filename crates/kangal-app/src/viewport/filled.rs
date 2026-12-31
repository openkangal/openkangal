// SPDX-License-Identifier: AGPL-3.0-or-later
//! Which bodies of the scene a section fills, and where (gpu/fill.rs).

use super::*;
use kangal_core::view_settings::{cut_face, Section};
use std::ops::Range;

/// A closed body in the buffers of the scene.
#[derive(Clone, Debug)]
pub(super) struct Closed {
    /// It is the preview, not a body of the model.
    pub preview: bool,
    /// Its walls, vertices of the faces (of the preview).
    pub walls: Range<usize>,
    pub bounds: [DVec3; 2],
    /// The colour of its cut.
    pub color: Color32,
}

/// The look most faces have, if more than half of them do; else that of one
/// of them.
///
/// Decision: the material that is cut has the colour of the body. A face
/// painted by itself is paint on the skin.
pub(super) fn usual(looks: &[FaceLook]) -> FaceLook {
    let mut held = FaceLook::DEFAULT;
    let mut votes = 0usize;
    for look in looks {
        if votes == 0 {
            held = *look;
        }
        if *look == held {
            votes += 1;
        } else {
            votes -= 1;
        }
    }
    held
}

/// Whether a plane of `section` goes through what lies in the box `bounds`,
/// of which a mesh for the screen may stand out a little.
pub(super) fn meets(section: &Section, bounds: Option<(DVec3, DVec3)>) -> bool {
    bounds.is_none_or(|(lo, hi)| {
        let around = grown([lo, hi]);
        (section.active()).any(|cut| cut_face(section, cut, around).len() > 2)
    })
}

fn grown([lo, hi]: [DVec3; 2]) -> [DVec3; 2] {
    let more = DVec3::splat(1e-3 * (hi - lo).length());
    [lo - more, hi + more]
}

/// The fills of `bodies` where `section` goes through them.
pub(super) fn fills(bodies: &[Closed], section: &Section) -> gpu::Fills {
    let mut vertices: Vec<gpu::MeshVertex> = Vec::new();
    let mut out = Vec::new();
    if !section.caps {
        return gpu::Fills::default();
    }
    for body in bodies {
        let color = paint_gpu::rgba(body.color);
        let vertex = |p: Vec3| gpu::MeshVertex {
            position: p.to_array(),
            normal: [0.0, 0.0, 1.0],
            color,
            layer: 0.0,
        };
        // A little larger: a wall in the side of the box is counted too.
        let around = grown(body.bounds);
        let from = vertices.len();
        for cut in section.active() {
            let face = cut_face(section, cut, around);
            for k in 2..face.len() {
                vertices.extend([face[0], face[k - 1], face[k]].map(|p| vertex(p.as_vec3())));
            }
        }
        let to = vertices.len();
        if from == to {
            continue;
        }
        vertices.extend(gpu::box_triangles(around.map(|p| p.as_vec3())).map(vertex));
        out.push(gpu::Fill {
            preview: body.preview,
            walls: body.walls.clone(),
            faces: from..to,
            around: to..vertices.len(),
        });
    }
    gpu::Fills {
        vertices: Arc::new(vertices),
        bodies: Arc::new(out),
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use kangal_core::view_settings::Cut;

    #[test]
    fn only_what_the_plane_goes_through_is_filled() {
        let body = |x: f64, walls: Range<usize>| Closed {
            preview: false,
            walls,
            bounds: [DVec3::new(x, 0.0, 0.0), DVec3::new(x + 10.0, 10.0, 10.0)],
            color: Color32::RED,
        };
        let bodies = [body(0.0, 0..36), body(20.0, 36..72)];
        let mut section = Section {
            on: true,
            ..Section::default()
        };
        section.cuts[0] = Cut::new(DVec3::X * 24.0, DVec3::X).unwrap();
        let some = fills(&bodies, &section);
        assert_eq!(some.bodies.len(), 1);
        let one = &some.bodies[0];
        assert_eq!((&one.walls, one.around.len()), (&(36..72), 36));
        assert!(some.vertices[one.faces.clone()]
            .iter()
            .all(|v| v.position[0] == 24.0));
        section.caps = false;
        assert!(fills(&bodies, &section).bodies.is_empty());
    }

    #[test]
    fn a_painted_face_does_not_colour_the_cut() {
        let red = FaceLook {
            color: Some([255, 0, 0]),
            ..FaceLook::DEFAULT
        };
        let blue = FaceLook {
            color: Some([0, 0, 255]),
            ..FaceLook::DEFAULT
        };
        assert_eq!(usual(&[red, blue, blue]), blue);
        assert_eq!(usual(&[blue, red, blue]), blue);
        assert_eq!(usual(&[]), FaceLook::DEFAULT);
    }
}

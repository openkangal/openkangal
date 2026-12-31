// SPDX-License-Identifier: AGPL-3.0-or-later
//! A very dark body on a white background, read back from the GPU: no light
//! pixels beside its edges. Three faults could make them and are told apart:
//! a gap between the faces, through which the background is seen (the
//! picture is not opaque there), a face lit wrongly (opaque and light), and
//! a light body close behind that shows where a face seen almost edge-on is
//! pushed back in depth.

use super::resize_tests::{draw, picture, state};
use super::*;
use glam::{DQuat, DVec3, Mat4, Quat, Vec3};
use kangal_core::kernel::boolean::{subtract, BooleanResult};
use kangal_core::kernel::fillet::fillet;
use kangal_core::kernel::geom::Frame as Axes;
use kangal_core::kernel::primitive::{make_box, make_cylinder};
use kangal_core::kernel::shading::shading_normals;
use kangal_core::kernel::tess::tessellate;

pub(super) const SIZE: [u32; 2] = [900, 700];
/// Nothing in the picture is lighter: the body is 0.05, its edges 0.13.
const LIGHT: f32 = 60.0;

/// A housing 80 x 50 x 30 with a bore across it and rounded edges: its faces
/// and its edges.
fn housing() -> (Arc<Vec<MeshVertex>>, Arc<Vec<LineVertex>>) {
    let at = |p: DVec3| Axes {
        origin: p,
        ..Axes::WORLD
    };
    let block = make_box(&at(DVec3::new(-40.0, -25.0, -15.0)), 80.0, 50.0, 30.0).unwrap();
    let upright: Vec<usize> = (0..block.edges.len())
        .filter(|&e| {
            let edge = &block.edges[e];
            let [a, b] = [edge.start, edge.end].map(|v| block.vertices[v]);
            (a - b).truncate().length() < 1e-9
        })
        .collect();
    assert_eq!(upright.len(), 4);
    let round = fillet(&block, &upright, 8.0).unwrap().solid;
    let bore = make_cylinder(&at(DVec3::new(10.0, 0.0, -20.0)), 12.0, 40.0).unwrap();
    let Ok(BooleanResult::Solid { solid, .. }) = subtract(&round, &bore) else {
        panic!("the bore");
    };
    let mesh = tessellate(&solid);
    let normals = shading_normals(&solid, &mesh);
    let faces = (mesh.tris.iter().zip(&normals)).flat_map(|(t, n)| {
        [0, 1, 2].map(|k| MeshVertex {
            position: t.p[k].as_vec3().to_array(),
            normal: n[k].as_vec3().to_array(),
            color: [0.05, 0.05, 0.05, 1.0],
            layer: 0.0,
        })
    });
    let edges = mesh.edges.iter().flatten().map(|p| LineVertex {
        position: p.as_vec3().to_array(),
        color: [0.08, 0.09, 0.13, 1.0],
    });
    (Arc::new(faces.collect()), Arc::new(edges.collect()))
}

/// A light plate 0.5 mm below the housing, wider than it.
fn plate() -> Vec<MeshVertex> {
    let at = Axes {
        origin: DVec3::new(-50.0, -35.0, -17.5),
        ..Axes::WORLD
    };
    let mesh = tessellate(&make_box(&at, 100.0, 70.0, 2.0).unwrap());
    (mesh.tris.iter())
        .flat_map(|t| {
            t.p.map(|p| MeshVertex {
                position: p.as_vec3().to_array(),
                normal: t.normal.as_vec3().to_array(),
                color: [1.0; 4],
                layer: 0.0,
            })
        })
        .collect()
}

/// The light pixels of a dark body: through gaps, lit so, and of the light
/// plate behind it where the body covers the whole pixel.
#[derive(Clone, Copy, Debug, Default, PartialEq)]
struct Light {
    gaps: usize,
    lit: usize,
    through: usize,
}

fn count(alone: &[[u8; 4]], before_plate: &[[u8; 4]]) -> Light {
    let [w, h] = SIZE.map(|v| v as usize);
    let brightest = |p: [u8; 4]| f32::from(p[0].max(p[1]).max(p[2]));
    let mut out = Light::default();
    for y in 2..h - 2 {
        for x in 2..w - 2 {
            let i = y * w + x;
            let own = alone[i];
            if own[3] == 255 && brightest(own) <= LIGHT && brightest(before_plate[i]) > LIGHT {
                out.through += 1;
            }
            // Beside the outline the background belongs in the pixel.
            let near = |dy: usize, dx: usize| alone[(y + dy - 2) * w + x + dx - 2][3];
            if (0..5).any(|dy| (0..5).any(|dx| near(dy, dx) == 0)) {
                continue;
            }
            if brightest(own) > LIGHT {
                out.lit += 1;
            } else if brightest(own) + (255.0 - f32::from(own[3])) > LIGHT {
                out.gaps += 1;
            }
        }
    }
    out
}

/// The view tilted by `tilt` from straight above and turned by `turn`.
pub(super) fn view(tilt: f64, turn: f64) -> Uniforms {
    let rot: Quat = (DQuat::from_rotation_x(-tilt) * DQuat::from_rotation_z(turn)).as_quat();
    let shrink = Mat4::from_scale_rotation_translation(
        Vec3::new(0.018, 0.018 * 9.0 / 7.0, -0.005),
        Quat::IDENTITY,
        Vec3::new(0.0, 0.0, 0.5),
    );
    let light = Vec3::new(0.35, 0.5, 0.8).normalize();
    let view_rot = Mat4::from_quat(rot);
    Uniforms {
        view_proj: (shrink * view_rot).to_cols_array_2d(),
        view_rot: view_rot.to_cols_array_2d(),
        light: light.extend(0.0).to_array(),
        screen: [SIZE[0] as f32, SIZE[1] as f32, 1.0, 1.0],
        ..Uniforms::default()
    }
}

/// The pixels counted over a turn about the body, for each tilt.
fn over_a_turn(rs: &egui_wgpu::RenderState) -> Vec<(f64, Light)> {
    let (body, edges) = housing();
    let both: Arc<Vec<MeshVertex>> = Arc::new(body.iter().copied().chain(plate()).collect());
    let shot = |uniforms: Uniforms, faces: &Arc<Vec<MeshVertex>>| {
        draw(
            rs,
            Arc::new(Frame {
                uniforms,
                layers: Layers {
                    faces: true,
                    edges: true,
                    ..Layers::default()
                },
                size: SIZE,
                faces: faces.clone(),
                edges: edges.clone(),
                ..Frame::default()
            }),
        );
        picture(rs, SIZE)
    };
    let mut out = Vec::new();
    for tilt in [0.01, 0.03, 0.1, 1.1] {
        let mut sum = Light::default();
        for k in 0..12 {
            let uniforms = view(tilt, 0.11 + 0.5 * f64::from(k));
            let alone = shot(uniforms, &body);
            let seen = alone.iter().filter(|p| p[3] > 0).count();
            assert!(seen > 100_000, "the body is in the picture: {seen}");
            let one = count(&alone, &shot(uniforms, &both));
            sum.gaps += one.gaps;
            sum.lit += one.lit;
            sum.through += one.through;
        }
        out.push((tilt, sum));
    }
    out
}

/// The faces drawn with what they pass on read at the middle of the pixel,
/// also where that lies beside the triangle.
fn read_at_the_middle(rs: &egui_wgpu::RenderState) {
    let now = include_str!("../scene.wgsl");
    let before = now.replace("@interpolate(perspective, centroid) ", "");
    assert_ne!(now, before);
    let module = rs
        .device
        .create_shader_module(wgpu::ShaderModuleDescriptor {
            label: None,
            source: wgpu::ShaderSource::Wgsl(before.into()),
        });
    let mut renderer = rs.renderer.write();
    let res: &mut Resources = (renderer.callback_resources)
        .get_mut()
        .expect("the GPU objects");
    res.pipelines = Pipelines::new(&rs.device, &module, &res.scene_layout, SAMPLES, false);
}

#[test]
fn a_dark_body_has_no_light_pixels_along_its_edges() {
    let rs = state();
    init(&rs, &Health::default()).expect("the GPU objects");
    let now = over_a_turn(&rs);
    read_at_the_middle(&rs);
    let before = over_a_turn(&rs);
    println!("by tilt (radians), now: {now:?}");
    println!("by tilt, read at the middle of the pixel: {before:?}");
    for (tilt, light) in now {
        assert_eq!(light, Light::default(), "tilt {tilt}");
    }
}

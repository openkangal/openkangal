// SPDX-License-Identifier: AGPL-3.0-or-later
//! Surface Texture, Image Texture and Voronoi Fill in parts
//! (docs/design/surface-texture.md).
//!
//! A surface texture is an implicit feature ([`crate::implicit::ImplicitBody`],
//! generator `SurfaceTexture`) whose expression is
//! `max(in0 + tex0, in0 − raise)`: the input body's signed distance moved
//! by the texture leaf `tex0` ([`kangal_implicit::texture::Texture`]), held
//! within `raise` (the depth of a raised pattern, else 0) of the body so
//! the result stays bounded. The leaf is made here from the feature's
//! parameters (`Depth`, `Cell`, `Size`, `Falloff`, `Seed`), its faces
//! (`grading.faces`: the faces textured; none: all), its mapping
//! ([`TextureMap`], with `grading.direction`) and, for an image, the PNG
//! stored in the part ([`StoredImage`]).
//!
//! Voronoi Fill is a fill like TPMS Fill whose sheet is the leaf `vor0`
//! ([`kangal_implicit::texture::VoronoiCells`]: walls of `Wall` between the
//! cells of one seeded point per cube of `Cell`).

use crate::body::{Body, Failure};
use crate::build::Build;
use crate::doc::Document;
use crate::doc::FeatureId;
use crate::implicit::{leaf_name, p, raw, Generator, ImplicitBody};
use glam::{DVec2, DVec3};
use kangal_implicit::texture::{
    GrayImage, Mapping, Pattern, Region, Stand, Texture, TextureSpec, VoronoiCells,
};
use kangal_implicit::DistanceLeaf;
use serde::{Deserialize, Serialize};
use serde_json::{json, Value};
use std::sync::Arc;

/// The row of Image Texture's dialog that holds its image (an Edit row: the
/// image's name; `name|base64 PNG` or `data:image/png;base64,...` sets it).
pub const IMAGE_ROW: &str = "f_gt_image";

/// How a pattern stands on its faces, each a parameter once it was set: turned
/// about the normal, radians; an image there once, its middle along the two
/// ways of the face, mm; black standing out in place of white.
pub const PATTERN_TURN: &str = "Turn";
pub const ONCE: &str = "Once";
pub const MIDDLE: [&str; 2] = ["MiddleU", "MiddleV"];
pub const INVERTED: &str = "Inverted";

/// The leaf of a surface texture.
pub const TEXTURE_LEAF: &str = "tex0";
/// The leaf of a Voronoi fill's walls.
pub const VORONOI_LEAF: &str = "vor0";

impl ImplicitBody {
    /// A texture of `pattern` on faces of `input` (none chosen yet), its
    /// depth, cell, feature size (a part of the cell), border falloff and
    /// seed at their defaults.
    pub fn surface_texture(pattern: SurfacePattern, input: Option<FeatureId>) -> Self {
        Self::with(
            Generator::SurfaceTexture(pattern),
            input.into_iter().collect(),
            &[
                ("Depth", 0.4),
                ("Cell", 2.0),
                ("Size", 0.8),
                ("Falloff", 1.0),
                ("Seed", 1.0),
            ],
        )
    }

    /// Voronoi walls of `wall` between points one per cube of `cell`
    /// (placed by `seed`) inside `input`, with a skin of `skin`.
    pub fn voronoi_fill(
        input: Option<FeatureId>,
        cell: f64,
        wall: f64,
        seed: f64,
        skin: f64,
    ) -> Self {
        Self::with(
            Generator::VoronoiFill,
            input.into_iter().collect(),
            &[
                ("Cell", cell),
                ("Wall", wall),
                ("Seed", seed),
                ("Skin", skin),
            ],
        )
    }
}

/// The expression nodes of a surface texture: `max(in0 + tex0, in0 -
/// raise)`, the surface moved by the texture, held within the raise so it
/// stays bounded.
pub(crate) fn texture_nodes(pattern: SurfacePattern) -> Vec<Value> {
    let raise = if pattern.pattern().raised() {
        p("Depth")
    } else {
        json!(0.0)
    };
    vec![
        json!({"op": "leaf@1", "name": leaf_name(0)}),
        json!({"op": "leaf@1", "name": TEXTURE_LEAF}),
        json!({"op": "add@1", "a": 0, "b": 1}),
        json!({"op": "offset@1", "a": 0, "distance": raise}),
        json!({"op": "intersection@1", "a": 2, "b": 3}),
    ]
}

/// The preview cell of a surface texture, so that it is resolved: a sixth
/// of its cell, two thirds of its depth, within `diag` (a hundredth of
/// the box) and a twentieth of it. `None` for other generators.
pub(crate) fn texture_preview_cell(body: &ImplicitBody, diag: f64) -> Option<f64> {
    if !matches!(body.generator, Generator::SurfaceTexture(_)) {
        return None;
    }
    let get = |n: &str| body.param(n).filter(|v| v.is_finite() && *v > 0.0);
    let fine = [get("Cell").map(|c| c / 6.0), get("Depth").map(|d| d / 1.5)]
        .into_iter()
        .flatten()
        .fold(diag, f64::min);
    Some(fine.max(diag / 20.0).max(1e-4))
}

/// The patterns of Surface Texture (an image is Image Texture's).
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum SurfacePattern {
    #[default]
    KnurlDiamond,
    KnurlStraight,
    Dimples,
    Bumps,
    Grooves,
    Ribs,
    Voronoi,
    Image,
}

impl SurfacePattern {
    /// The patterns of the Surface Texture dialog, in its order.
    pub const ALL: [SurfacePattern; 7] = [
        SurfacePattern::KnurlDiamond,
        SurfacePattern::KnurlStraight,
        SurfacePattern::Dimples,
        SurfacePattern::Bumps,
        SurfacePattern::Grooves,
        SurfacePattern::Ribs,
        SurfacePattern::Voronoi,
    ];

    pub fn pattern(self) -> Pattern {
        match self {
            SurfacePattern::KnurlDiamond => Pattern::KnurlDiamond,
            SurfacePattern::KnurlStraight => Pattern::KnurlStraight,
            SurfacePattern::Dimples => Pattern::Dimples,
            SurfacePattern::Bumps => Pattern::Bumps,
            SurfacePattern::Grooves => Pattern::Grooves,
            SurfacePattern::Ribs => Pattern::Ribs,
            SurfacePattern::Voronoi => Pattern::Voronoi,
            SurfacePattern::Image => Pattern::Image,
        }
    }
}

/// How the faces get their texture coordinates.
#[derive(Clone, Copy, Debug, Default, PartialEq, Eq, Serialize, Deserialize)]
pub enum TextureMap {
    /// From the first textured face's own surface: round the axis of a
    /// cylinder or cone, across the normal of a plane.
    #[default]
    FaceUv,
    /// Projected along a direction (a plane's normal, a line; none: Z).
    Planar,
    /// Round an axis (a line, an axis, a plane's normal through its
    /// origin; none: the part's Z axis).
    Cylindrical,
}

impl TextureMap {
    pub const ALL: [TextureMap; 3] = [
        TextureMap::FaceUv,
        TextureMap::Planar,
        TextureMap::Cylindrical,
    ];
}

/// A grayscale picture kept in the part: its PNG file, base64.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct StoredImage {
    /// The file's name as it was loaded (for the dialog).
    pub name: String,
    /// The PNG bytes, base64 (RFC 4648, with padding).
    pub png: String,
}

impl StoredImage {
    pub fn new(name: &str, png: &[u8]) -> StoredImage {
        StoredImage {
            name: name.to_string(),
            png: base64_encode(png),
        }
    }

    /// The picture as gray values; a file that is no PNG: the reason.
    pub fn decode(&self) -> Result<GrayImage, String> {
        let bytes = base64_decode(&self.png).ok_or("the stored image is damaged")?;
        decode_png(&bytes)
    }
}

/// A PNG file as gray values in `[0, 1]` (luma; alpha ignored).
pub fn decode_png(bytes: &[u8]) -> Result<GrayImage, String> {
    let img = image::load_from_memory_with_format(bytes, image::ImageFormat::Png)
        .map_err(|e| format!("not a PNG image: {e}"))?;
    let g = img.to_luma16();
    let (w, h) = (g.width() as usize, g.height() as usize);
    if w * h > 4096 * 4096 {
        return Err(format!(
            "the image is too large ({w} x {h}; at most 4096 x 4096)"
        ));
    }
    let px = g.pixels().map(|p| f32::from(p.0[0]) / 65535.0).collect();
    GrayImage::new(w, h, px).ok_or_else(|| "the image is empty".to_string())
}

/// What a surface texture adds to the fill's data: its mapping and image.
#[derive(Clone, Debug, Default, PartialEq, Serialize, Deserialize)]
pub struct SurfaceMap {
    #[serde(default)]
    pub map: TextureMap,
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub image: Option<StoredImage>,
}

impl SurfaceMap {
    pub fn is_default(&self) -> bool {
        *self == SurfaceMap::default()
    }
}

const B64: &[u8; 64] = b"ABCDEFGHIJKLMNOPQRSTUVWXYZabcdefghijklmnopqrstuvwxyz0123456789+/";

pub fn base64_encode(bytes: &[u8]) -> String {
    let mut out = String::with_capacity(bytes.len().div_ceil(3) * 4);
    for c in bytes.chunks(3) {
        let n = (u32::from(c[0]) << 16)
            | (u32::from(*c.get(1).unwrap_or(&0)) << 8)
            | u32::from(*c.get(2).unwrap_or(&0));
        for i in 0..4 {
            if i <= c.len() {
                out.push(B64[(n >> (18 - 6 * i) & 63) as usize] as char);
            } else {
                out.push('=');
            }
        }
    }
    out
}

pub fn base64_decode(text: &str) -> Option<Vec<u8>> {
    let mut digit = [None; 256];
    for (v, b) in B64.iter().enumerate() {
        digit[usize::from(*b)] = Some(v as u32);
    }
    let mut out = Vec::with_capacity(text.len() / 4 * 3);
    let (mut acc, mut bits) = (0u32, 0);
    for ch in text.bytes() {
        if ch == b'=' {
            break;
        }
        if ch.is_ascii_whitespace() {
            continue;
        }
        let v = digit[usize::from(ch)]?;
        acc = (acc << 6) | v;
        bits += 6;
        if bits >= 8 {
            bits -= 8;
            out.push((acc >> bits) as u8);
            acc &= (1 << bits) - 1;
        }
    }
    Some(out)
}

/// The mean distance from the axis of points sampled on the edges of the
/// faces `chosen` of `body` (all faces when none is chosen).
fn mean_radius(body: &Body, chosen: &[bool], origin: DVec3, axis: DVec3) -> f64 {
    let s = &body.solid;
    let all = !chosen.iter().any(|&c| c);
    let (mut sum, mut n) = (0.0, 0usize);
    for (i, f) in s.faces.iter().enumerate() {
        if !all && !chosen.get(i).copied().unwrap_or(false) {
            continue;
        }
        for c in f.loops.iter().flatten() {
            let Some(e) = s.edges.get(c.edge) else {
                continue;
            };
            for k in 0..=8 {
                let t = e.t0 + (e.t1 - e.t0) * f64::from(k) / 8.0;
                let q = e.curve.eval(t) - origin;
                sum += (q - axis * q.dot(axis)).length();
                n += 1;
            }
        }
    }
    if n == 0 {
        1.0
    } else {
        sum / n as f64
    }
}

/// The texture leaf `tex0` of a surface texture over `body` (its B-rep
/// distance `solid`); `None` for a body known only as a field (no faces
/// can be chosen there: the texture covers all of it).
pub(crate) fn texture_leaf(
    doc: &Document,
    out: &Build,
    data: &ImplicitBody,
    pattern: SurfacePattern,
    input: Option<(
        Arc<kangal_kernel::solid_distance::SolidDistance>,
        &Arc<Body>,
    )>,
    field_bounds: Option<(DVec3, DVec3)>,
) -> Result<Arc<dyn DistanceLeaf>, Failure> {
    let get = |n: &str, d: f64| data.param(n).unwrap_or(d);
    let (cell, depth, size) = (get("Cell", 2.0), get("Depth", 0.4), get("Size", 0.8));
    if !(cell.is_finite() && cell > 0.0) {
        return Err("err_gt_texture_cell".into());
    }
    if !(depth.is_finite() && depth > 0.0) {
        return Err("err_gt_texture_depth".into());
    }
    let mut chosen = Vec::new();
    if let Some((_, body)) = &input {
        chosen = vec![false; body.solid.faces.len()];
        for face in &data.grading.faces {
            for i in body.resolve_faces(face).map_err(Failure::from)? {
                chosen[i] = true;
            }
        }
    } else if !data.grading.faces.is_empty() {
        return Err("err_gt_texture_faces".into());
    }
    let body = input.as_ref().map(|(_, b)| b.as_ref());
    let direction = match &data.grading.direction {
        None => None,
        Some(r) => {
            Some(crate::transformation::resolve(doc, out, body, None, r).map_err(Failure::from)?)
        }
    };
    let radius = |origin: DVec3, axis: DVec3| match body {
        Some(b) => mean_radius(b, &chosen, origin, axis),
        None => field_bounds.map_or(1.0, |(lo, hi)| {
            let q = 0.5 * (hi - lo);
            0.5 * (q - axis * q.dot(axis)).length() * std::f64::consts::SQRT_2
        }),
    };
    let mapping = match data.surface.map {
        TextureMap::FaceUv => {
            let (b, i) = body
                .zip(chosen.iter().position(|&c| c))
                .ok_or_else(|| Failure::from("err_gt_texture_uv"))?;
            match &b.solid.faces[i].surface {
                kangal_kernel::surface::Surface::Plane(p) => Mapping::Planar {
                    origin: p.origin,
                    normal: p.x.cross(p.y).normalize(),
                },
                kangal_kernel::surface::Surface::Cylinder(c) => Mapping::Cylindrical {
                    origin: c.frame.origin,
                    axis: c.frame.z,
                    radius: c.radius,
                },
                kangal_kernel::surface::Surface::Cone(c) => Mapping::Cylindrical {
                    origin: c.frame.origin,
                    axis: c.frame.z,
                    radius: radius(c.frame.origin, c.frame.z),
                },
                _ => return Err("err_gt_texture_uv".into()),
            }
        }
        TextureMap::Planar => {
            let (origin, normal) = match &direction {
                None => (DVec3::ZERO, DVec3::Z),
                Some(crate::transformation::Geometry::Plane(p)) => (p.origin, p.normal()),
                Some(g) => (
                    g.axis().map_or(DVec3::ZERO, |a| a.0),
                    g.direction()
                        .ok_or_else(|| Failure::from("err_gt_direction"))?,
                ),
            };
            Mapping::Planar {
                origin,
                normal: normal
                    .try_normalize()
                    .ok_or_else(|| Failure::from("err_gt_direction"))?,
            }
        }
        TextureMap::Cylindrical => {
            let (origin, axis) = match &direction {
                None => (DVec3::ZERO, DVec3::Z),
                Some(crate::transformation::Geometry::Plane(p)) => (p.origin, p.normal()),
                Some(g) => g
                    .axis()
                    .or_else(|| g.direction().map(|d| (DVec3::ZERO, d)))
                    .ok_or_else(|| Failure::from("err_gt_direction"))?,
            };
            let axis = axis
                .try_normalize()
                .ok_or_else(|| Failure::from("err_gt_direction"))?;
            Mapping::Cylindrical {
                origin,
                axis,
                radius: radius(origin, axis),
            }
        }
    };
    let image = if pattern == SurfacePattern::Image {
        let stored = data
            .surface
            .image
            .as_ref()
            .ok_or_else(|| Failure::from("err_gt_image_missing"))?;
        Some(Arc::new(
            stored.decode().map_err(|e| raw("err_gt_image", e))?,
        ))
    } else {
        None
    };
    let spec = TextureSpec {
        pattern: pattern.pattern(),
        mapping,
        cell,
        depth,
        size,
        seed: get("Seed", 1.0).max(0.0) as u64,
        image,
        stand: Stand {
            turn: get(PATTERN_TURN, 0.0),
            once: get(ONCE, 0.0) > 0.0,
            at: DVec2::new(get(MIDDLE[0], 0.0), get(MIDDLE[1], 0.0)),
            inverted: get(INVERTED, 0.0) > 0.0,
        },
    };
    let region = match input {
        Some((solid, _)) if chosen.iter().any(|&c| c) => Some(Region {
            solid,
            chosen,
            falloff: get("Falloff", 1.0).max(1e-3),
        }),
        _ => None,
    };
    Ok(Arc::new(Texture::new(TEXTURE_LEAF, spec, region)))
}

/// The leaf `vor0` of a Voronoi fill.
pub(crate) fn voronoi_leaf(data: &ImplicitBody) -> Result<Arc<dyn DistanceLeaf>, Failure> {
    let get = |n: &str, d: f64| data.param(n).unwrap_or(d);
    let (cell, wall) = (get("Cell", 10.0), get("Wall", 1.0));
    if !(cell.is_finite() && cell > 0.0 && wall.is_finite() && wall > 0.0 && wall < cell) {
        return Err("err_gt_voronoi_values".into());
    }
    Ok(Arc::new(VoronoiCells::new(
        VORONOI_LEAF,
        cell,
        wall,
        get("Seed", 1.0).max(0.0) as u64,
    )))
}

#[cfg(test)]
#[path = "surface_texture_tests.rs"]
mod tests;

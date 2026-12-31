// SPDX-License-Identifier: AGPL-3.0-or-later
//! A part of any form as it lies on the machine: a flat face looks up, or it
//! lies on it (docs/design/tool-paths-forms.md, "On the machine"). All places
//! are told from the zero of the program, Z out of the table.

use super::turned_table::{Side, TurnedTable};
use crate::build::{support_plane, Shape};
use crate::command::Cx;
use crate::naming::{FaceName, SubName, SubRef};
use crate::sketch::Support;
use glam::{DVec2, DVec3, Vec3Swizzles};
use kangal_kernel::tess_within::tessellate_within;
use kangal_paths::form::skin::Skin;

const SAG: f64 = 0.01;
const TRIANGLES: usize = 200_000;

pub struct Lying {
    /// What it was made from.
    pub shape: Shape,
    /// Its triangles with the face each lies on.
    triangles: Vec<([DVec3; 3], u32)>,
    pub skin: Skin,
    /// How far the triangles may be off, mm.
    pub sag: f64,
    /// The box around it; `hi.z` is 0.
    pub lo: DVec3,
    pub hi: DVec3,
    /// How a turned table stands for it.
    pub side: Option<Side>,
    /// The axes and the zero of the program, in the part.
    axes: [DVec3; 3],
    pub zero: DVec3,
}

impl Lying {
    /// The body of `face`; `down`: it lies on that face. `zero` is a place in
    /// [`super::clamped::ZEROS`]. A `table` that turns the part says where X is.
    pub fn new(
        cx: &Cx,
        face: &FaceName,
        down: bool,
        zero: usize,
        table: &TurnedTable,
    ) -> Result<Lying, &'static str> {
        let plane = support_plane(&cx.doc, &cx.build, &Support::Face(*face))
            .map_err(|_| "err_outline_not_flat")?;
        let shape = cx.build.shape(face.feature).ok_or("err_outline_none")?;
        let out = plane.normal().normalize_or_zero();
        let up = if down { -out } else { out };
        let side = table.side(up)?;
        let x = side.map_or(plane.x, |s| s.x);
        let axes = [x, up.cross(x), up];
        let (spans, _) =
            kangal_kernel::extents::along(&shape.solid, &axes).ok_or("err_tpa_shape")?;
        let from = axes.map(|a| plane.origin.dot(a));
        let lo = DVec3::from([0, 1, 2].map(|k| spans[k][0] - from[k]));
        let hi = DVec3::from([0, 1, 2].map(|k| spans[k][1] - from[k]));
        let zero = match zero {
            0 => lo.xy(),
            1 => (lo.xy() + hi.xy()) / 2.0,
            _ => DVec2::ZERO,
        }
        .extend(hi.z);
        let back = |d: DVec3| axes[0] * d.x + axes[1] * d.y + axes[2] * d.z;
        let place = |p: DVec3| {
            let d = p - plane.origin;
            DVec3::from(axes.map(|a| d.dot(a))) - zero
        };
        let near = tessellate_within(&shape.solid, SAG, TRIANGLES);
        let all = near.mesh.tris.iter();
        let triangles: Vec<_> = all.map(|t| (t.p.map(place), t.face)).collect();
        Ok(Lying {
            shape: shape.clone(),
            skin: Skin::new(triangles.iter().map(|t| t.0)),
            triangles,
            sag: near.sag,
            lo: lo - zero,
            hi: hi - zero,
            side,
            axes,
            zero: plane.origin + back(zero),
        })
    }

    /// The corners of its box, in the part.
    pub fn corners(&self) -> [DVec3; 8] {
        [0, 1, 2, 3, 4, 5, 6, 7].map(|k: usize| {
            let of = |i: usize| {
                if k >> i & 1 == 0 {
                    self.lo[i]
                } else {
                    self.hi[i]
                }
            };
            let along = |i: usize| self.axes[i] * of(i);
            self.zero + along(0) + along(1) + along(2)
        })
    }

    /// The named faces alone; `None`: one of them is not on the part.
    pub fn only(&self, names: &[SubName]) -> Option<Skin> {
        let face = |n: &SubName| match self.shape.resolve(n) {
            Ok(SubRef::Face(f)) => u32::try_from(f).ok(),
            _ => None,
        };
        let faces: Vec<u32> = names.iter().map(face).collect::<Option<_>>()?;
        let own = self.triangles.iter().filter(|t| faces.contains(&t.1));
        let skin = Skin::new(own.map(|t| t.0));
        (!skin.is_empty()).then_some(skin)
    }

    /// Still the shape there is?
    pub fn is_of(&self, cx: &Cx, face: &FaceName) -> bool {
        let now = cx.build.shape(face.feature);
        now.is_some_and(|s| Shape::ptr_eq(s, &self.shape))
    }
}

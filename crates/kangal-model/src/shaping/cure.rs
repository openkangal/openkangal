// SPDX-License-Identifier: AGPL-3.0-or-later
//! Deform to the tool of a part of plies: its bends opened by what they close
//! while the part cools and its resin shrinks (docs/design/composites.md,
//! "Corners that close").

use super::*;
use glam::DVec3;
use kangal_kernel::brep::{FaceId, Solid};
use kangal_kernel::closing::{changed, Change, ClosingError};
use kangal_kernel::tess::tessellate;
use serde::{Deserialize, Serialize};

/// How a stack of plies changes from the tool to the finished part, and the tool
/// from the room to the oven. Along the skin first, through its thickness second.
#[derive(Clone, Copy, Debug, Default, PartialEq, Serialize, Deserialize)]
#[serde(deny_unknown_fields)]
pub struct Cure {
    /// Growth of the laminate, millionths per kelvin.
    pub growth: [f64; 2],
    /// By how much the part cools, K.
    pub cooled: f64,
    /// How much the resin lets it shrink while it cures, per cent.
    pub shrink: [f64; 2],
    /// Growth of the tool, millionths per kelvin.
    pub tool: f64,
    /// By how much the tool gets warmer until the resin sets, K.
    pub warmed: f64,
    /// By how much a right angle was measured to close, radians, in place of what
    /// follows from the growth; 0: not measured.
    pub measured: f64,
}

pub(super) fn is_none(c: &Cure) -> bool {
    *c == Cure::default()
}

impl Cure {
    /// What the part does on the tool.
    fn part(&self) -> Change {
        let heat = self.growth.map(|g| -1e-6 * g * self.cooled);
        let own = Change::of(&[heat, self.shrink.map(|s| -0.01 * s)]);
        match self.measured == 0.0 {
            true => own,
            false => own.measured(self.measured),
        }
    }

    /// From the shape that is wanted to the cold tool, or, `back`, from a tool to
    /// what it gives.
    fn change(&self, back: bool) -> Change {
        let warm = 1.0 + 1e-6 * self.tool * self.warmed;
        match back {
            true => self.part().scaled(warm),
            false => self.part().inverse().scaled(1.0 / warm),
        }
    }

    /// How a right angle comes out of a tool of a right angle, and what the tool
    /// needs for one, degrees.
    pub fn right_angle(&self) -> [f64; 2] {
        let turn = self.part().turn;
        [90.0 * turn, 90.0 / turn]
    }
}

/// The face of `sheet` nearest to the middle of face `f` of `body`; without one
/// the largest face.
fn held(sheet: &Solid, from: Option<(&Solid, FaceId)>) -> Option<FaceId> {
    let middle = |t: &kangal_kernel::geom::Tri| (t.p[0] + t.p[1] + t.p[2]) / 3.0;
    let size = |t: &kangal_kernel::geom::Tri| (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).length();
    let mesh = tessellate(sheet);
    if let Some((body, face)) = from {
        let own = tessellate(body);
        let own = own.tris.iter().filter(|t| t.face as usize == face);
        let at: DVec3 = middle(own.max_by(|a, b| size(a).total_cmp(&size(b)))?);
        let near = |t: &&kangal_kernel::geom::Tri| {
            let (_, foot) = sheet.faces[t.face as usize].surface.closest(at);
            // On its surface, and then the triangle next to it.
            (foot.distance(at) > 1e-4, middle(t).distance(at))
        };
        let tris = mesh.tris.iter();
        let best = tris.min_by(|a, b| {
            let (x, y) = (near(a), near(b));
            x.0.cmp(&y.0).then(x.1.total_cmp(&y.1))
        })?;
        return Some(best.face as usize);
    }
    let mut sizes = vec![0.0; sheet.faces.len()];
    for t in &mesh.tris {
        sizes[t.face as usize] += size(t);
    }
    (0..sizes.len()).max_by(|a, b| sizes[*a].total_cmp(&sizes[*b]))
}

/// The element of `def` as its tool, or as what a tool of its shape gives.
pub(super) fn cure(
    doc: &Document,
    built: &Build,
    def: &Deform,
    sheet: &Solid,
    body_of: BodyOf,
) -> Result<Solid, Failure> {
    if sheet.faces.is_empty() {
        return Err("err_cure_surface".into());
    }
    let mut geo = Geo::default();
    if let Some(r) = &def.base {
        wf::gather(doc, built, body_of, r, &mut geo)?;
        if geo.faces.len() != 1 {
            return Err("err_cure_held".into());
        }
    }
    let from = geo.faces.first().map(|(b, f)| (&b.solid, *f));
    let held = held(sheet, from).ok_or("err_cure_held")?;
    changed(sheet, &def.cure.change(def.reversed), held).map_err(|e| match e {
        ClosingError::BadValue => "err_deform_value".into(),
        ClosingError::Shape { .. } => "err_cure_shape".into(),
        ClosingError::NotFree { .. } => "err_cure_not_free".into(),
        e => with("err_gsd_failed", e.to_string()),
    })
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! The skins the borders of an edited surface join, and whether they still do
//! (docs/design/freeform-core.md §12).

use crate::command::{number_text, Cx};
use crate::doc::FeatureId;
use crate::freeform::{
    self as ff, Input, ANGLE_TOLERANCE, CURVATURE_TOLERANCE, GAP_TOLERANCE, MOST_HELD,
};
use crate::i18n::{tr, Lang};
use glam::{DVec2, DVec3};
use kangal_kernel::brep::BodyKind;
use kangal_kernel::bspline::{BsplineSurface, Continuity, Side};

const SIDES: [Side; 4] = [Side::UMin, Side::UMax, Side::VMin, Side::VMax];
const SIDE_WORDS: [&str; 4] = ["ff_side_u0", "ff_side_u1", "ff_side_v0", "ff_side_v1"];
const LEVEL_WORDS: [&str; 3] = ["ff_joint_met", "ff_joint_tangent", "ff_joint_bend"];

/// Where a border is compared with the edges of a skin.
const PLACES: usize = 5;

/// A border of the surface that joins another skin.
#[derive(Clone, Debug)]
pub(super) struct Joint {
    /// 0 and 1: the first and last row of the first direction; 2 and 3 of the
    /// second.
    pub side: usize,
    name: String,
    skin: BsplineSurface,
    /// 0 met, 1 tangent, 2 with one bend.
    level: usize,
    was: Continuity,
}

/// How well a joint is made: none when it gapes.
fn level(c: &Continuity) -> Option<usize> {
    if c.gap.value > GAP_TOLERANCE {
        None
    } else if c.angle.value > ANGLE_TOLERANCE {
        Some(0)
    } else if c.curvature.value > CURVATURE_TOLERANCE {
        Some(1)
    } else {
        Some(2)
    }
}

impl Joint {
    /// The rows that must stay for the joint to stay.
    pub fn rows(&self) -> u32 {
        (self.level as u32 + 1).min(MOST_HELD)
    }

    /// What the joint is with `now` in the place of the surface, when that is
    /// worse than it was.
    fn lost(&self, now: &BsplineSurface) -> Option<Result<Continuity, ()>> {
        match ff::surface_continuity(&self.skin, now, SIDES[self.side]) {
            Ok(c) => (level(&c).is_none_or(|l| l < self.level)).then_some(Ok(c)),
            Err(_) => Some(Err(())),
        }
    }

    /// The fault in words: which border, what it was, what it is now and how
    /// many rows to hold.
    pub fn told(&self, now: &BsplineSurface, lang: Lang) -> Option<String> {
        let reading = |c: &Continuity| {
            if c.gap.value > GAP_TOLERANCE {
                format!("{} mm", number_text(c.gap.value, 4))
            } else if c.angle.value > ANGLE_TOLERANCE || self.level < 2 {
                format!("{}°", number_text(c.angle.value.to_degrees(), 2))
            } else {
                format!("{} %", number_text(c.curvature.value * 100.0, 1))
            }
        };
        let after = match self.lost(now)? {
            Ok(c) => reading(&c),
            Err(()) => "?".into(),
        };
        let words = tr(lang, "ff_joint_lost");
        Some(
            words
                .replace("{side}", tr(lang, SIDE_WORDS[self.side]))
                .replace("{level}", tr(lang, LEVEL_WORDS[self.level]))
                .replace("{name}", &self.name)
                .replace("{was}", &reading(&self.was))
                .replace("{now}", &after)
                .replace("{rows}", &self.rows().to_string()),
        )
    }
}

/// The joints of `input`, the surface of feature `owner`, with the shown skins
/// of the document. What is made from the feature being edited (`editing`) and
/// what the surface itself is made from are no neighbours.
pub(super) fn joints(
    cx: &Cx,
    input: &Input,
    owner: FeatureId,
    editing: Option<FeatureId>,
) -> Vec<Joint> {
    let Input::Surface(s, true) = input else {
        return Vec::new();
    };
    let borders: Vec<Option<Vec<DVec3>>> = SIDES
        .iter()
        .map(|&side| {
            let c = ff::side_curve(s, side)?;
            let [a, b] = c.domain();
            let at = |k: usize| c.eval(a + (b - a) * k as f64 / (PLACES - 1) as f64);
            Some((0..PLACES).map(at).collect())
        })
        .collect();
    let [[u0, u1], [v0, v1]] = s.domain();
    let middle = s.eval(DVec2::new(0.5 * (u0 + u1), 0.5 * (v0 + v1)));
    let mut out = Vec::new();
    for f in &cx.doc.state.features {
        let away = f.hidden || !f.kind.is_geometry_feature() || f.id == owner;
        let own = editing.is_some_and(|me| f.id == me || cx.doc.is_downstream(f.id, me));
        if away || own || cx.doc.is_downstream(owner, f.id) {
            continue;
        }
        let Some(body) = cx.build.body(f.id) else {
            continue;
        };
        let solid = &body.solid;
        if solid.kind() != Some(BodyKind::Sheet) {
            continue;
        }
        for (side, border) in borders.iter().enumerate() {
            let Some(border) = border else { continue };
            // Which places of the border every edge runs through.
            let through: Vec<[bool; PLACES]> = (solid.edges.iter())
                .map(|e| {
                    std::array::from_fn(|k| {
                        let t = e.curve.project_in(border[k], e.t0, e.t1);
                        e.curve.eval(t).distance(border[k]) <= GAP_TOLERANCE
                    })
                })
                .collect();
            for (k, face) in solid.faces.iter().enumerate() {
                let met = (0..PLACES)
                    .all(|p| (face.loops.iter().flatten()).any(|ce| through[ce.edge][p]));
                if !met {
                    continue;
                }
                let Ok(skin) = ff::face_surface(solid, k) else {
                    continue;
                };
                // The same skin once more, not one beside it.
                if skin.eval(skin.project(middle)).distance(middle) <= GAP_TOLERANCE {
                    continue;
                }
                let Ok(was) = ff::surface_continuity(&skin, s, SIDES[side]) else {
                    continue;
                };
                if let Some(level) = level(&was) {
                    out.push(Joint {
                        side,
                        name: f.name.clone(),
                        skin,
                        level,
                        was,
                    });
                }
            }
        }
    }
    out
}

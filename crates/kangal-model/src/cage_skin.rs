// SPDX-License-Identifier: AGPL-3.0-or-later
//! Cage Skin (docs/design/cage.md): a smooth surface shaped by pulling the
//! faces, edges and points of a coarse cage. The part keeps the cage as it
//! stands, not the moves that led to it.

use crate::body::{Body, Detail, Failure};
use crate::build::Build;
use crate::doc::{Document, FeatureId, Reference};
use crate::naming::{FaceName, Instance, Role};
use crate::sketch::ElementId;
use crate::wireframe::{self as wf, BodyOf};
use glam::DVec3;
pub use kangal_cage::*;
use kangal_kernel::curve::Curve;
use kangal_kernel::geom::Plane;
use serde::{Deserialize, Serialize};

/// Points of a border this near the mirror plane, as a part of the size of the
/// cage, are on it.
const ON_PLANE: f64 = 0.01;
/// Rings of patches round an odd corner when nothing else is said.
pub const ROUNDS: usize = 3;

#[derive(Clone, Debug, PartialEq, Serialize, Deserialize)]
pub struct CageSkin {
    pub cage: Cage,
    /// The other half is the picture of the cage behind this plane.
    #[serde(default, skip_serializing_if = "Option::is_none")]
    pub mirror: Option<Reference>,
    /// A sharp line where the halves meet.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub sharp_middle: bool,
    /// Rings of ever smaller patches round each corner where other than four
    /// edges meet.
    #[serde(default = "usual", skip_serializing_if = "is_usual")]
    pub rounds: usize,
    /// The skin goes through the points of the cage instead of within them.
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub through: bool,
}

fn usual() -> usize {
    ROUNDS
}

fn is_usual(n: &usize) -> bool {
    *n == ROUNDS
}

impl CageSkin {
    pub fn of(cage: Cage) -> CageSkin {
        CageSkin {
            cage,
            mirror: None,
            sharp_middle: false,
            rounds: ROUNDS,
            through: false,
        }
    }

    /// Moves points of the cage; those of its border on the mirror plane stay
    /// in it.
    pub fn move_points(&mut self, plane: Option<&Plane>, moves: &[(usize, DVec3)]) {
        let held = plane.map(|p| (p, self.cage.border(), near(&self.cage)));
        for (k, by) in moves {
            let Some(at) = self.cage.points.get_mut(*k) else {
                continue;
            };
            let mut by = *by;
            if let Some((p, border, near)) = &held {
                let n = p.normal();
                if border.contains(&(*k as u32)) && (*at - p.origin).dot(n).abs() <= *near {
                    by -= n * by.dot(n);
                }
            }
            *at += by;
        }
    }

    pub fn references(&self) -> impl Iterator<Item = &Reference> {
        self.mirror.iter()
    }

    pub fn references_mut(&mut self) -> impl Iterator<Item = &mut Reference> {
        self.mirror.iter_mut()
    }
}

impl Default for CageSkin {
    /// A box of 100 mm, two faces along each side.
    fn default() -> CageSkin {
        let cage = block(DVec3::ZERO, DVec3::splat(100.0), [2; 3]);
        CageSkin::of(cage.unwrap_or_default())
    }
}

/// How near the mirror plane is on it.
fn near(cage: &Cage) -> f64 {
    let first = cage.points.first().copied().unwrap_or_default();
    let far = cage.points.iter().map(|q| q.distance(first));
    ON_PLANE * far.fold(0.0, f64::max)
}

/// Why there is no skin, in words.
pub fn failure(e: CageError) -> Failure {
    let with = |key, text: String| Failure {
        key,
        detail: Some(Detail::raw(text)),
    };
    match e {
        CageError::Empty => "err_cage_empty".into(),
        CageError::BadValue => "err_cage_value".into(),
        CageError::Face(k) => with("err_cage_face", format!("{}", k + 1)),
        CageError::Edge([a, b]) => with("err_cage_edge", format!("{}-{}", a + 1, b + 1)),
        CageError::Point(p) => with("err_cage_point", format!("{}", p + 1)),
        CageError::NoWay => "err_cage_no_way".into(),
        CageError::Loop => "err_cage_loop".into(),
        CageError::Crossing => "err_cage_crossing".into(),
        CageError::Across => "err_cage_across".into(),
        CageError::TooFine => "err_cage_fine".into(),
        CageError::NotThrough => "err_cage_through".into(),
        CageError::Sheet(why) => with("err_gsd_failed", why),
    }
}

/// The mirror plane.
pub fn mirror_plane(
    doc: &Document,
    built: &Build,
    def: &CageSkin,
    body_of: BodyOf,
) -> Result<Option<Plane>, Failure> {
    let plane = def
        .mirror
        .as_ref()
        .map(|r| wf::plane(doc, built, body_of, r));
    plane.transpose()
}

/// The cage the skin is of: the picture added, the points moved out until the
/// skin goes through them where that is asked for.
pub fn whole_cage(
    doc: &Document,
    built: &Build,
    def: &CageSkin,
    body_of: BodyOf,
) -> Result<Cage, Failure> {
    let mut cage = def.cage.clone();
    if let Some(p) = mirror_plane(doc, built, def, body_of)? {
        let near = near(&cage);
        cage = mirrored(&cage, p.origin, p.normal(), near, def.sharp_middle).map_err(failure)?;
    }
    if def.through {
        cage = through_points(&cage).map_err(failure)?;
    }
    Ok(cage)
}

/// The skin of `def` and what is to be known of it. A face is named after the
/// face of the cage it is of, so a pulled point keeps the picks of others.
pub fn cage_skin_told(
    doc: &Document,
    built: &Build,
    def: &CageSkin,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<(Body, Skin), Failure> {
    let cage = whole_cage(doc, built, def, body_of)?;
    let made = skin(&cage, def.rounds).map_err(failure)?;
    let own = def.cage.faces.len() as u32;
    let names = (made.owners.iter())
        .map(|&[owner, piece]| FaceName {
            feature,
            role: Role::Side,
            element: ElementId(owner % own + 1),
            piece,
            // The faces of the picture as those of a copy.
            instance: (owner >= own).then_some(Instance {
                of: feature,
                number: 2,
            }),
            seen: None,
        })
        .collect();
    Ok((Body::new(made.sheet.clone(), names), made))
}

/// The sheet of `def`, closed where its cage is: Close Surface makes it a body.
pub fn cage_skin(
    doc: &Document,
    built: &Build,
    def: &CageSkin,
    feature: FeatureId,
    body_of: BodyOf,
) -> Result<Body, Failure> {
    cage_skin_told(doc, built, def, feature, body_of).map(|made| made.0)
}

/// The corners of a closed outline of straight lines, in its order.
pub fn outline_corners(
    doc: &Document,
    built: &Build,
    r: &Reference,
    body_of: BodyOf,
) -> Result<Vec<DVec3>, Failure> {
    let mut geo = wf::Geo::default();
    wf::gather(doc, built, body_of, r, &mut geo)?;
    let mut lines: Vec<[DVec3; 2]> = Vec::new();
    for (c, [a, b]) in &geo.curves {
        if !matches!(c, Curve::Line(_)) {
            return Err("err_cage_outline".into());
        }
        lines.push([c.eval(*a), c.eval(*b)]);
    }
    let mut out = match lines.pop() {
        Some([a, b]) => vec![a, b],
        None => return Err("err_cage_outline".into()),
    };
    let near = |a: DVec3, b: DVec3| a.distance(b) < 1e-4;
    while !lines.is_empty() {
        let end = out[out.len() - 1];
        let next = lines
            .iter()
            .position(|l| near(l[0], end) || near(l[1], end));
        let [a, b] = lines.remove(next.ok_or("err_cage_outline")?);
        out.push(if near(a, end) { b } else { a });
    }
    let last = out.pop();
    if out.len() < 3 || !last.is_some_and(|p| near(p, out[0])) {
        return Err("err_cage_outline".into());
    }
    Ok(out)
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn faces_are_named_after_the_cage() {
        let doc = Document::new();
        let built = Build::default();
        let none = |_: FeatureId| None;
        let mut def = CageSkin::default();
        let id = FeatureId(9);
        let (body, told) = cage_skin_told(&doc, &built, &def, id, &none).unwrap();
        assert!(told.sheet.free_edges().is_empty());
        assert_eq!(told.odd.len(), 8);
        let before = body.faces.clone();
        // Another shape of the same cage has the same names.
        def.cage.points[0] *= 1.3;
        let (body, _) = cage_skin_told(&doc, &built, &def, id, &none).unwrap();
        assert_eq!(body.faces, before);
        let all: std::collections::HashSet<_> = before.iter().collect();
        assert_eq!(all.len(), before.len());
    }

    #[test]
    fn a_plain_cage_is_stored_without_its_defaults() {
        let def = CageSkin::default();
        let text = serde_json::to_string(&def).unwrap();
        assert!(!text.contains("rounds") && !text.contains("creases"));
        assert_eq!(serde_json::from_str::<CageSkin>(&text).unwrap(), def);
    }
}

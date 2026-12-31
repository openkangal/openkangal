// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the user asks of single faces when the way up is chosen
//! (docs/design/additive.md, "Wishes about faces"): faces that lie on the
//! plate, faces that stay clean, faces whose steps count more, and a pull
//! that must not part the layers.

use super::orient::Way;
use crate::part::Part;
use glam::DVec3;
use kangal_kernel::brep::FaceId;
use kangal_kernel::surface::Surface;

/// Faces that lie on the plate together may differ by so much, radians.
const ALIKE: f64 = 0.1 * std::f64::consts::PI / 180.0;
/// How far a face may lie above the lowest point and still be on the plate,
/// mm.
const BED: f64 = 0.02;

#[derive(Clone, Debug, Default, PartialEq)]
pub struct Wishes {
    /// They lie on the plate: one way is left.
    pub down: Vec<FaceId>,
    /// No support holds or touches them, and they do not lie on the plate.
    pub clean: Vec<FaceId>,
    /// The steps on them count by `fine_weight` besides those of the skin.
    pub fine: Vec<FaceId>,
    pub fine_weight: f64,
    /// The main pull on the part: layers part easily.
    pub pull: Option<DVec3>,
    pub pull_weight: f64,
}

/// Why no way puts the faces asked for on the plate.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum NotDown {
    /// It is not flat.
    Curved(FaceId),
    /// The two do not lie in one plane.
    Apart(FaceId, FaceId),
    /// Something of the part stands out below it.
    NotLowest(FaceId),
}

/// What speaks against a way up, with its area in mm².
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Against {
    /// A clean face hangs and would be held.
    Held(FaceId, f64),
    /// Supports would stand on a clean face.
    StoodOn(FaceId, f64),
    /// A clean face is the one it stands on.
    OnPlate(FaceId, f64),
}

impl Against {
    pub fn face(&self) -> FaceId {
        match *self {
            Against::Held(f, _) | Against::StoodOn(f, _) | Against::OnPlate(f, _) => f,
        }
    }

    pub fn area(&self) -> f64 {
        match *self {
            Against::Held(_, a) | Against::StoodOn(_, a) | Against::OnPlate(_, a) => a,
        }
    }
}

impl Wishes {
    /// The one way up that is left when faces are to lie on the plate.
    pub fn forced(&self, part: &Part) -> Result<Option<DVec3>, NotDown> {
        let mut up: Option<(FaceId, DVec3, f64)> = None;
        for &f in &self.down {
            let flat = part
                .solid
                .faces
                .get(f)
                .is_some_and(|x| matches!(x.surface, Surface::Plane(_)));
            let spot = flat.then(|| part.on(f).first()).flatten();
            let spot = spot.ok_or(NotDown::Curved(f))?;
            let own = -spot.n;
            let height = spot.p.dot(own);
            match up {
                None => up = Some((f, own, height)),
                Some((first, u, h)) => {
                    let turned = u.angle_between(own) > ALIKE;
                    if turned || (spot.p.dot(u) - h).abs() > BED {
                        return Err(NotDown::Apart(first, f));
                    }
                }
            }
        }
        let Some((face, up, height)) = up else {
            return Ok(None);
        };
        let low = part.spans(&[up])[0][0];
        if height - low > BED {
            return Err(NotDown::NotLowest(face));
        }
        Ok(Some(up))
    }

    /// What speaks against `way`, one row for a face and a reason.
    pub fn against(&self, way: &Way) -> Vec<Against> {
        let mut out = Vec::new();
        for &f in &self.clean {
            let sum = |all: &[(FaceId, f64)]| -> f64 {
                all.iter().filter(|a| a.0 == f).map(|a| a.1).sum()
            };
            let held: f64 = (way.hanging.hanging.iter())
                .filter(|h| h.face == f)
                .map(|h| h.area)
                .sum();
            let all = [
                Against::Held(f, held),
                Against::StoodOn(f, sum(&way.hanging.on)),
                Against::OnPlate(f, sum(&way.hanging.laid)),
            ];
            out.extend(all.into_iter().filter(|a| a.area() > 0.0));
        }
        out
    }

    /// What the wishes that only weigh add to the score, for steps `layer`
    /// high.
    pub(super) fn score(&self, part: &Part, up: DVec3, layer: f64) -> f64 {
        let (mut sum, mut whole) = (0.0, 0.0);
        for s in self.fine.iter().flat_map(|f| part.on(*f)) {
            let slope = s.n.dot(up).abs();
            whole += s.area;
            if slope < 0.99999 {
                sum += s.area * slope * layer;
            }
        }
        let steps = match whole > 0.0 {
            true => sum / whole / layer.max(f64::MIN_POSITIVE),
            false => 0.0,
        };
        let pull = self.pull.and_then(DVec3::try_normalize);
        let pull = pull.map_or(0.0, |t| t.dot(up).abs());
        self.fine_weight * steps + self.pull_weight * pull
    }
}

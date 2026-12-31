// SPDX-License-Identifier: AGPL-3.0-or-later
//! Moulding and pressure die casting (docs/design/manufacturability.md,
//! "Moulding and casting"): draft, undercuts, the parting line, even walls,
//! heaps of material, ribs.

pub mod release;
pub mod walls;

pub use release::{best, release, Half, Release};
pub use walls::Rib;

use crate::finding::{sorted, Change, Finding, Place, Rule, Weight};
pub(crate) use crate::machining::distinct;
use crate::part::{Fold, Part};
use crate::shop::{MouldLimits, Moulding, Shop, Unit};
use crate::walls::{nearer, through};
use glam::DVec3;
use kangal_kernel::brep::{EdgeId, FaceId};
use kangal_kernel::surface::Surface;

/// What moulding a part comes to.
#[derive(Clone, Debug)]
pub struct Moulded {
    pub findings: Vec<Finding>,
    pub release: Release,
    pub parting: Vec<EdgeId>,
    /// The usual wall; `None` for a part without walls.
    pub wall: Option<f64>,
    pub ribs: Vec<Rib>,
}

impl Moulded {
    /// Undercuts that need a slide each: hidden faces that hang together.
    pub fn slides(&self, part: &Part) -> usize {
        let hidden = |f: FaceId| self.release.halves[f] == Half::None;
        let mut left: Vec<FaceId> = (0..self.release.halves.len())
            .filter(|f| hidden(*f))
            .collect();
        let mut count = 0;
        while let Some(first) = left.pop() {
            count += 1;
            let mut stack = vec![first];
            while let Some(f) = stack.pop() {
                let beside = part.joints.iter().filter(|j| j.faces.contains(&f));
                for other in beside.flat_map(|j| j.faces) {
                    if let Some(at) = left.iter().position(|l| *l == other) {
                        stack.push(left.swap_remove(at));
                    }
                }
            }
        }
        count
    }
}

pub fn check(part: &Part, shop: &Shop, kind: Moulding, pull: DVec3) -> Moulded {
    let limits = MouldLimits::of(shop, kind);
    let release = release(part, pull.normalize_or(DVec3::Z));
    let mut findings = undercuts(part, &release);
    findings.extend(draft(part, &release, limits.draft));
    let through = through(part);
    let [least, most] = limits.wall;
    for b in nearer(part, &through, least) {
        let place = Place::faces(distinct(&b.faces), b.at);
        let values = [b.least, least];
        let thin = Finding::new(Rule::ThinWall, Weight::Cannot, place, values, Unit::Length);
        findings.push(thin.with(Change::Thicken {
            faces: vec![b.faces[0]],
            by: least - b.least,
        }));
    }
    let usual = walls::usual(part, &through);
    let mut ribs = Vec::new();
    if let Some(usual) = usual {
        ribs = walls::ribs(part, &through, usual);
        findings.extend(walls::uneven(part, &through, &limits, usual, &ribs));
        findings.extend(walls::check_ribs(&ribs, &limits));
        findings.extend(walls::thick_spots(part, &limits, usual));
        if usual > most {
            let place = Place::faces(Vec::new(), 0.5 * (part.lo + part.hi));
            let values = [usual, most];
            let rule = Rule::UnevenWall;
            findings.push(Finding::new(
                rule,
                Weight::Costly,
                place,
                values,
                Unit::Length,
            ));
        }
    }
    Moulded {
        findings: sorted(findings),
        parting: release.parting(part),
        release,
        wall: usual,
        ribs,
    }
}

fn undercuts(part: &Part, release: &Release) -> Vec<Finding> {
    let hidden = (0..part.solid.faces.len()).filter(|f| release.halves[*f] == Half::None);
    hidden
        .map(|f| {
            Finding::new(
                Rule::Undercut,
                Weight::Cannot,
                Place::faces(vec![f], part.middle(f)),
                [100.0 * release.hidden[f], 0.0],
                Unit::Percent,
            )
        })
        .collect()
}

/// Faces that lean less than the draft: those of one half held at the same
/// face are one finding, as one command leans them together.
fn draft(part: &Part, release: &Release, limit: f64) -> Vec<Finding> {
    let mut found: Vec<Finding> = Vec::new();
    for face in 0..part.solid.faces.len() {
        let half = release.halves[face];
        if half == Half::None {
            continue;
        }
        let pull = match half {
            Half::Lower => -release.pull,
            _ => release.pull,
        };
        // The part of the face that leans too little; a rounded edge passes
        // through every angle on a narrow strip.
        let steep = |s: &&crate::part::Spot| s.n.dot(pull).abs().asin() < limit - 1e-6;
        let spots = part.on(face);
        let area: f64 = spots.iter().filter(steep).map(|s| s.area).sum();
        if area < 0.5 * part.area(face) {
            continue;
        }
        let lean = |s: &crate::part::Spot| s.n.dot(pull).asin();
        let least = spots.iter().map(lean).fold(f64::INFINITY, f64::min);
        let place = Place::faces(vec![face], part.middle(face));
        let values = [least.max(0.0), limit];
        let mut f = Finding::new(Rule::NoDraft, Weight::Costly, place, values, Unit::Angle);
        let own = &part.solid.faces[face].surface;
        // Draft Angle leans flat and round walls.
        if matches!(
            own,
            Surface::Plane(_) | Surface::Cylinder(_) | Surface::Cone(_)
        ) {
            f.change = neutral(part, face, pull).map(|neutral| Change::Draft {
                faces: vec![face],
                angle: limit,
                neutral,
                pull,
            });
        }
        match found.iter_mut().find(|o| one_draft(o, &f)) {
            Some(o) => {
                o.place.faces.push(face);
                if let Some(Change::Draft { faces, .. }) = &mut o.change {
                    faces.push(face);
                }
            }
            None => found.push(f),
        }
    }
    found
}

fn one_draft(a: &Finding, b: &Finding) -> bool {
    if (a.value - b.value).abs() > 1e-6 {
        return false;
    }
    let of = |f: &Finding| match &f.change {
        Some(Change::Draft { neutral, pull, .. }) => Some((*neutral, *pull)),
        _ => None,
    };
    match (of(a), of(b)) {
        (Some(a), Some(b)) => a.0 == b.0 && a.1.dot(b.1) > 0.9999,
        _ => false,
    }
}

/// The flat face square to the pull that `face` is held at: beside it, the
/// one it leaves last, else the largest.
fn neutral(part: &Part, face: FaceId, pull: DVec3) -> Option<FaceId> {
    let square = |f: &FaceId| {
        let shape = &part.solid.faces[*f];
        matches!(&shape.surface, Surface::Plane(p) if p.normal().dot(pull).abs() > 0.99999)
    };
    let folds = [Fold::Concave, Fold::Convex, Fold::Smooth];
    let beside = folds.into_iter().flat_map(|k| part.beside(face, k));
    let height = |f: &FaceId| part.reach(*f, pull)[0];
    let low = beside
        .filter(&square)
        .min_by(|a, b| height(a).total_cmp(&height(b)));
    low.or_else(|| {
        let all = (0..part.solid.faces.len()).filter(&square);
        all.max_by(|a, b| part.area(*a).total_cmp(&part.area(*b)))
    })
}

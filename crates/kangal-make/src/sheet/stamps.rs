// SPDX-License-Identifier: AGPL-3.0-or-later
//! Stamps against the shop (docs/design/sheetmetal-stamps.md, "The check"):
//! how near they come to what the punch would hit, and how far their metal is
//! stretched. Both values are the shop's own; until it gives them nothing is
//! said.

use super::{between, rings, SAME};
use crate::finding::{Finding, Place, Rule, Weight};
use crate::shop::{Limit, Shop, Unit};
use glam::DVec2;
use kangal_kernel::brep::Solid;
use kangal_kernel::sheet::SheetPart;

/// How near two outlines come.
fn apart(a: &[DVec2], b: &[DVec2]) -> f64 {
    let sides = b.iter().zip(b.iter().cycle().skip(1));
    sides
        .map(|(p, q)| between(a, [*p, *q]))
        .fold(f64::INFINITY, f64::min)
}

/// The lines the cutter goes along for stamps, in flat measures.
pub(super) fn slits(sheet: &SheetPart) -> impl Iterator<Item = &[DVec2; 2]> {
    let stamps = sheet.walls.iter().flat_map(|w| &w.stamps);
    stamps.flat_map(|s| s.slits())
}

pub(super) fn check(sheet: &SheetPart, solid: &Solid, shop: &Shop) -> Vec<Finding> {
    let room = shop.get(Limit::SheetStampRoom) * sheet.params.thickness;
    let most = shop.get(Limit::SheetStretch);
    let mut found = Vec::new();
    if room <= 0.0 && most <= 0.0 {
        return found;
    }
    let faces = sheet.stamp_faces(solid);
    for (w, wall) in sheet.walls.iter().enumerate() {
        for (n, stamp) in wall.stamps.iter().enumerate() {
            let own = faces.iter().filter(|f| (f.1, f.2) == (w, n));
            let place = Place::faces(
                own.map(|f| f.0).collect(),
                wall.plane.point(stamp.centre, sheet.offset),
            );
            let ring = stamp.outline().outline();
            let others = wall.stamps.iter().enumerate().filter(|(k, _)| *k != n);
            let mut near = vec![wall.region.outer.outline()];
            near.extend(rings(wall));
            near.extend(others.map(|(_, s)| s.outline().outline()));
            let least = near.iter().map(|o| apart(&ring, o));
            let least = least.fold(f64::INFINITY, f64::min);
            if least < room - SAME {
                let values = [least, room];
                let rule = Rule::StampNear;
                found.push(Finding::new(
                    rule,
                    Weight::Costly,
                    place.clone(),
                    values,
                    Unit::Length,
                ));
            }
            let stretch = 100.0 * stamp.stretch;
            if most > 0.0 && stretch > most + SAME {
                let values = [stretch, most];
                let rule = Rule::DeepStamp;
                found.push(Finding::new(
                    rule,
                    Weight::Cannot,
                    place,
                    values,
                    Unit::Percent,
                ));
            }
        }
    }
    found
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! The assembly the tests of several bodies work on
//! (docs/design/analysis-bodies.md): two flanges of 100 by 100 by 12 on each
//! other, an L bracket on the upper one, and four M8 bolts from below: loose
//! in the holes of 9 mm of the lower flange, held in those of 8 mm of the
//! upper one. All in steel.

use crate::command::FieldValue;
use crate::common::products::{bolt, bracket, circle, pad, product_of, rectangle};
use crate::common::studies::begin_with_static_case;
use crate::doc::FeatureId;
use crate::naming::SubRef;
use crate::product::ComponentId;
use crate::session::Session;
use crate::static_case_tests::{accepted, choose_steel};
use crate::workspace::Workspace;
use glam::{DVec2, DVec3};
use kangal_kernel::brep::Face;
use kangal_kernel::measure::{closest, Target};

/// Where the bolts stand, mm.
pub(super) const BOLTS: [(f64, f64); 4] =
    [(-35.0, -35.0), (35.0, -35.0), (35.0, 35.0), (-35.0, 35.0)];

fn flange(s: &mut Session, hole: f64) {
    let draw = |s: &mut Session| {
        rectangle(DVec2::splat(-50.0), DVec2::splat(50.0))(s);
        for (x, y) in BOLTS {
            circle(DVec2::new(x, y), hole / 2.0)(s);
        }
    };
    pad(s, false, draw, 12.0);
    steel(s);
}

/// Steel for the active part.
pub(super) fn steel(s: &mut Session) {
    s.click_empty();
    assert!(s.run("apply_material"));
    choose_steel(s);
}

/// A flange with loose holes.
pub(super) fn lower(s: &mut Session) {
    flange(s, 9.0);
}

fn upper(s: &mut Session) {
    flange(s, 8.0);
}

fn steel_bracket(s: &mut Session) {
    bracket(s);
    steel(s);
}

fn steel_bolt(s: &mut Session) {
    bolt(s);
    steel(s);
}

/// The product, active, and its components: lower and upper flange,
/// bracket, four bolts.
pub(super) fn bolted_product() -> (Workspace, Vec<ComponentId>) {
    let bolt = "/work/parts/Bolt.kpart";
    let at = BOLTS.map(|(x, y)| DVec3::new(x, y, -6.0));
    let mut places = vec![
        DVec3::ZERO,
        DVec3::new(0.0, 0.0, 12.0),
        DVec3::new(-30.0, -20.0, 24.0),
    ];
    places.extend(at);
    product_of(
        &[
            ("Lower", lower),
            ("Upper", upper),
            ("Bracket", steel_bracket),
            ("Bolt", steel_bolt),
        ],
        &[
            "/work/parts/Lower.kpart",
            "/work/parts/Upper.kpart",
            "/work/parts/Bracket.kpart",
            bolt,
            bolt,
            bolt,
            bolt,
        ],
        &places,
    )
}

/// An analysis of the product, active, its dialog confirmed.
pub(super) fn bolted_analysis() -> Workspace {
    let (mut ws, _) = bolted_product();
    assert!(ws.run("new_analysis"));
    assert_eq!(ws.active_id(), Some("ana_part"));
    begin_with_static_case(&mut ws);
    accepted(&ws);
    ws
}

/// The planar face shown that lies through `p` and looks along `n`. The bounds of a
/// solid hold its holes too: a wire within a ring has its end in the plane of the
/// ring, so the nearest face of all solids counts, the first one where two touch.
pub(super) fn face_at(s: &Session, p: DVec3, n: DVec3) -> (FeatureId, usize) {
    let mut nearest = (f64::INFINITY, None);
    for shape in &s.cx.build.shapes {
        let Some((lo, hi)) = shape.mesh.bounds() else {
            continue;
        };
        if p.cmplt(lo - 1e-6).any() || p.cmpgt(hi + 1e-6).any() {
            continue;
        }
        let solid = &shape.solid;
        let lies_there = |f: &Face| {
            f.plane().is_some_and(|q| {
                let own = q.x.cross(q.y);
                own.dot(n) > 0.999 && (p - q.origin).dot(own).abs() < 1e-6
            })
        };
        // One plane may hold several faces, as beside a block on a plate:
        // the nearest of them is meant.
        let far = |face: usize| {
            let found = closest(&Target::Point(p), &Target::Face { solid, face });
            found.map_or(f64::INFINITY, |c| c.distance)
        };
        for face in (0..solid.faces.len()).filter(|i| lies_there(&solid.faces[*i])) {
            let off = far(face);
            if off < nearest.0 - 1e-6 || nearest.1.is_none() {
                nearest = (off, Some((shape.feature, face)));
            }
        }
    }
    nearest.1.unwrap_or_else(|| panic!("no face at {p}"))
}

pub(super) fn click_at(s: &mut Session, p: DVec3, n: DVec3) {
    let (f, face) = face_at(s, p, n);
    s.click_sub(f, SubRef::Face(face), false);
}

/// Clamp under the lower flange, 1000 N along X on the wall of the bracket.
pub(super) fn hold_and_load(ws: &mut Workspace) {
    assert!(ws.run("ana_clamp"));
    click_at(ws, DVec3::new(0.0, 0.0, 0.0), -DVec3::Z);
    ws.ok();
    accepted(ws);
    assert!(ws.run("ana_force"));
    click_at(ws, DVec3::new(-30.0, 0.0, 50.0), -DVec3::X);
    ws.set_field("f_ana_force_x", FieldValue::Number(1000.0));
    ws.ok();
    accepted(ws);
}

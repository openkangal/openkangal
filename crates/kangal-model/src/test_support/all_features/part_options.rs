// SPDX-License-Identifier: AGPL-3.0-or-later
//! The options of the sketched solid features and patterns.

use super::Made;
use crate::doc::{
    AngularMode, CircPattern, Document, ExtrudeEnds, Extrusion, FarHead, FeatureKind, Hole,
    HoleMore, HoleRules, HoleTolerance, HoleType, LimitType, OwnThread, ProfileSource, RectPattern,
    Reference, Revolution, SpacingMode, Stagger, ThinProfile, Thread, ThreadStandard, ThreadTap,
};
use crate::naming::{Role, SubName};
use crate::sketch::ElementId;

const THIN: ThinProfile = ThinProfile {
    thickness1: 2.0,
    thickness2: 1.0,
    neutral: false,
    merge_ends: true,
};

pub(super) fn add(doc: &mut Document, made: &Made) {
    let sketch = made.sketch_id;
    let (part, before) = (doc.main_body(), doc.state.in_work);
    if let Some(part) = part {
        doc.set_in_work(part);
    }
    let face = Reference::Sub(SubName::Face(made.on(Role::EndCap, 1)));
    // Pads: a wall of some outlines, a drafted block on a face.
    let mut wall = Extrusion::new(sketch, 12.0);
    wall.profile = Some(ProfileSource::Elements(vec![made.line, ElementId(3)]));
    wall.thin = Some(THIN);
    doc.add("Pad", FeatureKind::Pad(wall));
    let mut block = Extrusion::new(made.pad_id, 8.0);
    block.profile = Some(ProfileSource::Geometry(face.clone()));
    block.draft = Some(0.05);
    doc.add("Pad", FeatureKind::Pad(block));
    // The extras of holes and threads.
    for (number, far) in [
        (
            1,
            FarHead::Bore {
                diameter: 11.0,
                depth: 3.0,
            },
        ),
        (
            2,
            FarHead::Sink {
                diameter: 11.0,
                angle: 1.5,
            },
        ),
    ] {
        let hole = Hole {
            more: HoleMore {
                far: Some(far),
                under: Some(0.5),
                flat: Some(18.0),
                own_thread: Some("Camera".to_owned()),
            },
            thread: Thread {
                threaded: number == 2,
                standard: ThreadStandard::PipeTaper,
                ..Thread::default()
            },
            ..Hole::new(sketch)
        };
        doc.add("Hole", FeatureKind::Hole(hole));
    }
    doc.state.offers.add("Seat", crate::doc::FeatureId(3), None);
    let own = SubName::Face(made.on(Role::EndCap, 1));
    doc.state.offers.add("Top", made.pad_id, Some(own));
    doc.state.offers.only = true;
    if let Some(offer) = doc.state.offers.list.first_mut() {
        offer.note = "The bearing sits here".into();
    }
    doc.state.hole_rules = HoleRules {
        play: Some(0.2),
        threads: vec![OwnThread {
            name: "Camera".to_owned(),
            diameter: 6.35,
            pitch: 1.27,
            drill: Some(5.1),
            fifty_five: true,
        }],
    };
    let threads = ThreadTap {
        lateral: Some(face.clone()),
        more: vec![face.clone()],
        ..ThreadTap::new()
    };
    doc.add("Thread", FeatureKind::ThreadTap(threads));
    // Ends of every kind, and faces beside the first one.
    let mut ends = Extrusion::new(made.pad_id, 8.0);
    ends.profile = Some(ProfileSource::Geometry(face.clone()));
    ends.first.kind = LimitType::UpToPoint;
    ends.second.kind = LimitType::UpToPoint;
    ends.ends = ExtrudeEnds {
        whole: true,
        begin: Some(1.5),
        point: Some(made.point()),
        point2: Some(made.point()),
        outside: true,
        faces: vec![face.clone()],
    };
    doc.add("Pocket", FeatureKind::Pocket(ends));
    let mut turned = Revolution::new(made.pad_id, made.line);
    turned.profile = Some(ProfileSource::Geometry(face));
    turned.axis_ref = Some(made.point());
    doc.add("Shaft", FeatureKind::Shaft(turned));
    // Holes at every point, with the inch threads.
    for standard in [
        ThreadStandard::UnifiedCoarse,
        ThreadStandard::UnifiedFine,
        ThreadStandard::PipeParallel,
    ] {
        doc.add(
            "Hole",
            FeatureKind::Hole(Hole {
                kind: HoleType::Counterbored,
                all_points: true,
                screw: Some("M10".into()),
                thread: Thread {
                    threaded: true,
                    left_handed: true,
                    standard,
                    ..Thread::default()
                },
                ..Hole::new(sketch)
            }),
        );
    }
    // Holes with a bottom of their own, a second diameter and a tolerance.
    for tolerance in [
        HoleTolerance::Class("H7".into()),
        HoleTolerance::Deviations {
            upper: 0.1,
            lower: -0.05,
        },
    ] {
        doc.add(
            "Hole",
            FeatureKind::Hole(Hole {
                kind: HoleType::Tapered,
                end_diameter: Some(6.0),
                own_bottom: true,
                tolerance: Some(tolerance),
                ..Hole::new(sketch)
            }),
        );
    }
    // Patterns with unequal steps and moved rows.
    for stagger in [Stagger::Half, Stagger::Step(7.5)] {
        let mut p = RectPattern::new();
        p.first.mode = SpacingMode::Unequal;
        p.first.steps = vec![15.0, 25.0];
        p.second.mode = SpacingMode::WholeCurve;
        p.second.follow = true;
        p.second.instances = 3;
        p.stagger = Some(stagger);
        p.rotation = 0.3;
        doc.add("RectPattern", FeatureKind::RectPattern(p));
    }
    doc.add(
        "CircPattern",
        FeatureKind::CircPattern(CircPattern {
            mode: AngularMode::Unequal,
            steps: vec![0.5, 1.0, 0.25],
            axial: crate::doc::AxialRows {
                rows: 2,
                spacing: 40.0,
                outward: 1.0,
                staggered: true,
            },
            rules: crate::doc::CopyRules {
                on_miss: crate::doc::OnMiss::Remove,
                ..Default::default()
            },
            ..CircPattern::new()
        }),
    );
    // Union Trim: a body of its own, faces of both boxes.
    let part = doc.main_body();
    let body = doc.add_body();
    doc.add_to(
        part,
        "UnionTrim",
        FeatureKind::UnionTrim(crate::doc::UnionTrim {
            body,
            remove: vec![made.on(Role::StartCap, 1)],
            keep: vec![made.on(Role::EndCap, 1)],
            without_middle: true,
        }),
    );
    doc.state.in_work = before;
}

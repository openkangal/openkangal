// SPDX-License-Identifier: AGPL-3.0-or-later
//! The joints, views and kept clash check of a product file.

use crate::clash::rules::{Action, Among};
use crate::clash::{Change, KeptCheck, KeptConflict, Kind, Scope, Status};
use crate::doc::Document;
use crate::test_support::product_schema_errors;
use serde_json::Value;

#[test]
fn joints_and_views_are_read() {
    let text = include_str!("../../kangal-core/tests/samples/product.kproduct");
    let file: Value = serde_json::from_str(text).unwrap();
    assert_eq!(product_schema_errors(&file), Vec::<String>::new());
    let doc = Document::read(text).unwrap();
    let joints = &doc.product().unwrap().mechanisms[0].joints;
    let kinds: Vec<&str> = joints.iter().map(|j| j.kind.name()).collect();
    assert_eq!(
        kinds,
        [
            "Revolute",
            "Prismatic",
            "Prismatic",
            "Rack",
            "Cable",
            "Screw",
            "Spherical",
            "Planar",
            "Universal",
            "Even",
            "Revolute",
            "Revolute",
            "Belt",
            "Point on Curve",
            "Rolling",
        ]
    );
    assert_eq!(joints[0].law.as_ref().unwrap().formula, "10deg * {u:0}");
    let table = joints[5].table.as_ref().unwrap();
    assert_eq!(
        (table.points.len(), table.again, table.check()),
        (4, true, Ok(()))
    );
    assert_eq!(
        (joints[1].stops[0].lower, joints[1].stops[0].upper),
        (-50.0, 50.0)
    );
    // A view that only looks, and one that keeps where the parts were.
    let views = &doc.state.views;
    assert_eq!(views.len(), 2);
    assert!(views[0].arrangement.is_none() && views[0].camera().is_some());
    let scene = views[1].arrangement.as_ref().unwrap();
    assert_eq!((scene.places.len(), &scene.hidden[..]), (8, &[8][..]));
    assert_eq!((views[1].cuts.len(), views[1].corner), (2, true));
    // Written back, nothing is lost.
    let again: Value = serde_json::from_str(&crate::product::to_json_at(&doc, None)).unwrap();
    for part in [
        "clash",
        "more_checks",
        "explosions",
        "sections",
        "components",
        "constraints",
        "features",
        "mechanisms",
        "views",
    ] {
        assert_eq!(again["document"][part], file["document"][part], "{part}");
    }
}

/// The kept clash check of the sample. Every member is written out here:
/// one more in the program does not compile until it is in the file, and a
/// file that holds it fails until the format describes it.
#[test]
fn a_kept_clash_check_is_read() {
    let text = include_str!("../../kangal-core/tests/samples/product.kproduct");
    let doc = Document::read(text).unwrap();
    let kept = doc.product().unwrap().clash.clone().unwrap();
    let KeptCheck {
        id,
        name,
        one,
        two,
        rules,
        as_drawn,
        without_hidden,
        made_of,
        scope,
        clearance,
        conflicts,
        not_checked,
    } = kept;
    assert_eq!((scope, clearance), (Scope::BetweenAll, Some(1.0)));
    assert_eq!(
        (id, name.as_str(), one, two),
        (0, "Seats", Some(4), Some(5))
    );
    assert!(as_drawn && !without_hidden && made_of.len() == 16);
    let actions: Vec<Action> = rules.iter().map(|r| r.action).collect();
    assert_eq!(
        actions,
        [Action::LeaveOut, Action::Clearance(2.0), Action::Fit(0.3)]
    );
    assert_eq!(rules[1].a, Among::Component(3));
    assert_eq!(
        conflicts[0],
        KeptConflict {
            a: 1,
            b: 5,
            kind: Kind::Clash,
            value: -0.5,
            volume: 12.5,
            accuracy: Some(0.05),
            late: false,
            status: Status::Relevant,
            comment: "The nut turns in its seat".into(),
            paths: Some([vec![1], vec![5]]),
            place: Some([1.5, 0.0, -2.0]),
            change: Some(Change::Worse),
            was: Status::Irrelevant,
        }
    );
    let rest: Vec<(Kind, Status)> = conflicts[1..].iter().map(|c| (c.kind, c.status)).collect();
    assert_eq!(
        rest,
        [
            (Kind::Contact, Status::Irrelevant),
            (Kind::Clearance, Status::NotInspected),
            (Kind::Unknown, Status::NotInspected),
        ]
    );
    let crate::absent::Missed { component, reason } = &not_checked[0];
    assert_eq!(
        (component.as_str(), reason.as_str()),
        ("Yoke.1", "file not found")
    );
}

/// The ways of taking the sample apart, and the cuts through it.
#[test]
fn explosions_and_sections_are_read() {
    let text = include_str!("../../kangal-core/tests/samples/product.kproduct");
    let doc = Document::read(text).unwrap();
    let p = doc.product().unwrap();
    let apart = &p.explosions[0];
    assert_eq!((apart.seconds(), apart.with.get(&5)), (3.0, Some(&3)));
    let moved = apart.places(p, 3.0);
    let moved: Vec<u64> = moved.iter().map(|m| m.0).collect();
    assert_eq!(moved, [2, 3, 5]);
    let turn = apart.steps[1].turn.as_ref().unwrap();
    assert_eq!((turn.about, turn.angle), ([10.0, 0.0, 5.0], 1.5));
    let cuts: Vec<(u32, f64)> = p.sections.iter().map(|c| (c.planes, c.slice)).collect();
    assert_eq!(cuts, [(1, 0.0), (3, 8.0)]);
    let held = p.sections[0].held.as_ref().unwrap();
    assert_eq!(held.renewal, crate::kept_cuts::held::Renewal::OnClick);
    assert_eq!(held.planes[0].bodies[0].faces[0][0].len(), 4);
    assert!(matches!(
        p.sections[1].across,
        crate::kept_cuts::Across::Element(_)
    ));
}

/// The features of the sample, with every member written out as above.
#[test]
fn rows_and_twins_are_read() {
    use crate::asm_follow::{OnPattern, ProductFeature, Row, RowMotion, Spaced, Twin, TwinWay};
    use crate::asm_requests::{Layout, MultiSettings};
    let text = include_str!("../../kangal-core/tests/samples/product.kproduct");
    let doc = Document::read(text).unwrap();
    let features = &doc.product().unwrap().features;
    let ProductFeature::Row(Row {
        id,
        name,
        of,
        motion,
        copies,
        left_out,
    }) = &features[0]
    else {
        panic!("a row")
    };
    assert_eq!((*id, name.as_str(), &of[..]), (32, "Pattern.1", &[6][..]));
    assert_eq!(
        (copies[0].place, &copies[0].components[..]),
        ([2, 0], &[7][..])
    );
    assert_eq!(left_out[..], [[3, 0]]);
    let on = OnPattern {
        component: 1,
        path: vec![4],
        pattern: crate::doc::FeatureId(9),
        base: 1,
    };
    assert_eq!(*motion, RowMotion::Pattern(on));
    let Some(RowMotion::Spaced(Spaced { settings, line })) =
        doc.product().unwrap().row(33).map(|r| &r.motion)
    else {
        panic!("a row with a pitch")
    };
    assert_eq!(line.as_ref().map(|l| l.component), Some(1));
    let want = MultiSettings {
        layout: Layout::Around,
        count: 3,
        spacing: 40.0,
        axis: 2,
        reverse: true,
        total: true,
        rows: 2,
        row_spacing: 60.0,
        row_axis: 1,
        row_reverse: true,
        angle: 1.5,
        turned: false,
    };
    assert_eq!(*settings, want);
    let ProductFeature::Twin(Twin {
        id,
        name,
        of,
        image,
        way,
        origin,
        normal,
        on,
    }) = &features[2]
    else {
        panic!("a twin")
    };
    assert_eq!((*id, name.as_str(), *of, *image), (34, "Symmetry.1", 2, 3));
    assert_eq!((*way, origin.x, normal.x), (TwinWay::Mirrored, 5.0, 1.0));
    assert!(on.is_some());
}

/// A key the description lacks is found, wherever it is.
#[test]
fn a_key_the_description_lacks_is_named() {
    let text = include_str!("../../kangal-core/tests/samples/product.kproduct");
    let mut file: Value = serde_json::from_str(text).unwrap();
    file["document"]["clash"]["not_checked"][0]["since"] = "noon".into();
    assert_eq!(
        product_schema_errors(&file),
        ["/document/clash/not_checked/0: key 'since' is not described for NotChecked"]
    );
}

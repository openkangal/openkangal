// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a document may not hold, made as a link and found in a file, and
//! the table of feeds.

use crate::feeds::{into_kind, Steps, RULES};
use crate::fixture::{kinds, Bench};
use crate::*;

#[test]
fn every_feed_of_the_table_takes_a_field_its_source_gives() {
    let kinds = kinds();
    let mut checked = 0;
    for rule in RULES {
        let Some(from) = kinds.get(rule.from) else {
            continue;
        };
        let field = from.fields().iter().find(|f| f.name == rule.field);
        let axis = field.unwrap_or_else(|| panic!("{rule:?}")).axis;
        let expected = match rule.steps {
            Steps::Only => Axis::Single,
            Steps::Modes => Axis::Mode,
            Steps::Time => Axis::Time,
        };
        assert_eq!(axis, expected, "{rule:?}");
        checked += 1;
    }
    assert_eq!(checked, RULES.len());
}

#[test]
fn the_table_is_the_one_of_the_design() {
    let to = |k: &str| {
        let mut from: Vec<_> = into_kind(k).iter().map(|r| (r.from, r.what)).collect();
        from.sort_unstable();
        from
    };
    use Quantity::*;
    assert_eq!(to("frequency"), [("static", StressState)]);
    assert_eq!(to("buckling"), [("static", StressState)]);
    assert_eq!(to("fatigue"), [("static", StressTensor)]);
    for k in ["harmonic", "transient", "random"] {
        assert_eq!(to(k), [("frequency", Modes)]);
    }
    let heat = [
        ("thermal_steady", Temperature),
        ("thermal_transient", Temperature),
    ];
    assert_eq!(to("static"), heat);
    let start = [("thermal_steady", StartTemperature)];
    assert_eq!(to("thermal_transient"), start);
    assert_eq!(RULES.len(), 9);
}

/// Refused as a link, with the document left as it was, and in a file.
fn refused(to: &str, feed: Feed, why: &Problem) {
    let mut b = Bench::new();
    let before = b.doc.clone();
    let to = b.id(to);
    assert_eq!(b.doc.link(&b.kinds, to, feed).as_ref(), Err(why));
    assert_eq!(b.doc, before);
    b.doc.study_mut(to).unwrap().feeds.push(feed);
    assert_eq!(check(&b.doc, &b.kinds).as_ref(), Err(why));
    assert!(!why.to_string().is_empty());
}

#[test]
fn a_feed_that_does_not_fit_is_refused_with_its_reason() {
    let b = Bench::new();
    let id = |n: &str| b.id(n);
    let stress = |n: &str| Feed::new(id(n), Quantity::StressState);
    let heat = Feed::new(id("Thermal.1"), Quantity::Temperature);
    let (from, to) = (id("Static.1"), id("Static.2"));
    refused(
        "Static.2",
        stress("Static.1"),
        &Problem::SameKind { from, to },
    );
    let cannot = Problem::CannotFeed {
        from: "static".into(),
        to: "thermal_steady".into(),
        what: Quantity::StressState,
    };
    refused("Thermal.1", stress("Static.1"), &cannot);
    let to = id("Frequency.1");
    let from = id("Static.4");
    refused(
        "Frequency.1",
        stress("Static.4"),
        &Problem::OtherMesh { from, to },
    );
    refused(
        "Frequency.1",
        stress("Frequency.1"),
        &Problem::Circle(vec![to]),
    );
    let missing = 999;
    let nobody = Feed::new(missing, Quantity::StressState);
    refused(
        "Frequency.1",
        nobody,
        &Problem::NoSuchItem { by: to, missing },
    );
    // A second temperature; the same stress twice.
    let study = id("Static.3");
    let what = Quantity::Temperature;
    refused("Static.3", heat, &Problem::FedTwice { study, what });
    let (study, what) = (id("Frequency.2"), Quantity::StressState);
    refused(
        "Frequency.2",
        stress("Static.1"),
        &Problem::FedTwice { study, what },
    );
    // Steps and factors.
    let (study, what) = (id("Static.1"), Quantity::Temperature);
    refused(
        "Static.1",
        heat.at(StepChoice::Worst),
        &Problem::BadStep { study, what },
    );
    refused(
        "Static.1",
        heat.scaled(2.0),
        &Problem::BadScale { study, what },
    );
    let (study, what) = (to, Quantity::StressState);
    for bad in [0.0, f64::NAN] {
        let mut b = Bench::new();
        let found = b.doc.link(&b.kinds, to, stress("Static.1").scaled(bad));
        assert_eq!(found, Err(Problem::BadScale { study, what }));
    }
}

#[test]
fn stresses_of_several_statics_add_up() {
    let mut b = Bench::new();
    let to = b.id("Frequency.2");
    let dead = Feed::new(b.id("Static.2"), Quantity::StressState).scaled(1.35);
    b.doc.link(&b.kinds, to, dead).unwrap();
    let plan = b.plan(&Targets::Items(vec![to]));
    assert_eq!(plan.steps.len(), 4);
}

#[test]
fn the_steps_a_feed_offers() {
    let modes = |first, last| StepChoice::Modes { first, last };
    assert!(Steps::Modes.allow(modes(1, 6)) && Steps::Modes.allow(modes(2, 2)));
    assert!(!Steps::Modes.allow(modes(0, 6)) && !Steps::Modes.allow(modes(3, 2)));
    assert!(!Steps::Modes.allow(StepChoice::Only));
    assert!(Steps::Time.allow(StepChoice::Time(0.0)) && Steps::Time.allow(StepChoice::Worst));
    assert!(!Steps::Time.allow(StepChoice::Time(-1.0)));
    assert!(!Steps::Time.allow(StepChoice::Time(f64::NAN)));
}

/// No two kinds feed each other in the table yet, so a circle needs kinds
/// of its own.
#[test]
fn a_circle_is_found_and_named() {
    struct Coupled(&'static str, &'static [FeedRule]);
    impl StudyKind for Coupled {
        fn key(&self) -> &'static str {
            self.0
        }
        fn base_name(&self) -> &'static str {
            self.0
        }
        fn conditions(&self) -> &'static [ConditionRule] {
            &[]
        }
        fn feeds(&self) -> Vec<&'static FeedRule> {
            self.1.iter().collect()
        }
        fn missing(&self, _: &Study) -> Vec<Missing> {
            Vec::new()
        }
        fn reads(&self, _: &Study) -> Reads {
            Reads::default()
        }
        fn fields(&self) -> &'static [FieldInfo] {
            &[]
        }
    }
    const fn rule(from: &'static str, to: &'static str) -> FeedRule {
        FeedRule {
            from,
            to,
            what: Quantity::Temperature,
            field: "temperature",
            steps: Steps::Only,
            scales: false,
            adds: true,
        }
    }
    static A: Coupled = Coupled("a", &[rule("c", "a")]);
    static B: Coupled = Coupled("b", &[rule("a", "b")]);
    static C: Coupled = Coupled("c", &[rule("b", "c")]);
    let kinds = Kinds::builtin().with(&A).with(&B).with(&C);
    let mut doc = Analysis::new();
    let ids = ["a", "b", "c"].map(|k| doc.add_study(&kinds, k, Uses::default()).unwrap());
    let feed = |from| Feed::new(from, Quantity::Temperature);
    doc.link(&kinds, ids[1], feed(ids[0])).unwrap();
    doc.link(&kinds, ids[2], feed(ids[1])).unwrap();
    let found = doc.link(&kinds, ids[0], feed(ids[2]));
    assert_eq!(found, Err(Problem::Circle(vec![ids[0], ids[2], ids[1]])));
    assert!(doc.study(ids[0]).unwrap().feeds.is_empty());
}

#[test]
fn ids_links_and_kinds_of_a_file_are_checked() {
    let find = |change: &dyn Fn(&mut Bench)| {
        let mut b = Bench::new();
        change(&mut b);
        check(&b.doc, &b.kinds).unwrap_err()
    };
    let b = Bench::new();
    let (study, first) = (b.id("Static.1"), b.id("Bracket"));
    let twice = find(&|b| b.doc.meshes[0].id = first);
    assert_eq!(twice, Problem::DuplicateId(first));
    assert!(matches!(
        find(&|b| b.doc.next_id -= 1),
        Problem::IdNotBelowNext(_)
    ));
    let lost = find(&|b| b.doc.studies[0].material = Some(900));
    let missing = 900;
    assert_eq!(lost, Problem::NoSuchItem { by: study, missing });
    // A mesh is no material.
    let mesh = b.id("Mesh.1");
    let swapped = find(&|b| b.doc.studies[0].material = Some(mesh));
    assert_eq!(
        swapped,
        Problem::NoSuchItem {
            by: study,
            missing: mesh
        }
    );
    let item = b.id("Material.2");
    let other = find(&|b| b.doc.studies[0].material = Some(item));
    assert_eq!(other, Problem::OtherGeometry { study, item });
    let kind = "magnetic".to_owned();
    let unknown = find(&|b| b.doc.studies[0].kind = "magnetic".into());
    assert_eq!(unknown, Problem::UnknownKind { study, kind });
    // A load in a frequency study.
    let study = b.id("Frequency.1");
    let load = find(&|b| b.doc.study_mut(study).unwrap().conditions[0].kind = "pressure".into());
    let condition = "pressure".to_owned();
    assert_eq!(load, Problem::NotAccepted { study, condition });
}

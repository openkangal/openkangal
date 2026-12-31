// SPDX-License-Identifier: AGPL-3.0-or-later
//! Tests of named selections on the bracket of the test model.

use super::*;
use crate::conditions::test_model::{body, edge, face, Model};

fn ids(r: &Resolved) -> Vec<&str> {
    r.members.iter().map(|e| e.id.as_str()).collect()
}

fn holes() -> Rule {
    Rule::Test(Test::Radius {
        radius: 5.0,
        tolerance: 0.01,
        hole: Some(true),
    })
}

fn selection(kind: EntityKind, picked: Vec<EntityRef>, rules: Vec<Rule>) -> NamedSelection {
    let mut set = SelectionSet::default();
    let id = set.add(kind);
    set.update(id, |s| {
        s.picked = picked;
        s.rules = rules;
    })
    .unwrap();
    set.get(id).unwrap().clone()
}

#[test]
fn a_rule_finds_the_holes_again_after_an_edit() {
    let mut model = Model::bracket();
    let mut s = selection(EntityKind::Face, vec![], vec![holes()]);
    // The fillet is a concave cylinder of the same radius.
    assert_eq!(
        ids(&s.resolve(&model)),
        ["fillet", "hole1", "hole2", "hole3", "hole4"]
    );
    s.excluded = vec![face("fillet")];
    s.expected = Some(4);
    let now = s.resolve(&model);
    assert_eq!(ids(&now), ["hole1", "hole2", "hole3", "hole4"]);
    assert!(now.problems.is_empty());

    model.delete("hole3");
    let now = s.resolve(&model);
    assert_eq!(ids(&now), ["hole1", "hole2", "hole4"]);
    assert_eq!(
        now.problems,
        [SelectionProblem::CountChanged {
            expected: 4,
            found: 3
        }]
    );
    assert!(now.usable());
}

#[test]
fn rules_combine() {
    let model = Model::bracket();
    let of = |rule| {
        let now = selection(EntityKind::Face, vec![], vec![rule]).resolve(&model);
        now.members.iter().map(|e| e.id.clone()).collect::<Vec<_>>()
    };
    let cylinder = || {
        Rule::Test(Test::Shape {
            shape: SurfaceShape::Cylinder,
        })
    };
    let bracket = || {
        Rule::Test(Test::OnBodies {
            bodies: vec![body("bracket")],
        })
    };
    let chain = || {
        Rule::Test(Test::TangentTo {
            seeds: vec![face("top")],
            angle: 1.0,
        })
    };
    assert_eq!(of(chain()), ["top", "wall", "fillet"]);
    assert_eq!(of(Rule::AllOf(vec![cylinder(), chain()])), ["fillet"]);
    let without = Rule::Except(
        Box::new(Rule::AllOf(vec![cylinder(), bracket()])),
        Box::new(holes()),
    );
    assert_eq!(of(without), ["bore"]);
    let up = Rule::Test(Test::Facing {
        direction: [0.0, 0.0, 1.0],
        angle: 5.0,
    });
    assert_eq!(
        of(Rule::AnyOf(vec![chain(), up])),
        ["top", "wall", "fillet"]
    );
}

#[test]
fn lost_members_ask_or_are_left_out() {
    let mut model = Model::bracket();
    model.delete("hole2");
    let mut s = selection(EntityKind::Face, vec![face("hole1"), face("hole2")], vec![]);
    let now = s.resolve(&model);
    assert!(!now.usable());
    assert_eq!(
        now.problems,
        [SelectionProblem::Lost {
            labels: vec!["Face hole2".into()],
            kept: false
        }]
    );

    s.on_loss = OnLoss::KeepRest;
    let kept = s.resolve(&model);
    assert!(kept.usable());
    assert_eq!(ids(&kept), ["hole1"]);

    s.on_loss = OnLoss::Ask;
    s.forget(&now.lost);
    assert!(s.resolve(&model).problems.is_empty());

    model.delete("hole1");
    s.on_loss = OnLoss::KeepRest;
    let none = s.resolve(&model);
    assert!(
        !none.usable(),
        "nothing left must block even when losses are accepted"
    );
    assert!(none.problems.contains(&SelectionProblem::Empty));
}

#[test]
fn a_split_face_gives_its_pieces_once() {
    let mut model = Model::bracket();
    model
        .split
        .insert("old_top".into(), vec!["top".into(), "wall".into()]);
    let s = selection(EntityKind::Face, vec![face("top"), face("old_top")], vec![]);
    let now = s.resolve(&model);
    assert_eq!(ids(&now), ["top", "wall"]);
    assert!(now.lost.is_empty());
}

#[test]
fn a_rule_says_why_it_cannot_be_asked() {
    let mut model = Model::bracket();
    let problem =
        |kind, rule, model: &Model| selection(kind, vec![], vec![rule]).resolve(model).problems;
    let radius = |radius| {
        Rule::Test(Test::Radius {
            radius,
            tolerance: 0.0,
            hole: None,
        })
    };
    assert_eq!(
        problem(EntityKind::Face, radius(0.0), &model),
        [SelectionProblem::Rule(RuleProblem::BadNumber {
            field: "radius",
            must: "positive"
        })]
    );
    assert_eq!(
        problem(EntityKind::Vertex, radius(5.0), &model),
        [SelectionProblem::Rule(RuleProblem::KindNotFound {
            test: "radius",
            kind: EntityKind::Vertex
        })]
    );
    let bounding = |seed| Rule::Test(Test::BoundaryOf { of: vec![seed] });
    assert!(problem(EntityKind::Edge, bounding(face("bottom")), &model).is_empty());
    assert_eq!(
        problem(EntityKind::Edge, bounding(edge("rim1")), &model),
        [SelectionProblem::Rule(RuleProblem::BadSeed {
            test: "boundary of",
            seed: "Edge rim1".into()
        })]
    );
    assert_eq!(
        problem(EntityKind::Face, Rule::AllOf(vec![]), &model),
        [SelectionProblem::Rule(RuleProblem::Empty {
            test: "combination"
        })]
    );
    let unanswered = Rule::Test(Test::Size {
        min: 1.0,
        max: None,
    });
    assert_eq!(
        problem(EntityKind::Face, unanswered, &model),
        [SelectionProblem::RuleFailed("no answer to \"size\"".into())]
    );
    model.delete("bottom");
    assert_eq!(
        problem(EntityKind::Edge, bounding(face("bottom")), &model),
        [SelectionProblem::SeedLost {
            labels: vec!["Face bottom".into()]
        }]
    );
}

#[test]
fn names_are_unique_and_ids_are_never_used_again() {
    let mut set = SelectionSet::default();
    let a = set.add(EntityKind::Face);
    let b = set.add(EntityKind::Edge);
    set.rename(a, " Bolt holes ").unwrap();
    assert_eq!(set.get(a).unwrap().name, "Bolt holes");
    let taken = set.rename(b, "Bolt holes").unwrap_err();
    assert_eq!(
        taken.to_string(),
        "there is already a selection named Bolt holes"
    );
    assert!(set.rename(b, "  ").is_err());
    let used = set.remove_unused(b, &["Clamp.1".into()]).unwrap_err();
    assert_eq!(used.to_string(), "the selection is used by Clamp.1");
    set.remove_unused(b, &[]).unwrap();
    assert_eq!(set.add(EntityKind::Body), SelectionId(3));
}

#[test]
fn a_file_keeps_everything() {
    let mut set = SelectionSet::default();
    let id = set.add(EntityKind::Face);
    set.update(id, |s| {
        s.picked = vec![face("top")];
        s.excluded = vec![face("fillet")];
        s.on_loss = OnLoss::KeepRest;
        s.expected = Some(5);
        s.rules = vec![
            Rule::Except(Box::new(Rule::Test(Test::All)), Box::new(holes())),
            Rule::AnyOf(vec![
                Rule::Test(Test::InBox {
                    min: [0.0; 3],
                    max: [1.0, 2.0, 3.0],
                }),
                Rule::Test(Test::OnPlane {
                    point: [0.1; 3],
                    normal: [0.0, 0.0, 1.0],
                    tolerance: 0.01,
                }),
                Rule::Test(Test::Size {
                    min: 2.0,
                    max: None,
                }),
            ]),
        ];
    })
    .unwrap();
    let gone = set.add(EntityKind::Edge);
    set.remove_unused(gone, &[]).unwrap();
    let text = serde_json::to_string(&set).unwrap();
    let mut back: SelectionSet = serde_json::from_str(&text).unwrap();
    assert_eq!(back, set);
    assert_eq!(
        back.add(EntityKind::Edge),
        SelectionId(3),
        "the number of a deleted one stays used"
    );

    let newer = text.replacen("\"version\":1", "\"version\":2", 1);
    let refused = serde_json::from_str::<SelectionSet>(&newer).unwrap_err();
    assert!(
        refused.to_string().contains("newer version (2)"),
        "{refused}"
    );
}

#[test]
fn a_selection_describes_itself() {
    let mut s = selection(
        EntityKind::Face,
        vec![face("top"), face("wall")],
        vec![holes()],
    );
    s.excluded = vec![face("fillet")];
    assert_eq!(
        s.describe(),
        "2 faces and all holes of radius 5 mm without 1 face"
    );
    assert_eq!(
        selection(EntityKind::Vertex, vec![], vec![]).describe(),
        "0 vertices"
    );
}

#[test]
fn a_star_stands_for_any_text() {
    for (pattern, text, fit) in [
        ("*", "", true),
        ("steel*", "Steel S235", true),
        ("*bolt*m6*", "Pump.1\\Bolt.2 M6", true),
        ("bolt", "Bolt.2", false),
        ("a*a", "a", false),
        ("*.1", "Pad.1\\EndCap.1", true),
        ("*x*", "Pad.1", false),
    ] {
        assert_eq!(fits(pattern, text), fit, "{pattern} on {text}");
    }
}

/// Holes in a row, one of them larger, and a pin of the small radius: the rule
/// finds the small ones, one is taken out by hand and the large one put in.
/// Two more holes come later.
#[test]
fn a_row_of_holes_grows() {
    struct Row(usize);
    impl SelectionHost for Row {
        fn follow(&self, e: &EntityRef) -> Vec<EntityRef> {
            vec![e.clone()]
        }
        fn find(&self, _: EntityKind, test: &Test) -> Result<Vec<EntityRef>, String> {
            let Test::RadiusBetween { min, max, hole } = test else {
                return Err("not asked here".into());
            };
            let small = (0..self.0).map(|k| (k.to_string(), 4.0, true));
            let others = [
                ("100".to_owned(), 8.0, true),
                ("101".to_owned(), 4.0, false),
            ];
            Ok((small.chain(others))
                .filter(|f| (*min..=*max).contains(&f.1) && hole.is_none_or(|h| h == f.2))
                .map(|f| face(&f.0))
                .collect())
        }
    }
    let small = Rule::Test(Test::RadiusBetween {
        min: 0.0,
        max: 5.0,
        hole: Some(true),
    });
    let mut s = selection(EntityKind::Face, vec![face("100")], vec![small]);
    s.excluded = vec![face("2")];
    let of = |count| {
        let now = s.resolve(&Row(count));
        let mut ids: Vec<u32> = now.members.iter().map(|e| e.id.parse().unwrap()).collect();
        ids.sort_unstable();
        ids
    };
    assert_eq!(of(5), [0, 1, 3, 4, 100]);
    assert_eq!(of(7), [0, 1, 3, 4, 5, 6, 100]);
}

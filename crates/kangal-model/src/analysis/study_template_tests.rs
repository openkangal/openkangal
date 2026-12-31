// SPDX-License-Identifier: AGPL-3.0-or-later

use super::*;
use crate::analysis::{FaceGroup, FillRule, Load, Restraint, Support, SOLUTION};
use crate::naming::{FaceName, Role};
use crate::product::{Link, LinkKind};
use crate::sketch::ElementId;

fn face() -> Support {
    Support {
        component: Vec::new(),
        body: FeatureId(4),
        face: FaceName::new(FeatureId(3), Role::Side, ElementId(1), 2),
        label: "Pad.1\\EndCap.1".into(),
        edge: None,
    }
}

/// A clamped static case under 2 MPa on a mesh of 5 mm, and a sum of it.
fn chain(part: &str) -> (Analysis, [ItemId; 2]) {
    let mut a = Analysis::with_static_case();
    a.document = Some(Link {
        id: part.into(),
        kind: LinkKind::Part,
        name: "Bracket".into(),
        part_number: None,
        path: None,
        revision: None,
        extra: Default::default(),
    });
    a.meshes[0].size = Some(5.0);
    let group = a.new_id();
    a.groups.push(FaceGroup {
        id: group,
        name: "Face Group.1".into(),
        picked: vec![face()],
        rule: FillRule::Picked,
        found: Vec::new(),
        asks: None,
        dropped: Vec::new(),
        by_itself: false,
    });
    let first = a.studies[0].id;
    let (clamp, held) = a.name_new("Clamp");
    let (push, acts) = a.name_new("Pressure");
    let study = a.study_mut(first).unwrap();
    study.restraints.push(Item {
        id: clamp,
        name: held,
        supports: Vec::new(),
        groups: vec![group],
        what: Restraint::Clamp,
        over_time: Vec::new(),
        rows: Vec::new(),
        varies: None,
    });
    study.loads.push(Item {
        id: push,
        name: acts,
        supports: vec![face()],
        groups: Vec::new(),
        what: Load::Pressure(2.0),
        over_time: Vec::new(),
        rows: Vec::new(),
        varies: None,
    });
    let mesh = a.meshes[0].id;
    let sum = a.add_study(StudyKind::Combined, mesh, None);
    a.join(first, sum, SOLUTION).unwrap();
    (a, [first, sum])
}

/// Without ids and names, what a study is computed from.
fn computed_from(a: &Analysis, id: ItemId) -> (StudyKind, Vec<Load>, Vec<Restraint>, MeshPart) {
    let s = a.study(id).unwrap();
    let mut mesh = a.mesh_of(s).clone();
    (mesh.id, mesh.name) = (0, String::new());
    let loads = s.loads.iter().map(|l| l.what).collect();
    let held = s.restraints.iter().map(|r| r.what).collect();
    (s.kind, loads, held, mesh)
}

#[test]
fn a_chain_comes_back_as_it_was_kept() {
    let (mut a, [first, sum]) = chain("one");
    let t = a.template_of("Bracket check", &[sum]);
    assert_eq!(t.chain.studies.len(), 2, "what goes into it comes along");
    let done = a.bring(&t).unwrap();
    assert_eq!((done.open.len(), done.left_out.len()), (0, 0));
    let [new_first, new_sum] = done.studies[..] else {
        panic!("two studies");
    };
    assert_eq!(computed_from(&a, first), computed_from(&a, new_first));
    assert_eq!(a.study(new_sum).unwrap().inputs[0].from, new_first);
    // The faces are those of the same part, the group is the one there is.
    let own = a.study(new_first).unwrap();
    assert_eq!(own.restraints[0].groups, vec![a.groups[0].id]);
    assert_eq!(own.loads[0].supports, vec![face()]);
    assert_eq!(a.groups.len(), 1);
    // The new ones share nothing with the old: another mesh, other names.
    assert_ne!(own.mesh, a.study(first).unwrap().mesh);
    assert_ne!(own.name, a.study(first).unwrap().name);
    assert_eq!(a.holds_together(), Ok(()));
}

#[test]
fn in_an_analysis_of_another_part_the_conditions_wait_for_faces() {
    let (a, [_, sum]) = chain("one");
    let t = a.template_of("Bracket check", &[sum]);
    let mut other = Analysis::new();
    let done = other.bring(&t).unwrap();
    assert_eq!(done.open, ["Clamp.1", "Pressure.1"]);
    let own = other.study(done.studies[0]).unwrap();
    assert!(own.supported().all(|i| i.supports.is_empty()));
    assert!(own.restraints[0].groups.is_empty() && other.groups.is_empty());
    assert_eq!(own.loads[0].what, Load::Pressure(2.0));
    // The next one made here does not take a name that came along.
    assert_eq!(other.next_name("Clamp"), "Clamp.2");
    assert_eq!(other.holds_together(), Ok(()));
}

#[test]
fn values_are_asked_for_and_set_by_their_place() {
    let (a, [_, sum]) = chain("one");
    let mut t = a.template_of("Bracket check", &[sum]);
    let all = t.offered();
    let find = |path: &str| all.iter().find(|o| o.path == path).cloned().unwrap();
    let push = find("Pressure");
    assert_eq!(t.item_name(&push), "Pressure.1");
    let now = t.value(&push).unwrap();
    assert_eq!(now.value, LeafValue::Number(2.0));
    assert_eq!(now.measures, Some((Quantity::Pressure, 0.0)));
    t.set(&push, &LeafValue::Number(3.0)).unwrap();
    // The mesh the two share is there once.
    assert_eq!(all.iter().filter(|o| o.path == "size").count(), 1);
    t.set(&find("size"), &LeafValue::Number(4.0)).unwrap();
    assert!(t.set(&find("size"), &LeafValue::Number(-1.0)).is_err());
    let mut other = Analysis::new();
    let done = other.bring(&t).unwrap();
    let (_, loads, _, mesh) = computed_from(&other, done.studies[0]);
    assert_eq!((loads, mesh.size), (vec![Load::Pressure(3.0)], Some(4.0)));
}

#[test]
fn a_file_with_a_template_that_cannot_be_used_is_refused() {
    let (mut a, [_, sum]) = chain("one");
    let mut t = a.template_of("Bracket check", &[sum]);
    t.asked = t.offered();
    a.templates = vec![t.clone()];
    assert_eq!(a.holds_together(), Ok(()));
    let text = serde_json::to_string(&a).unwrap();
    assert_eq!(serde_json::from_str::<Analysis>(&text).unwrap(), a);
    a.templates[0].asked[0].path = "Nothing.there".into();
    assert!(a.holds_together().is_err());
    t.chain.templates = vec![t.clone()];
    a.templates = vec![t];
    assert!(a.holds_together().is_err(), "none inside another");
}

#[test]
fn a_value_beyond_its_limits_is_refused_not_clipped() {
    let (a, [_, sum]) = chain("one");
    let mut t = a.template_of("Bracket check", &[sum]);
    let mut push = t.offered().into_iter().find(|o| o.path == "Pressure");
    let push = push.as_mut().unwrap();
    (push.least, push.most) = (Some(1.0), Some(5.0));
    t.set(push, &LeafValue::Number(5.0)).unwrap();
    assert!(t.set(push, &LeafValue::Number(5.1)).is_err());
    assert_eq!(t.value(push).unwrap().value, LeafValue::Number(5.0));
    t.asked = vec![push.clone()];
    assert_eq!(t.fault(), None);
    t.asked[0].least = Some(9.0);
    assert!(t.fault().is_some(), "limits the wrong way round");
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! A result that is out of date says so: each value a study reads is changed, one after
//! the other, and what its solution is compared with has to change too
//! (docs/design/analysis-document.md, "States").

use crate::analysis::{
    AnalysedBody, Analysis, Behaviour, Connection, Grain, HeatPass, Input, Item, ItemId, Load,
    MeshPart, Moment, OwnMaterial, Refinement, Start, Study, StudyKind, SOLUTION,
};
use crate::analysis_state::stamp;
use crate::bars::{analysis_of, change_material, clamp, press, Made};
use crate::material::{builtin, Material};
use crate::workspace::Workspace;
use kangal_matdata::Elasticity;

/// A change of one input, by its name.
type Change = (&'static str, fn(&mut Analysis));

/// The stamp of the first study after `change`; the analysis stays as it was.
fn after(ws: &Workspace, change: fn(&mut Analysis)) -> String {
    let mut a = ws.cx.doc.analysis().unwrap().clone();
    change(&mut a);
    let source = ws.cx.analysis.source.as_ref().unwrap();
    stamp(&a, &a.studies[0], source)
}

fn all_count(ws: &Workspace, changes: &[Change]) {
    let before = after(ws, |_| {});
    let same = changes.iter().filter(|c| after(ws, c.1) == before);
    let same: Vec<&str> = same.map(|c| c.0).collect();
    assert!(same.is_empty(), "a change nobody is told of: {same:?}");
}

fn none_counts(ws: &Workspace, changes: &[Change]) {
    let before = after(ws, |_| {});
    let other = changes.iter().filter(|c| after(ws, c.1) != before);
    let other: Vec<&str> = other.map(|c| c.0).collect();
    assert!(other.is_empty(), "out of date without a reason: {other:?}");
}

/// Two halves of a bar, clamped and pressed.
fn bar() -> Workspace {
    let mut ws = analysis_of(Made::TwoBodies);
    clamp(&mut ws);
    press(&mut ws, 1000.0);
    ws
}

fn own_material(a: &mut Analysis, material: Material) -> ItemId {
    let id = a.new_id();
    a.materials.push(OwnMaterial { id, material });
    id
}

/// Nothing is left out here in silence: a new field does not compile until it stands in
/// one of the lists below, or is named here as one that does not count.
#[allow(dead_code)]
fn every_field_is_thought_of(
    a: Analysis,
    s: Study,
    b: AnalysedBody,
    c: Connection,
    i: Item<Load>,
    m: MeshPart,
    n: Input,
) {
    // The shape of the part and of `simpler` bodies is in the print of the source; faces of
    // `groups` count where something stands on them. The rest is about the tree, the map,
    // the report, or values of several studies.
    let Analysis {
        document: _,
        bodies: _,
        simpler: _,
        connections: _,
        groups: _,
        materials: _,
        temperature: _,
        meshes: _,
        studies: _,
        sources: _,
        next_id: _,
        counters: _,
        parameter_studies: _,
        hand_checks: _,
        mesh_limits: _,
        report: _,
        templates: _,
        extra: _,
    } = a;
    // `open` and `off` say what a study does not have. `recording`, `entries`, `scheme`,
    // `steps`, `diagram` and `swings` are of single kinds, with tests beside them.
    let Study {
        id: _,
        name: _,
        number: _,
        kind: _,
        place: _,
        mesh: _,
        material: _,
        open: _,
        restraints: _,
        loads: _,
        off: _,
        sensors: _,
        inputs: _,
        back: _,
        curve: _,
        recording: _,
        courses: _,
        entries: _,
        scheme: _,
        steps: _,
        diagram: _,
        swings: _,
        refine: _,
        slice: _,
        solution: _,
        runs: _,
        kept: _,
    } = s;
    let AnalysedBody {
        id: _,
        name: _,
        component: _,
        body: _,
        on: _,
        material: _,
        mesh: _,
        size: _,
        grain: _,
        stiffer: _,
        locked: _,
        flaws: _,
    } = b;
    // `contact_resistance` counts with a current, `wear` and `enters` where the way of
    // the loads is followed. `measured`, `reason`, `origin` and `alike` only tell.
    let Connection {
        id: _,
        name: _,
        first: _,
        second: _,
        behaviour: _,
        line: _,
        start: _,
        reach: _,
        same_size: _,
        same_mesh: _,
        heat: _,
        contact_resistance: _,
        most_friction: _,
        wear: _,
        enters: _,
        on: _,
        origin: _,
        reason: _,
        measured: _,
        bolt: _,
        alike: _,
    } = c;
    let Item {
        id: _,
        name: _,
        supports: _,
        groups: _,
        what: _,
        over_time: _,
        rows: _,
        varies: _,
    } = i;
    // `conditions` is worked out from the others.
    let MeshPart {
        id: _,
        name: _,
        body: _,
        size: _,
        sag: _,
        order: _,
        local_sizes: _,
        detail: _,
        conditions: _,
    } = m;
    let Input {
        from: _,
        what: _,
        factor: _,
        moment: _,
        free_at: _,
        by_place: _,
        both_ways: _,
        to: _,
        course: _,
    } = n;
}

#[test]
fn every_input_of_a_static_case_counts() {
    let ws = bar();
    all_count(
        &ws,
        &[
            ("kind", |a| a.studies[0].kind = StudyKind::Combined),
            ("restraint gone", |a| {
                a.studies[0].restraints.pop();
            }),
            ("restraint over time", |a| {
                a.studies[0].restraints[0].over_time = vec![[0.0, 0.0], [1.0, 1.0]];
            }),
            ("load", |a| a.studies[0].loads[0].what = Load::Pressure(3.0)),
            ("faces of a load", |a| {
                a.studies[0].loads[0].supports = a.studies[0].restraints[0].supports.clone();
            }),
            ("load over time", |a| {
                a.studies[0].loads[0].over_time = vec![[0.0, 0.0], [1.0, 1.0]];
            }),
            ("rows of a load", |a| {
                a.studies[0].loads[0].rows = vec![vec![1.0]];
            }),
            ("refine", |a| {
                a.studies[0].refine = Some(Refinement::USUAL);
            }),
            ("curve", |a| a.studies[0].curve = vec![[1.0, 2.0]]),
            ("courses", |a| {
                let own = &mut a.studies[0].courses;
                own.insert("one".into(), vec![[0.0, 1.0]]);
            }),
            ("material of the study", |a| {
                let id = own_material(a, builtin("Aluminium 6061-T6").unwrap());
                a.studies[0].material = Some(id);
            }),
            ("material of a body", |a| {
                let id = own_material(a, builtin("Red oak").unwrap());
                a.bodies[0].material = Some(id);
            }),
            ("a body left out", |a| a.bodies[1].on = false),
            ("size of a body", |a| a.bodies[0].size = Some(3.0)),
            ("stress locked in", |a| {
                a.bodies[0].locked = Some([1.0, 0.0, 0.0]);
            }),
            ("size", |a| a.meshes[0].size = Some(5.0)),
            ("sag", |a| a.meshes[0].sag = Some(0.01)),
            ("elements round a circle", |a| {
                a.meshes[0].detail.per_circle = Some(20);
            }),
            ("behaviour", |a| {
                a.connections[0].behaviour = Behaviour::Rough;
            }),
            ("start", |a| a.connections[0].start = Start::Gap(0.1)),
            ("reach", |a| a.connections[0].reach = Some(0.5)),
            ("same mesh", |a| a.connections[0].same_mesh = true),
            ("connection off", |a| a.connections[0].on = false),
        ],
    );
    none_counts(
        &ws,
        &[
            ("name", |a| a.studies[0].name = "Other".into()),
            ("place", |a| a.studies[0].place = Some([1.0, 2.0])),
            ("name of a load", |a| {
                a.studies[0].loads[0].name = "Other".into();
            }),
            ("name of a body", |a| a.bodies[0].name = "Other".into()),
            ("reason", |a| a.connections[0].reason = "Other".into()),
            ("name of a mesh", |a| a.meshes[0].name = "Other".into()),
            // Heat is nothing to it.
            ("heat passed", |a| {
                a.connections[0].heat = HeatPass::Conductance(10.0);
            }),
        ],
    );
}

#[test]
fn a_limit_of_friction_counts() {
    let mut ws = bar();
    let a = ws.cx.doc.analysis_mut().unwrap();
    a.connections[0].behaviour = Behaviour::Friction(0.2);
    all_count(
        &ws,
        &[("most friction", |a| {
            a.connections[0].most_friction = Some(5.0);
        })],
    );
}

#[test]
fn every_input_of_heat_counts() {
    let mut ws = bar();
    ws.cx.doc.analysis_mut().unwrap().studies[0].kind = StudyKind::HeatSteady;
    all_count(
        &ws,
        &[
            // The conductivity is a table: it is read at this temperature.
            ("temperature", |a| a.temperature = Some(200.0)),
            ("heat passed", |a| {
                a.connections[0].heat = HeatPass::Conductance(10.0);
            }),
        ],
    );
}

/// What a result handed on is read as.
#[test]
fn every_way_a_result_is_taken_counts() {
    let mut ws = bar();
    let a = ws.cx.doc.analysis_mut().unwrap();
    let mut from = a.studies[0].clone();
    from.id = a.new_id();
    a.studies[0].inputs.push(Input::new(from.id, SOLUTION));
    a.studies.push(from);
    all_count(
        &ws,
        &[
            ("the study it is from", |a| {
                a.studies[1].loads[0].what = Load::Pressure(3.0);
            }),
            ("what", |a| a.studies[0].inputs[0].what = "other".into()),
            ("factor", |a| a.studies[0].inputs[0].factor = 2.0),
            ("moment", |a| {
                a.studies[0].inputs[0].moment = Moment::At(1.0);
            }),
            ("free at", |a| a.studies[0].inputs[0].free_at = Some(80.0)),
            ("by place", |a| a.studies[0].inputs[0].by_place = true),
            ("both ways", |a| a.studies[0].inputs[0].both_ways = true),
            ("to", |a| {
                a.studies[0].inputs[0].to = Some(a.studies[0].loads[0].id);
            }),
        ],
    );
}

/// Of a material with a grain more counts than the two numbers of one without.
#[test]
fn stiffness_along_the_grain_counts() {
    let mut ws = bar();
    let a = ws.cx.doc.analysis_mut().unwrap();
    let id = own_material(a, builtin("Red oak").unwrap());
    a.bodies[0].material = Some(id);
    a.bodies[0].grain = Some(Grain::default());
    all_count(
        &ws,
        &[
            ("where it points", |a| {
                a.bodies[0].grain = Some(Grain {
                    angle: 30.0,
                    ..Grain::default()
                });
            }),
            ("stiffness in shear", |a| {
                let own = a.materials.last_mut().unwrap();
                let mut data = own.material.full_data();
                let Some(Elasticity::Orthotropic(of)) = &mut data.elasticity else {
                    panic!("wood has directions");
                };
                of.shear.swap(0, 2);
                own.material = Material::from_data(&data);
            }),
        ],
    );
}

/// The same through the program: a result asks to be computed again.
#[test]
fn a_new_conductivity_puts_the_heat_out_of_date() {
    let mut ws = bar();
    ws.cx.doc.analysis_mut().unwrap().studies[0].kind = StudyKind::HeatSteady;
    let before = after(&ws, |_| {});
    change_material(&mut ws, |_| {});
    assert_eq!(
        after(&ws, |_| {}),
        before,
        "the same values, kept elsewhere"
    );
    change_material(&mut ws, |m| m.conductivity = None);
    assert_ne!(after(&ws, |_| {}), before);
}

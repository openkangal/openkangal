// SPDX-License-Identifier: AGPL-3.0-or-later
//! The document the tests work on: a wall bracket with two statics, two
//! frequency studies (one prestressed), a thermal study and the static it
//! heats, all on one mesh; and a cover with a mesh and a static of its
//! own. The thermal kinds are made up here: a new kind needs nothing else.

use crate::*;
use serde_json::{json, Value};
use std::collections::BTreeSet;

struct Heat {
    key: &'static str,
    base: &'static str,
    axis: &'static [FieldInfo],
}

const fn temperature(axis: Axis) -> FieldInfo {
    FieldInfo {
        name: "temperature",
        unit: "K",
        place: FieldPlace::Node,
        shape: FieldShape::Scalar,
        axis,
    }
}

const HEAT: &[ConditionRule] = &[ConditionRule {
    key: "fixed_temperature",
    role: Role::Restraint,
    on_support: true,
    values: &["temperature"],
    properties: &[],
}];

impl StudyKind for Heat {
    fn key(&self) -> &'static str {
        self.key
    }
    fn base_name(&self) -> &'static str {
        self.base
    }
    fn conditions(&self) -> &'static [ConditionRule] {
        HEAT
    }
    fn missing(&self, _: &Study) -> Vec<Missing> {
        Vec::new()
    }
    fn reads(&self, _: &Study) -> Reads {
        Reads {
            properties: vec!["conductivity"],
            options: Vec::new(),
        }
    }
    fn fields(&self) -> &'static [FieldInfo] {
        self.axis
    }
}

static STEADY: Heat = Heat {
    key: "thermal_steady",
    base: "Thermal",
    axis: &[temperature(Axis::Single)],
};
static TRANSIENT: Heat = Heat {
    key: "thermal_transient",
    base: "Thermal Transient",
    axis: &[temperature(Axis::Time)],
};

pub fn kinds() -> Kinds {
    Kinds::builtin().with(&STEADY).with(&TRANSIENT)
}

pub fn settings(v: Value) -> Settings {
    match v {
        Value::Object(map) => map,
        _ => panic!("settings are an object"),
    }
}

pub fn face(n: u64) -> Support {
    Support {
        label: format!("Pad.1\\Side.{n}"),
        reference: settings(json!({ "body": 4, "face": n })),
    }
}

/// The document with what a session holds beside it, and results that
/// exist only as counts.
#[derive(Clone)]
pub struct Bench {
    pub kinds: Kinds,
    pub doc: Analysis,
    pub known: Known,
    pub failures: Failures,
    /// The results whose data can be read.
    pub data: BTreeSet<(ItemId, String)>,
    /// Items whose computation fails, and one that is stopped in.
    pub fails: BTreeSet<ItemId>,
    pub stop_in: Option<ItemId>,
}

impl Bench {
    /// Nothing computed yet.
    pub fn new() -> Bench {
        let kinds = kinds();
        let mut doc = Analysis::new();
        let bracket = doc.add_geometry("Bracket");
        let cover = doc.add_geometry("Cover");
        let mut known = Known::default();
        let mut uses = Vec::new();
        for (g, shape, size) in [(bracket, "bracket v1", 4.0), (cover, "cover v1", 2.0)] {
            let (material, mesh) = (doc.add_material(g), doc.add_mesh(g));
            doc.mesh_mut(mesh).unwrap().settings = settings(json!({ "size": size }));
            uses.push(Uses {
                geometry: Some(g),
                material: Some(material),
                mesh: Some(mesh),
            });
            known.geometries.insert(
                g,
                GeometryNow {
                    shape: Ok(shape.into()),
                    changed: false,
                },
            );
            let steel = [
                (property::YOUNG_MODULUS, 210_000.0),
                (property::POISSON_RATIO, 0.3),
                (property::DENSITY, 7850.0),
                (property::THERMAL_EXPANSION, 1.2e-5),
                ("conductivity", 50.0),
                ("yield_strength", 235.0),
            ];
            let values = steel.map(|(k, v)| (k.to_owned(), json!(v)));
            let bodies = [("PartBody".to_owned(), values.into())].into();
            known.materials.insert(material, MaterialNow { bodies });
        }
        let mut b = Bench {
            kinds,
            doc,
            known,
            failures: Failures::new(),
            data: BTreeSet::new(),
            fails: BTreeSet::new(),
            stop_in: None,
        };
        let on_bracket = uses[0];
        for kind in ["static", "static", "frequency", "frequency"] {
            b.study(kind, on_bracket);
        }
        b.study("thermal_steady", on_bracket);
        b.study("static", on_bracket);
        b.study("static", uses[1]);
        for name in ["Static.1", "Static.2", "Frequency.1", "Frequency.2"] {
            b.condition(name, "clamp", "Clamp", 1, json!({}));
        }
        for name in ["Static.3", "Static.4"] {
            b.condition(name, "clamp", "Clamp", 1, json!({}));
        }
        b.condition(
            "Static.1",
            "pressure",
            "Pressure",
            2,
            json!({ "pressure": 2.5 }),
        );
        let g = json!({ "acceleration": [0, 0, -9810.0] });
        b.condition("Static.2", "acceleration", "Acceleration", 0, g);
        let force = json!({ "force": [0, 0, -100] });
        b.condition("Static.4", "distributed_force", "Force", 3, force);
        let hot = json!({ "temperature": 353.15 });
        b.condition("Thermal.1", "fixed_temperature", "Temperature", 1, hot);
        let heated = b.id("Static.3");
        let study = b.doc.study_mut(heated).unwrap();
        study.options = settings(json!({ "reference_temperature": 293.15 }));
        b.link("Static.1", "Frequency.2", Quantity::StressState)
            .unwrap();
        b.link("Thermal.1", "Static.3", Quantity::Temperature)
            .unwrap();
        assert_eq!(check(&b.doc, &b.kinds), Ok(()));
        b
    }

    /// Everything computed.
    pub fn computed() -> Bench {
        let mut b = Bench::new();
        b.compute(&Targets::All);
        assert_eq!(b.stale(), Vec::<String>::new());
        b
    }

    fn study(&mut self, kind: &str, uses: Uses) -> ItemId {
        self.doc.add_study(&self.kinds, kind, uses).unwrap()
    }

    /// A condition of the study named `study`, on face `on` unless 0.
    pub fn condition(
        &mut self,
        study: &str,
        kind: &str,
        base: &str,
        on: u64,
        values: Value,
    ) -> ItemId {
        let supports = if on == 0 { vec![] } else { vec![face(on)] };
        let id = self.id(study);
        self.doc
            .add_condition(&self.kinds, id, kind, base, supports, settings(values))
            .unwrap()
    }

    pub fn link(&mut self, from: &str, to: &str, what: Quantity) -> Result<(), Problem> {
        let (from, to) = (self.id(from), self.id(to));
        self.doc.link(&self.kinds, to, Feed::new(from, what))
    }

    fn names(&self) -> Vec<(ItemId, String)> {
        let d = &self.doc;
        let mut out: Vec<(ItemId, String)> = Vec::new();
        out.extend(d.geometries.iter().map(|i| (i.id, i.name.clone())));
        out.extend(d.materials.iter().map(|i| (i.id, i.name.clone())));
        out.extend(d.meshes.iter().map(|i| (i.id, i.name.clone())));
        out.extend(d.studies.iter().map(|i| (i.id, i.name.clone())));
        let conditions = d.studies.iter().flat_map(|s| &s.conditions);
        out.extend(conditions.map(|c| (c.id, c.name.clone())));
        out
    }

    /// The id of what is named `name`.
    pub fn id(&self, name: &str) -> ItemId {
        let found = self.names().into_iter().find(|n| n.1 == name);
        found.unwrap_or_else(|| panic!("no {name}")).0
    }

    pub fn name(&self, id: ItemId) -> String {
        let found = self.names().into_iter().find(|n| n.0 == id);
        found.unwrap_or_else(|| panic!("no item {id}")).1
    }

    /// The values of the condition named `name`.
    pub fn values(&mut self, name: &str) -> &mut Settings {
        let id = self.id(name);
        &mut self.doc.condition_mut(id).unwrap().values
    }

    /// Value `property` of the bracket's material.
    pub fn property(&mut self, property: &str, value: Value) {
        let id = self.id("Material.1");
        let bodies = &mut self.known.materials.get_mut(&id).unwrap().bodies;
        let body = bodies.get_mut("PartBody").unwrap();
        body.insert(property.to_owned(), value);
    }

    pub fn states(&self) -> States {
        States::work_out(&self.doc, &self.kinds, &self.known, &self.failures)
    }

    pub fn status(&self, name: &str) -> Status {
        self.states().status(self.id(name)).unwrap().clone()
    }

    /// The meshes and studies that are not up to date, by name.
    pub fn stale(&self) -> Vec<String> {
        let states = self.states();
        let meshes = self.doc.meshes.iter().map(|m| m.id);
        let studies = self.doc.studies.iter().map(|s| s.id);
        (meshes.chain(studies))
            .filter(|id| !states.is_up_to_date(*id))
            .map(|id| self.name(id))
            .collect()
    }

    pub fn plan(&self, targets: &Targets) -> Plan {
        let at_hand = |id: ItemId, stamp: &str| self.data.contains(&(id, stamp.to_owned()));
        plan(&self.doc, &self.states(), targets, &at_hand)
    }

    /// Computes; every step checks that what it reads can be read.
    pub fn compute(&mut self, targets: &Targets) -> Report {
        let plan = self.plan(targets);
        let (data, fails, stop_in) = (&mut self.data, &self.fails, self.stop_in);
        let report = run(plan, &mut |step| {
            for i in &step.inputs {
                assert!(data.contains(&(i.item, i.stamp.clone())), "{step:?}");
            }
            if stop_in == Some(step.item) {
                return Outcome::Cancelled;
            }
            if fails.contains(&step.item) {
                return Outcome::Failed("no pivot".into());
            }
            data.insert((step.item, step.stamp.clone()));
            Outcome::Done(settings(json!({ "nodes": 1000 })))
        });
        report.store(&mut self.doc, &mut self.failures);
        report
    }

    /// The names of what `report` made: meshes and solutions.
    pub fn made(&self, report: &Report) -> (Vec<String>, Vec<String>) {
        let of = |kind| {
            (report.finished.iter())
                .filter(|f| f.kind == kind)
                .map(|f| self.name(f.item))
                .collect()
        };
        (of(StepKind::Mesh), of(StepKind::Solve))
    }
}

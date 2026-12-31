// SPDX-License-Identifier: AGPL-3.0-or-later
//! What an analysis knows of the mechanisms of its product
//! (docs/design/motion.md, "From the product"): which solids move together,
//! where the joints are, the faces they are held by and the laws of their
//! commands. Worked out when the product changes, with the solids.

use crate::analysis::shown_id;
use crate::asm_constraint::ConstraintKind;
use crate::asm_datum::ElementName;
use crate::asm_flexible::AsBuilt;
use crate::doc::{Document, FeatureId};
use crate::kinematics::analysis::part_name;
use crate::kinematics::command_law::{Law, Laws, WrittenLaw};
use crate::kinematics::geometry::Geometry;
use crate::kinematics::machine::Machine;
use crate::kinematics::{Joint, JointId, Mechanism};
use crate::naming::{FaceName, SubName};
use crate::product::Product;
use crate::session::Session;
use crate::workspace::assembly::Origin;
use serde::{Deserialize, Serialize};
use std::collections::BTreeMap;
use std::sync::Arc;

/// A mechanism of the analysed product as it stands.
#[derive(Clone, Debug)]
pub struct MechanismNow {
    pub mechanism: Mechanism,
    /// `None`: it has no parts.
    pub geometry: Option<Geometry>,
    /// The name of each group of the geometry: that of its first component.
    pub names: Vec<String>,
    /// The solids by the ids they are shown under, with their groups.
    pub members: BTreeMap<FeatureId, usize>,
    /// The faces the constraints of each joint stand on.
    pub faces: Vec<(JointId, FeatureId, FaceName)>,
    laws: Option<Arc<Laws>>,
    /// Why the laws of its commands cannot be used.
    pub law_fails: Option<String>,
    /// The joints that do not work, with the text key of why.
    pub broken: Vec<(String, &'static str)>,
    /// Do all joints hold where the parts are?
    pub holds: bool,
    /// What decides its motion, for the stamp of a study.
    pub print: String,
}

/// A [`MechanismNow`] for another process.
#[derive(Serialize, Deserialize)]
pub(crate) struct WrittenMechanism {
    mechanism: Mechanism,
    geometry: Option<Geometry>,
    names: Vec<String>,
    members: Vec<(FeatureId, usize)>,
    faces: Vec<(JointId, FeatureId, FaceName)>,
    laws: Option<Vec<WrittenLaw>>,
    law_fails: Option<String>,
    broken: Vec<(String, String)>,
    holds: bool,
    print: String,
}

/// Parts may be this far from where the joints hold, mm.
const OFF: f64 = 1e-4;
/// The size of a part a turn counts for, mm.
const REACH: f64 = 100.0;
/// A law is written into the stamp by its values at so many times, s apart.
const LOOKS: usize = 24;
const APART: f64 = 0.137;

impl MechanismNow {
    pub fn joint(&self, id: JointId) -> Option<&Joint> {
        self.mechanism.joint(id)
    }

    /// The number of the command of joint `id` among the driven joints.
    fn command_of(&self, id: JointId) -> Option<usize> {
        let mut driven = self.mechanism.joints.iter().filter(|j| j.command.is_some());
        driven.position(|j| j.id == id)
    }

    /// The law of the command of joint `id` when it is a table, with its own
    /// speed and acceleration.
    pub fn table_of(&self, id: JointId) -> Option<Law> {
        let laws = self.laws.as_ref()?;
        laws.table_of(self.command_of(id)?).cloned()
    }

    /// The law of the command of joint `id`: its value at a time in seconds,
    /// not a number where the formula gives none.
    pub fn law_of(&self, id: JointId) -> Option<impl Fn(f64) -> f64 + Send + Sync + 'static> {
        let laws = self.laws.clone()?;
        self.joint(id)?.law.as_ref()?;
        let own = self.command_of(id)?;
        Some(move |t: f64| {
            let all = laws.at(t).unwrap_or_default();
            let value = all.into_iter().find(|v| v.0 == own);
            value.map_or(f64::NAN, |v| v.1)
        })
    }

    fn of(
        doc: &Document,
        p: &Product,
        built: &AsBuilt,
        m: &Mechanism,
        shown: &dyn Fn(FeatureId) -> Option<FeatureId>,
        placed: &[(FeatureId, &Origin)],
    ) -> MechanismNow {
        let machine = Machine::new(p, built, m);
        let geometry = machine.geometry(m);
        let mut names = Vec::new();
        let mut members = BTreeMap::new();
        if let Some(g) = &geometry {
            let first = |group: &Vec<_>| group.first().map(|c| part_name(p, built, *c));
            names.extend(
                g.groups
                    .iter()
                    .map(|group| first(group).unwrap_or_default()),
            );
            for (id, o) in placed {
                let body = o.path.split_first();
                let body = body.and_then(|(c, below)| p.mover(m.owner, *c, below));
                if let Some(group) = body.and_then(|c| g.group_of(c)) {
                    members.insert(*id, group);
                }
            }
        }
        let mut faces = Vec::new();
        for j in &m.joints {
            let own = j.constraints.iter().filter_map(|id| p.constraint(*id));
            let held = own.filter(|k| k.kind != ConstraintKind::FixTogether);
            for r in held.flat_map(|k| &k.elements) {
                let ElementName::Topology(SubName::Face(name)) = &r.name else {
                    continue;
                };
                let on = built.shape_of(r).and_then(|s| shown(s.feature));
                faces.extend(on.map(|id| (j.id, id, *name)));
            }
        }
        let (laws, law_fails) = match Laws::of(doc, m) {
            Ok(laws) => (laws.map(Arc::new), None),
            Err(why) => (None, Some(why.text(crate::i18n::Lang::default()))),
        };
        let name = |id: JointId| m.joint(id).map_or_else(String::new, |j| j.name.clone());
        let broken = machine.broken.iter().map(|(id, why)| (name(*id), *why));
        let mut now = MechanismNow {
            mechanism: m.clone(),
            geometry,
            names,
            members,
            faces,
            laws,
            law_fails,
            broken: broken.collect(),
            holds: machine.assembled && machine.off(p, REACH) < OFF,
            print: String::new(),
        };
        now.print = now.printed();
        now
    }

    pub(crate) fn written(&self) -> WrittenMechanism {
        let broken = self.broken.iter();
        WrittenMechanism {
            mechanism: self.mechanism.clone(),
            geometry: self.geometry.clone(),
            names: self.names.clone(),
            members: self.members.iter().map(|(id, g)| (*id, *g)).collect(),
            faces: self.faces.clone(),
            laws: self.laws.as_ref().map(|l| l.written().to_vec()),
            law_fails: self.law_fails.clone(),
            broken: broken.map(|(j, why)| (j.clone(), (*why).into())).collect(),
            holds: self.holds,
            print: self.print.clone(),
        }
    }

    /// `None`: a law in it is no formula.
    pub(crate) fn from_written(w: WrittenMechanism) -> Option<MechanismNow> {
        let laws = w.laws.map(Laws::from_written).transpose().ok()?;
        let broken = w.broken.into_iter();
        Some(MechanismNow {
            mechanism: w.mechanism,
            geometry: w.geometry,
            names: w.names,
            members: w.members.into_iter().collect(),
            faces: w.faces,
            laws: laws.map(Arc::new),
            law_fails: w.law_fails,
            broken: broken
                .map(|(j, why)| (j, crate::intern::text(&why)))
                .collect(),
            holds: w.holds,
            print: w.print,
        })
    }

    /// All that decides its motion but the names.
    fn printed(&self) -> String {
        let joint = |j: &Joint| {
            let mut own = j.clone();
            own.name.clear();
            // How many turns it stands at comes with the geometry.
            own.turned = 0.0;
            own.law = None;
            serde_json::to_string(&own).unwrap_or_default()
        };
        let joints: String = self.mechanism.joints.iter().map(joint).collect();
        let looks = (0..LOOKS).map(|k| k as f64 * APART);
        let laws = self.laws.iter();
        let laws: Vec<_> = laws
            .flat_map(|l| looks.clone().map(|t| l.at(t).unwrap_or_default()))
            .collect();
        let text = format!("{joints} {:?} {:?} {laws:?}", self.geometry, self.members);
        crate::drawing::fingerprint(&text)
    }
}

/// The mechanisms of the product `s` holds. `origins`: where each solid of
/// its view comes from.
pub(crate) fn of_product(s: &Session, origins: &[Origin]) -> Vec<MechanismNow> {
    let doc: &Document = &s.cx.doc;
    let Some(built) = AsBuilt::of(&s.cx) else {
        return Vec::new();
    };
    // Where the solids are drawn.
    let p = built.placed;
    let of_view = |feature: FeatureId| {
        let shapes = s.assembly.shapes.iter().zip(origins);
        let mut own = shapes.filter(|(shape, _)| shape.feature == feature);
        own.next().map(|(_, o)| shown_id(&o.path, o.body))
    };
    let placed: Vec<(FeatureId, &Origin)> = (origins.iter())
        .map(|o| (shown_id(&o.path, o.body), o))
        .collect();
    (p.mechanisms.iter())
        .map(|m| MechanismNow::of(doc, p, &built, m, &of_view, &placed))
        .collect()
}

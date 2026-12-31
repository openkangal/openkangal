// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a kind of study takes and gives in a chain, read from its
//! description (docs/patterns/study-kinds.md): a kind made later has its
//! block without anything here.

use super::quantities::travels;
use crate::analysis::{
    leaves, measured, Analysis, Basis, ChartForm, CourseForm, Feed, FeedChoice, Held, LeafValue,
    Shown, Study, StudyKind, TableForm,
};
use crate::blocks::offered;
use crate::units::Quantity;

/// The pressure on the walls of a flow, among the results that travel.
pub(crate) const PRESSURE: &str = "pressure";
pub(crate) const MATERIAL: &str = "material";
pub(crate) const CONDITIONS: &str = "conditions";
pub(crate) const CURVE: &str = "curve";
pub(crate) const MOMENT: &str = "moment";
pub(crate) const STEPS: &str = "steps";
/// Which of several places of a body in the other analysis is meant.
pub(crate) const PLACE: &str = "place";
/// What each state of a study computed in several is at.
pub(crate) const STATES: &str = "states";

/// What goes into a study.
#[derive(Clone)]
pub(crate) enum Takes {
    /// A value of its kind, by its place.
    Setting {
        path: String,
        value: LeafValue,
    },
    Conditions,
    Material,
    Curve,
    /// A size over time of a described kind.
    Course(&'static CourseForm),
    /// Of a result over time, which moment goes in.
    Moment,
    /// Where the body stands several times in the analysis a result comes
    /// from, which one it is, from 1.
    Place,
    Feed(&'static Feed),
    Pressure,
}

/// What comes out of it.
#[derive(Clone, Copy)]
pub(crate) enum GivesOut {
    /// A number of its kind, or of any study.
    Number {
        several: bool,
    },
    /// A result other studies take whole.
    Result,
    Table(&'static TableForm),
    Chart(&'static ChartForm),
    /// What its steps are at.
    Steps,
    /// What its states are at (`states.rs`).
    States,
    /// The largest value of a field on each step.
    History(Shown),
}

#[derive(Clone)]
pub(crate) struct Port<T> {
    pub name: String,
    pub role: T,
    /// What may travel on it; none: anything of its type.
    pub what: Option<&'static str>,
    /// The text key of its name, where the kind has one.
    pub key: Option<&'static str>,
}

/// A study of `kind` as it is made.
fn example(kind: StudyKind) -> Option<Study> {
    let mut a = Analysis::new();
    let mesh = a.meshes.first()?.id;
    let id = a.add_study(kind, mesh, None);
    a.study(id).cloned()
}

/// What `kind` takes. No two have the same name.
pub(crate) fn inputs(kind: StudyKind) -> Vec<Port<Takes>> {
    let plain = |name: &str, role, what| Port {
        name: name.to_owned(),
        role,
        what,
        key: None,
    };
    let about = kind.about();
    let mut out = Vec::new();
    for f in about.feeds {
        out.push(Port {
            key: Some(f.name),
            ..plain(f.what, Takes::Feed(f), Some(f.carries()))
        });
    }
    if kind.is_loaded_from_elsewhere() {
        out.push(plain(PRESSURE, Takes::Pressure, Some(WALL_PRESSURE)));
        out.push(plain(PLACE, Takes::Place, None));
    }
    let over_time = about.feeds.iter().any(|f| f.choice == FeedChoice::Moment);
    if over_time || kind.is_loaded_from_elsewhere() {
        out.push(plain(MOMENT, Takes::Moment, Some("a time")));
    }
    if about.loads.is_some() || about.held != Held::Not {
        out.push(plain(CONDITIONS, Takes::Conditions, Some(CONDITION)));
    }
    if !matches!(about.basis, Basis::Solutions | Basis::Numbers) {
        out.push(plain(MATERIAL, Takes::Material, None));
    }
    if kind.has_table() || matches!(kind, StudyKind::Fatigue(_)) {
        out.push(plain(CURVE, Takes::Curve, None));
    }
    for c in CourseForm::all_of(kind) {
        out.push(Port {
            key: Some(c.key),
            ..plain(&format!("{}_course", c.setting), Takes::Course(c), None)
        });
    }
    // Which form a described kind is of is no value of it.
    let own = leaves(&kind).into_iter();
    let own = own.filter(|l| l.path != "Form.form");
    for leaf in own {
        let what = measured(&kind, &leaf.path).and_then(|(q, _)| travels(q));
        let name = free_name(&leaf.path, |n| out.iter().any(|p| p.name == n));
        let role = Takes::Setting {
            path: leaf.path,
            value: leaf.value,
        };
        out.push(plain(&name, role, what));
    }
    out
}

/// What travels from a Condition Value block.
pub(crate) const CONDITION: &str = "a condition";
/// What travels as [`PRESSURE`].
pub(crate) const WALL_PRESSURE: &str = "the pressure on walls";

/// The last part of a path, with as many before it as tell it apart.
fn free_name(path: &str, taken: impl Fn(&str) -> bool) -> String {
    let parts: Vec<&str> = path.split('.').collect();
    let of = |n: usize| parts[parts.len() - n..].join("_");
    let mut all = (1..=parts.len()).map(of);
    all.find(|n| !taken(n)).unwrap_or_else(|| path.to_owned())
}

/// Every result some kind takes whole.
fn feeds() -> Vec<&'static Feed> {
    StudyKind::all_new().flat_map(|k| k.about().feeds).collect()
}

/// What `kind` gives. No two have the same name.
pub(crate) fn outputs(kind: StudyKind) -> Vec<Port<GivesOut>> {
    let Some(study) = example(kind) else {
        return Vec::new();
    };
    let mut out: Vec<Port<GivesOut>> = Vec::new();
    let mut add = |name: String, role, what, key| {
        if out.iter().all(|p| p.name != name) {
            out.push(Port {
                name,
                role,
                what,
                key,
            });
        }
    };
    let gives = kind.about().gives;
    // A flow gives heat to others once it is set to have some, an impact the
    // unbalance once something is thrown: a block is of its kind, not of one
    // setting, so it always has the port. A study that is not set so is
    // refused with the reason when it is led on.
    let set = example(kind.giving_all());
    let from = |f: &&Feed| (f.from)(&study) || set.as_ref().is_some_and(f.from);
    for f in feeds().into_iter().filter(from) {
        add(
            f.carries().to_owned(),
            GivesOut::Result,
            Some(f.carries()),
            Some(f.name),
        );
    }
    if gives.fields.contains(&Shown::FlowPressure) {
        let what = Some(WALL_PRESSURE);
        add(PRESSURE.to_owned(), GivesOut::Result, what, None);
    }
    for n in offered(&study) {
        let several = gives.numbers.iter().any(|g| g.id == n.id && g.several);
        let role = GivesOut::Number { several };
        add(n.id.to_owned(), role, travels(n.quantity), Some(n.name));
    }
    if let Some((key, q)) = gives.step {
        add(STEPS.to_owned(), GivesOut::Steps, travels(q), Some(key));
        for f in gives.fields {
            if let (Some(_), Some(id)) = (f.quantity(), field_id(*f)) {
                let name = format!("{id}_history");
                add(name, GivesOut::History(*f), None, None);
            }
        }
    }
    if let Some(form) = kind.form() {
        for t in form.of.tables {
            let role = GivesOut::Table(t);
            add(format!("{}_table", t.id), role, None, Some(t.name));
        }
        for c in form.of.charts {
            let role = GivesOut::Chart(c);
            add(format!("{}_curve", c.id), role, None, Some(c.name));
        }
    }
    add(STATES.to_owned(), GivesOut::States, None, None);
    out
}

/// `VonMises` as `von_mises`; the name of its own of a described one.
fn field_id(f: Shown) -> Option<String> {
    let written = serde_json::to_value(f).ok()?;
    let name = match &written {
        serde_json::Value::String(name) => name.as_str(),
        serde_json::Value::Object(own) => own.values().next()?.as_str()?,
        _ => return None,
    };
    let mut out = String::new();
    for c in name.chars() {
        if c.is_ascii_uppercase() && !out.is_empty() {
            out.push('_');
        }
        out.push(c.to_ascii_lowercase());
    }
    Some(out)
}

/// The unit the numbers of `kind` called `id` are held in.
pub(crate) fn quantity_of(kind: StudyKind, id: &str) -> Option<Quantity> {
    let all = offered(&example(kind)?);
    all.iter().find(|n| n.id == id).map(|n| n.quantity)
}

/// In what the numbers on `port` of a study block of `kind` are.
pub(crate) fn measures(kind: StudyKind, port: &str) -> Option<Quantity> {
    if let Some(p) = inputs(kind).into_iter().find(|p| p.name == port) {
        return match p.role {
            Takes::Setting { path, .. } => measured(&kind, &path).map(|(q, _)| q),
            Takes::Moment => Some(Quantity::Time),
            _ => None,
        };
    }
    if port == STEPS {
        return kind.about().gives.step.map(|(_, q)| q);
    }
    quantity_of(kind, port)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::collections::BTreeSet;

    #[test]
    fn every_kind_has_ports_with_names_of_their_own() {
        for kind in StudyKind::all_new() {
            let name = kind.about().command;
            let inputs: Vec<String> = inputs(kind).into_iter().map(|p| p.name).collect();
            let is_form = |p: &Port<Takes>| matches!(&p.role, Takes::Setting { path, .. } if path == "Form.form");
            assert!(!super::inputs(kind).iter().any(is_form), "{name}");
            let outputs: Vec<String> = outputs(kind).into_iter().map(|p| p.name).collect();
            for all in [&inputs, &outputs] {
                let once: BTreeSet<&String> = all.iter().collect();
                assert_eq!(once.len(), all.len(), "{name}: {all:?}");
            }
            assert!(!outputs.is_empty(), "{name} gives nothing");
        }
    }

    #[test]
    fn what_one_kind_takes_another_one_gives() {
        let given: BTreeSet<String> = StudyKind::all_new()
            .flat_map(|k| outputs(k).into_iter().map(|p| p.name))
            .collect();
        let taken = feeds().into_iter().map(Feed::carries);
        let missing: BTreeSet<&str> = taken.filter(|name| !given.contains(*name)).collect();
        assert!(missing.is_empty(), "nothing gives {missing:?}");
    }

    /// The port is there before the study is set to have heat.
    #[test]
    fn a_flow_can_lead_its_heat_on() {
        let mut kinds = StudyKind::all_new().filter(|k| k.flowing().is_some());
        let film = |k: StudyKind| outputs(k).iter().any(|p| p.name == crate::analysis::FILM);
        assert!(kinds.all(film));
        assert!(!film(StudyKind::Static));
    }

    /// So is that of an impact before something is thrown.
    #[test]
    fn an_impact_can_lead_on_what_is_left() {
        // By what travels: the charge left in a battery is a number of the same name.
        let left =
            |k: &StudyKind| (outputs(*k).iter()).any(|p| p.what == Some(crate::analysis::LEFT));
        let own: Vec<StudyKind> = StudyKind::all_new().filter(left).collect();
        assert!(matches!(own[..], [StudyKind::Impact(h)] if h.thrown.is_none()));
    }

    #[test]
    fn a_static_case_takes_heat_and_pressure() {
        let all = inputs(StudyKind::Static);
        let has = |name: &str| all.iter().any(|p| p.name == name);
        assert!(has(crate::analysis::TEMPERATURE) && has(PRESSURE) && has(CONDITIONS));
        let gives = outputs(StudyKind::Static);
        let role = |name: &str| gives.iter().find(|p| p.name == name).map(|p| p.role);
        assert!(matches!(
            role("max_von_mises"),
            Some(GivesOut::Number { several: false })
        ));
        assert!(matches!(
            role(crate::analysis::LOADED),
            Some(GivesOut::Result)
        ));
    }

    #[test]
    fn a_setting_is_an_input_by_its_own_name() {
        let all = inputs(StudyKind::Frequency { modes: 6 });
        let modes = all.iter().find(|p| p.name == "modes").unwrap();
        assert!(matches!(&modes.role, Takes::Setting { path, .. } if path == "Frequency.modes"));
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! The checks of one condition, and of all conditions of a study together.
//! Design note: docs/design/analysis-conditions.md.

use super::conflict::{self, Entry};
use super::{
    Condition, ConditionSet, Direction, DirectionNeed, Finding, Holds, Host, KindSpec, Quantity,
    Reason,
};
use super::{Support, SupportNeed, Value, Zero, HELD};
use crate::selection::{follow_all, EntityKind, EntityRef, SelectionSet};

/// What a condition stands on now.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Supports {
    /// Nothing was picked and the kind takes the whole model then.
    pub whole: bool,
    /// The entities, each once.
    pub members: Vec<EntityRef>,
    pub reasons: Vec<Reason>,
}

/// Follows the supports and named selections of a condition to the model.
pub fn resolve_supports(
    c: &Condition,
    spec: &KindSpec,
    selections: &SelectionSet,
    host: &dyn Host,
) -> Supports {
    let mut out = Supports::default();
    if c.supports.is_empty() {
        match spec.support_need {
            SupportNeed::Some => out.reasons.push(Reason::MissingSupport),
            SupportNeed::WholeOrSome => out.whole = true,
        }
        return out;
    }
    let mut lost = Vec::new();
    let mut found = Vec::new();
    for support in &c.supports {
        match support {
            Support::Entity(e) => {
                let now = follow_all(std::slice::from_ref(e), host);
                lost.extend(now.lost.iter().map(|e| e.shown().to_string()));
                found.extend(now.found);
            }
            Support::Selection(id) => match selections.get(*id) {
                None => out.reasons.push(Reason::SelectionMissing(*id)),
                Some(s) => {
                    let now = s.resolve(host);
                    let reason = |problem| Reason::Selection {
                        name: s.name.clone(),
                        problem,
                    };
                    out.reasons.extend(now.problems.into_iter().map(reason));
                    found.extend(now.members);
                }
            },
        }
    }
    if !lost.is_empty() {
        out.reasons.push(Reason::SupportLost(lost));
    }
    crate::selection::add_new(&mut out.members, found);
    for e in &out.members {
        let support = e.shown().to_string();
        if !spec.supports.contains(&e.kind) {
            out.reasons.push(Reason::WrongSupport {
                support,
                kind: e.kind,
            });
        } else if e.kind == EntityKind::Face && !spec.shapes.is_empty() {
            if let Some(shape) = host.shape(e).filter(|s| !spec.shapes.contains(s)) {
                out.reasons.push(Reason::WrongShape { support, shape });
            }
        }
    }
    out
}

/// Everything wrong or doubtful with one condition by itself, for its dialog.
/// It does not ask whether the condition is on.
pub fn check_condition(c: &Condition, selections: &SelectionSet, host: &dyn Host) -> Vec<Finding> {
    let reasons = match c.spec() {
        None => vec![Reason::UnknownKind(c.kind.clone())],
        Some(spec) => {
            let supports = resolve_supports(c, spec, selections, host);
            own_reasons(c, spec, &supports, host)
        }
    };
    reasons
        .into_iter()
        .map(|reason| Finding {
            condition: c.id,
            reason,
        })
        .collect()
}

/// Everything wrong or doubtful with the conditions that are on, one by one
/// and against each other.
pub fn check_set(set: &ConditionSet, selections: &SelectionSet, host: &dyn Host) -> Vec<Finding> {
    let mut findings = Vec::new();
    let mut entries = Vec::new();
    for c in set.iter().filter(|c| c.on) {
        let Some(spec) = c.spec() else {
            findings.push(Finding {
                condition: c.id,
                reason: Reason::UnknownKind(c.kind.clone()),
            });
            continue;
        };
        let supports = resolve_supports(c, spec, selections, host);
        let own = own_reasons(c, spec, &supports, host);
        findings.extend(own.into_iter().map(|reason| Finding {
            condition: c.id,
            reason,
        }));
        entries.push(Entry {
            condition: c,
            spec,
            supports,
        });
    }
    findings.extend(conflict::find(&entries, host));
    findings
}

fn own_reasons(
    c: &Condition,
    spec: &'static KindSpec,
    supports: &Supports,
    host: &dyn Host,
) -> Vec<Reason> {
    let mut out = supports.reasons.clone();
    check_choices(c, spec, &mut out);
    check_values(c, spec, host, &mut out);
    check_direction(c, spec, supports, host, &mut out);
    if restrains_nothing(c, spec, host) {
        out.push(Reason::RestrainsNothing);
    }
    out
}

fn check_choices(c: &Condition, spec: &KindSpec, out: &mut Vec<Reason>) {
    for (key, option) in &c.choices {
        let known = spec
            .choice(key)
            .is_some_and(|s| s.options.iter().any(|o| o.0 == option));
        if !known {
            out.push(Reason::UnknownChoice {
                key: key.clone(),
                option: option.clone(),
            });
        }
    }
}

fn check_values(c: &Condition, spec: &'static KindSpec, host: &dyn Host, out: &mut Vec<Reason>) {
    let unknown = c.values.keys().filter(|k| spec.value(k).is_none());
    out.extend(unknown.map(|k| Reason::UnknownValue(k.clone())));
    // The label of the first value that could do something, while all are zero.
    let mut useless: Option<&'static str> = None;
    let mut works = false;
    for v in spec.values.iter().filter(|v| c.uses(v)) {
        let numbers = match c.numbers(v, host) {
            None if v.required => {
                out.push(Reason::MissingValue(v.label));
                works = true;
                continue;
            }
            None => continue,
            Some(Err(error)) => {
                out.push(Reason::Value {
                    label: v.label,
                    error,
                });
                works = true;
                continue;
            }
            Some(Ok(numbers)) => numbers,
        };
        if let Some(Value::Table(t)) = c.values.get(v.key) {
            if !v.over.contains(&t.over) {
                out.push(Reason::WrongVariable {
                    label: v.label,
                    over: t.over,
                });
            }
        }
        if numbers.iter().any(|x| *x < 0.0) {
            if v.quantity == Quantity::Temperature {
                out.push(Reason::BelowAbsoluteZero(v.label));
            } else if !v.negative {
                out.push(Reason::NegativeValue(v.label));
            }
        }
        let zero = numbers.iter().all(|x| *x == 0.0);
        match v.zero {
            Zero::Fine => {}
            Zero::Refused if zero => out.push(Reason::ZeroRefused(v.label)),
            Zero::Refused => {}
            Zero::Useless if zero => useless = useless.or(Some(v.label)),
            Zero::Useless => works = true,
        }
    }
    if let (Some(label), false) = (useless, works) {
        out.push(Reason::ZeroValue(label));
    }
}

fn check_direction(
    c: &Condition,
    spec: &KindSpec,
    supports: &Supports,
    host: &dyn Host,
    out: &mut Vec<Reason>,
) {
    if spec.axis_system {
        if let Err(lost) = c.frame(host) {
            out.push(lost);
            return;
        }
    }
    if spec.direction == DirectionNeed::No {
        return;
    }
    match &c.direction {
        None => out.push(Reason::MissingDirection),
        Some(Direction::Normal { .. }) => {
            let faces = supports.members.iter().all(|e| e.kind == EntityKind::Face);
            if spec.direction != DirectionNeed::FixedOrNormal || !faces {
                out.push(Reason::NoNormal);
            }
        }
        Some(_) => out.extend(c.unit_direction(host).err()),
    }
}

/// Whether a restraint, complete in its values, holds no motion at all.
fn restrains_nothing(c: &Condition, spec: &KindSpec, host: &dyn Host) -> bool {
    match spec.holds {
        Holds::Chosen(keys) => keys.iter().all(|k| c.choice(k) != Some(HELD)),
        Holds::Given(keys) => keys.iter().all(|k| !c.values.contains_key(*k)),
        Holds::Springs(keys) => {
            keys.iter()
                .filter_map(|k| spec.value(k))
                .all(|v| match c.numbers(v, host) {
                    None => true,
                    Some(numbers) => numbers.is_ok_and(|n| n.iter().all(|x| *x == 0.0)),
                })
        }
        Holds::Nothing
        | Holds::All
        | Holds::Normal
        | Holds::Cylinder { .. }
        | Holds::Centre
        | Holds::RigidMotions
        | Holds::Field(_) => false,
    }
}

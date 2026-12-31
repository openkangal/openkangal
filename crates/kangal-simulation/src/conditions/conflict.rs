// SPDX-License-Identifier: AGPL-3.0-or-later
//! Conditions that contradict, repeat or defeat each other on one support.
//! Design note: docs/design/analysis-conditions.md.
//!
//! Only the same entity is compared. Whether an edge bounds a held face is not
//! known here; there the solver's restraints meet node by node.

use super::{
    Condition, Finding, Holds, Host, KindSpec, Reason, Reference, Role, Supports, Value, HELD,
};
use crate::selection::EntityRef;
use std::collections::{BTreeMap, BTreeSet};

/// A condition that is on, with its supports as they are now.
pub(super) struct Entry<'a> {
    pub condition: &'a Condition,
    pub spec: &'static KindSpec,
    pub supports: Supports,
}

/// A prescribed value.
struct Prescribed<'a> {
    value: Option<&'a Value>,
    /// All numbers of the value; one for a constant.
    numbers: Vec<f64>,
}

impl Prescribed<'_> {
    fn zero(&self) -> bool {
        self.numbers.iter().all(|x| *x == 0.0)
    }

    fn agrees(&self, other: &Prescribed) -> bool {
        match (&self.numbers[..], &other.numbers[..]) {
            ([a], [b]) => (a - b).abs() <= 1e-9 * a.abs().max(b.abs()),
            _ => {
                (self.zero() && other.zero()) || (self.value.is_some() && self.value == other.value)
            }
        }
    }
}

/// What a restraint prescribes on its support.
enum Held<'a> {
    Nothing,
    /// Every motion at zero.
    All,
    /// Some motions along the axes of an axis system.
    Axes {
        frame: Option<&'a Reference>,
        at: [Option<Prescribed<'a>>; 3],
    },
    /// Some motions at zero, in directions that follow the support.
    Shaped,
    Field(Prescribed<'a>),
    /// A value that cannot be worked out; its own finding says so.
    Unknown,
}

impl Held<'_> {
    /// Whether a load on the support meets no freedom.
    fn completely(&self) -> bool {
        match self {
            Held::All | Held::Field(_) => true,
            Held::Axes { at, .. } => at.iter().all(Option::is_some),
            Held::Nothing | Held::Shaped | Held::Unknown => false,
        }
    }
}

fn held<'a>(e: &Entry<'a>, host: &dyn Host) -> Held<'a> {
    let c = e.condition;
    let prescribed = |key: &str| -> Result<Option<Prescribed<'a>>, ()> {
        let Some(numbers) = e.spec.value(key).and_then(|v| c.numbers(v, host)) else {
            return Ok(None);
        };
        Ok(Some(Prescribed {
            value: c.values.get(key),
            numbers: numbers.map_err(|_| ())?,
        }))
    };
    let at = match e.spec.holds {
        Holds::Nothing | Holds::Springs(_) | Holds::RigidMotions => return Held::Nothing,
        Holds::All => return Held::All,
        Holds::Normal | Holds::Cylinder { .. } | Holds::Centre => return Held::Shaped,
        Holds::Field(key) => {
            return match prescribed(key) {
                Ok(Some(p)) => Held::Field(p),
                _ => Held::Unknown,
            }
        }
        Holds::Chosen(keys) => keys.map(|k| {
            let zero = Prescribed {
                value: None,
                numbers: vec![0.0],
            };
            (c.choice(k) == Some(HELD)).then_some(zero)
        }),
        Holds::Given(keys) => {
            let [Ok(x), Ok(y), Ok(z)] = keys.map(prescribed) else {
                return Held::Unknown;
            };
            [x, y, z]
        }
    };
    if at.iter().all(Option::is_none) {
        Held::Nothing
    } else if at.iter().all(|p| p.as_ref().is_some_and(Prescribed::zero)) {
        Held::All
    } else {
        Held::Axes {
            frame: c.axis_system.as_ref(),
            at,
        }
    }
}

enum Verdict {
    Fine,
    Contradiction,
    MayContradict,
    Redundant,
}

fn compare(a: &Held, b: &Held, same_kind: bool) -> Verdict {
    let moves = |at: &[Option<Prescribed>; 3]| at.iter().flatten().any(|p| !p.zero());
    match (a, b) {
        (Held::Nothing | Held::Unknown, _) | (_, Held::Nothing | Held::Unknown) => Verdict::Fine,
        (Held::Field(p), Held::Field(q)) if p.agrees(q) => Verdict::Redundant,
        (Held::Field(_), Held::Field(_)) => Verdict::Contradiction,
        (Held::Field(_), _) | (_, Held::Field(_)) => Verdict::Fine,
        (Held::All, Held::Axes { at, .. }) | (Held::Axes { at, .. }, Held::All) if moves(at) => {
            Verdict::Contradiction
        }
        (Held::All, _) | (_, Held::All) => Verdict::Redundant,
        (Held::Axes { frame: f, at: p }, Held::Axes { frame: g, at: q }) => {
            if f.map(|r| &r.id) != g.map(|r| &r.id) {
                return if moves(p) || moves(q) {
                    Verdict::MayContradict
                } else {
                    Verdict::Fine
                };
            }
            let both: Vec<_> = p
                .iter()
                .zip(q)
                .filter_map(|(p, q)| Some((p.as_ref()?, q.as_ref()?)))
                .collect();
            let count = |at: &[Option<Prescribed>; 3]| at.iter().flatten().count();
            if both.iter().any(|(p, q)| !p.agrees(q)) {
                Verdict::Contradiction
            } else if both.len() == count(p).min(count(q)) {
                Verdict::Redundant
            } else {
                Verdict::Fine
            }
        }
        (Held::Axes { at, .. }, Held::Shaped) | (Held::Shaped, Held::Axes { at, .. })
            if moves(at) =>
        {
            Verdict::MayContradict
        }
        (Held::Shaped, Held::Shaped) if same_kind => Verdict::Redundant,
        _ => Verdict::Fine,
    }
}

/// All findings about pairs of conditions, each pair and reason once.
pub(super) fn find(entries: &[Entry], host: &dyn Host) -> Vec<Finding> {
    let held: Vec<Held> = entries.iter().map(|e| held(e, host)).collect();
    let mut found = Findings {
        entries,
        said: BTreeSet::new(),
        list: Vec::new(),
    };
    let mut on: BTreeMap<_, (Vec<usize>, &EntityRef)> = BTreeMap::new();
    for (i, e) in entries.iter().enumerate() {
        for s in &e.supports.members {
            on.entry(s.key())
                .or_insert_with(|| (Vec::new(), s))
                .0
                .push(i);
        }
    }
    for (standing, entity) in on.values() {
        for (k, &i) in standing.iter().enumerate() {
            for &j in &standing[k + 1..] {
                pair(&mut found, &held, i, j, entity.shown());
            }
        }
    }
    whole_model(&mut found, &held);
    alone(&mut found);
    found.list
}

/// Collects findings; the first support a pair shares names it.
struct Findings<'a, 'b> {
    entries: &'b [Entry<'a>],
    said: BTreeSet<(usize, usize)>,
    list: Vec<Finding>,
}

impl Findings<'_, '_> {
    /// Says `reason` of entry `i` against entry `j`, once per pair.
    fn say(&mut self, i: usize, j: usize, reason: impl FnOnce(String) -> Reason) {
        if self.said.insert((i.min(j), i.max(j))) {
            let other = self.entries[j].condition.name.clone();
            self.list.push(Finding {
                condition: self.entries[i].condition.id,
                reason: reason(other),
            });
        }
    }
}

/// Two conditions on one support, `i` before `j` in the tree.
fn pair(found: &mut Findings, held: &[Held], i: usize, j: usize, on: &str) {
    let (a, b) = (found.entries[i].spec, found.entries[j].spec);
    if a.physics != b.physics {
        return;
    }
    let on = on.to_string();
    if a.id == b.id && !a.adds {
        return found.say(j, i, |other| Reason::OnlyOne { other, on });
    }
    match (a.role, b.role) {
        (Role::Restraint, Role::Restraint) => match compare(&held[i], &held[j], a.id == b.id) {
            Verdict::Fine => {}
            Verdict::Contradiction => found.say(j, i, |other| Reason::Contradiction { other, on }),
            Verdict::MayContradict => found.say(j, i, |other| Reason::MayContradict { other, on }),
            Verdict::Redundant => found.say(j, i, |other| Reason::Redundant { other, on }),
        },
        (Role::Restraint, Role::Load) if held[i].completely() => {
            found.say(j, i, |other| Reason::LoadOnHeld { other, on });
        }
        (Role::Load, Role::Restraint) if held[j].completely() => {
            found.say(i, j, |other| Reason::LoadOnHeld { other, on });
        }
        _ => {}
    }
}

/// A condition on the whole model shares its support with every other of its
/// kind.
fn whole_model(found: &mut Findings, held: &[Held]) {
    let entries = found.entries;
    for (j, b) in entries.iter().enumerate() {
        for (i, a) in entries[..j].iter().enumerate() {
            if a.spec.id == b.spec.id && !a.spec.adds && (a.supports.whole || b.supports.whole) {
                pair(found, held, i, j, "the whole model");
            }
        }
    }
}

/// Restraints that must be the only one of their physics.
fn alone(found: &mut Findings) {
    let entries = found.entries;
    for (i, e) in entries.iter().enumerate().filter(|(_, e)| e.spec.alone) {
        let other = entries.iter().enumerate().find(|(j, o)| {
            *j != i
                && o.spec.role == Role::Restraint
                && o.spec.physics == e.spec.physics
                && o.spec.id != e.spec.id
        });
        if let Some((j, _)) = other {
            found.say(i, j, |other| Reason::NotAlone { other });
        }
    }
}

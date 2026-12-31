// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bodies of an impact: what flies, and which should hold it
//! (docs/design/impact-cases.md).

use crate::analysis::{Analysis, ItemId, StudyKind};
use crate::command::{Field, FieldValue};
use crate::i18n::{tr, Lang};

const FLIES: &str = "f_ana_flies";
/// The same list, when a piece breaks off the chosen one.
const BREAKS: &str = "f_ana_breaking";
const SHIELD: &str = "f_ana_shield";
const RIGID: &str = "f_ana_rigid";

/// The bodies both are chosen from.
#[derive(Default)]
pub(super) struct Flyers {
    bodies: Vec<(ItemId, String)>,
    /// What stands for all of them: against a wall, and against shields.
    all: [String; 2],
    /// A body that is a shield: `{}: holds`.
    holds: String,
    /// A body that does not bend: `{}: rigid`.
    rigid: String,
}

impl Flyers {
    pub(super) fn of(a: &Analysis, lang: Lang) -> Flyers {
        let on = a.bodies.iter().filter(|b| b.on);
        Flyers {
            bodies: on.map(|b| (b.id, b.name.clone())).collect(),
            all: ["ana_all_fly", "ana_rest_flies"].map(|key| tr(lang, key).to_owned()),
            holds: tr(lang, "ana_is_shield").to_owned(),
            rigid: tr(lang, "ana_is_rigid").to_owned(),
        }
    }

    /// The lists, for a drop or an impact of several bodies.
    pub(super) fn push_rows(&self, kind: StudyKind, out: &mut Vec<Field>) {
        self.push_impact(kind, out);
        if kind.blow().is_some() && self.bodies.len() > 1 {
            let rows = self.bodies.len();
            let value = FieldValue::List {
                rows,
                selected: None,
            };
            out.push(Field { key: RIGID, value });
        }
    }

    fn push_impact(&self, kind: StudyKind, out: &mut Vec<Field>) {
        let StudyKind::Impact(hit) = kind else { return };
        if self.bodies.len() < 2 {
            return;
        }
        let at = |id| self.bodies.iter().position(|b| Some(b.0) == id);
        let list = |key, rows, selected| Field {
            key,
            value: FieldValue::List { rows, selected },
        };
        let flies = at(hit.flies).map_or(0, |i| i + 1);
        let breaks = hit.thrown.is_some_and(|t| t.piece.is_some());
        let key = if breaks { BREAKS } else { FLIES };
        out.push(list(key, self.bodies.len() + 1, Some(flies)));
        // A click takes a body in or out.
        out.push(list(SHIELD, self.bodies.len(), None));
    }

    /// The names in list `key`, when it is one of these.
    pub(super) fn list(&self, kind: StudyKind, key: &str) -> Option<Vec<String>> {
        if let (RIGID, Some(blow)) = (key, kind.blow()) {
            let each = self.bodies.iter();
            let named = each.map(|(id, name)| match blow.rigid.contains(*id) {
                true => self.rigid.replacen("{}", name, 1),
                false => name.clone(),
            });
            return Some(named.collect());
        }
        let StudyKind::Impact(hit) = kind else {
            return None;
        };
        let names = self.bodies.iter().map(|b| b.1.clone());
        match key {
            FLIES | BREAKS => {
                let first = &self.all[usize::from(!hit.shields.is_empty())];
                Some(std::iter::once(first.clone()).chain(names).collect())
            }
            SHIELD => {
                let named = self
                    .bodies
                    .iter()
                    .map(|(id, name)| match hit.shields.contains(*id) {
                        true => self.holds.replacen("{}", name, 1),
                        false => name.clone(),
                    });
                Some(named.collect())
            }
            _ => None,
        }
    }

    /// Something of body `id` was clicked, so it is the one that turned. Of
    /// two bodies the other one then has to hold the piece.
    pub(super) fn turned(&self, kind: &mut StudyKind, id: ItemId) {
        let StudyKind::Impact(hit) = kind else { return };
        if !self.bodies.iter().any(|b| b.0 == id) {
            return;
        }
        if hit.shields.contains(id) {
            hit.shields.turn(id);
        }
        hit.flies = Some(id);
        if let ([a, b], true) = (self.bodies.as_slice(), hit.shields.is_empty()) {
            hit.shields.turn(if a.0 == id { b.0 } else { a.0 });
        }
    }

    /// Row `row` of list `key` was clicked. A body does not both fly and
    /// hold: the click that came last counts.
    pub(super) fn select(&self, kind: &mut StudyKind, key: &str, row: Option<usize>) {
        if let (RIGID, Some(blow)) = (key, kind.blow_mut()) {
            if let Some((id, _)) = row.and_then(|r| self.bodies.get(r)) {
                blow.rigid.turn(*id);
            }
            return;
        }
        let StudyKind::Impact(hit) = kind else { return };
        match key {
            FLIES | BREAKS => {
                let chosen = row.and_then(|r| self.bodies.get(r.checked_sub(1)?));
                hit.flies = chosen.map(|b| b.0);
                if let Some(id) = hit.flies.filter(|id| hit.shields.contains(*id)) {
                    hit.shields.turn(id);
                }
            }
            SHIELD => {
                let Some((id, _)) = row.and_then(|r| self.bodies.get(r)) else {
                    return;
                };
                if hit.shields.turn(*id) && hit.flies == Some(*id) {
                    hit.flies = None;
                }
            }
            _ => {}
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::Hit;

    #[test]
    fn a_body_flies_or_holds_but_not_both() {
        let flyers = Flyers {
            bodies: vec![(4, "Piece".into()), (5, "Guard".into()), (6, "Hood".into())],
            all: ["wall".into(), "guard".into()],
            holds: "{}: holds".into(),
            rigid: "{}: rigid".into(),
        };
        let mut kind = StudyKind::Impact(Hit::USUAL);
        let of = |kind| match kind {
            StudyKind::Impact(h) => (h.flies, h.shields.ids().collect::<Vec<_>>()),
            _ => unreachable!(),
        };
        assert_eq!(flyers.list(kind, FLIES).unwrap()[0], "wall");
        flyers.select(&mut kind, SHIELD, Some(1));
        flyers.select(&mut kind, SHIELD, Some(2));
        assert_eq!(of(kind), (None, vec![5, 6]));
        assert_eq!(flyers.list(kind, FLIES).unwrap()[0], "guard");
        let shields = flyers.list(kind, SHIELD).unwrap();
        assert_eq!(shields, ["Piece", "Guard: holds", "Hood: holds"]);
        flyers.select(&mut kind, FLIES, Some(2));
        assert_eq!(of(kind), (Some(5), vec![6]));
        flyers.select(&mut kind, SHIELD, Some(1));
        assert_eq!(of(kind), (None, vec![6, 5]));
        flyers.select(&mut kind, SHIELD, Some(1));
        assert_eq!(of(kind), (None, vec![6]));
        assert!(flyers.list(kind, "f_ana_copy").is_none());
    }

    #[test]
    fn of_two_bodies_the_one_that_turned_leaves_the_other_to_hold() {
        let named = |id: ItemId| (id, format!("Body {id}"));
        let mut flyers = Flyers {
            bodies: vec![named(4), named(5)],
            ..Flyers::default()
        };
        let mut kind = StudyKind::Impact(Hit::USUAL);
        let of = |kind| match kind {
            StudyKind::Impact(h) => (h.flies, h.shields.ids().collect::<Vec<_>>()),
            _ => unreachable!(),
        };
        flyers.turned(&mut kind, 5);
        assert_eq!(of(kind), (Some(5), vec![4]));
        flyers.turned(&mut kind, 9);
        assert_eq!(of(kind), (Some(5), vec![4]));
        // It was the shield: now the other one is.
        flyers.turned(&mut kind, 4);
        assert_eq!(of(kind), (Some(4), vec![5]));
        flyers.bodies.push(named(6));
        flyers.turned(&mut kind, 5);
        assert_eq!(of(kind), (Some(5), vec![]));
    }
}

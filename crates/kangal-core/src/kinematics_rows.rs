// SPDX-License-Identifier: AGPL-3.0-or-later
//! The mechanisms in the specification tree of a product: a row for each
//! and below it its joints (docs/design/kinematics.md "In the tree").

use crate::asm_constraint::State;
use crate::asm_flexible::AsBuilt;
use crate::i18n::tr;
use crate::kinematics::analysis::part_name;
use crate::kinematics::Joint;
use crate::product::Product;
use crate::session::Session;
use crate::workspace::assembly::{ProductRow, RowKind};

/// Why the constraints of `joint` do not hold it, as far as they tell.
fn problem(s: &Session, p: &Product, joint: &Joint) -> Option<&'static str> {
    joint.constraints.iter().find_map(|id| {
        if !p.constraint(*id).is_some_and(|k| k.active) {
            return Some(match p.constraint(*id) {
                Some(_) => "kin_constraint_off",
                None => "kin_constraint_gone",
            });
        }
        match s.cx.constraints.status.state(*id) {
            Some(State::Broken(why)) => Some(*why),
            _ => None,
        }
    })
}

pub(crate) fn row(
    depth: usize,
    kind: RowKind,
    text: String,
    problem: Option<String>,
) -> ProductRow {
    ProductRow {
        depth,
        kind,
        text,
        component: None,
        document: None,
        problem,
        fixed: false,
        active: false,
        hidden: false,
        flexible: false,
        path: Vec::new(),
        datum: None,
        names: None,
    }
}

/// The rows of the mechanisms of `p`, the product of session `s`.
pub(crate) fn tree_rows(s: &Session, p: &Product) -> Vec<ProductRow> {
    let mut out = Vec::new();
    let Some(built) = AsBuilt::of(&s.cx) else {
        return out;
    };
    let name = |c| part_name(p, &built, c);
    for m in &p.mechanisms {
        let text = match m.fixed {
            Some(c) => format!("{} ({}: {})", m.name, tr(s.lang, "f_kin_fixed"), name(c)),
            None => m.name.clone(),
        };
        let kind = RowKind::Kinematic {
            id: m.id,
            icon: "kin_mechanism",
            edit: "kin_analysis",
        };
        out.push(row(1, kind, text, None));
        for j in &m.joints {
            let mut text = j.name.clone();
            if !j.parts.is_empty() {
                let parts: Vec<String> = j.parts.iter().map(|c| name(*c)).collect();
                text += &format!(" ({})", parts.join(", "));
            }
            if j.command.is_some() {
                text += &format!(", {}", tr(s.lang, "f_kin_drive"));
            }
            let kind = RowKind::Kinematic {
                id: j.id,
                icon: j.kind.command(),
                edit: "kin_joint_edit",
            };
            let why = problem(s, p, j).map(|k| tr(s.lang, k).to_owned());
            out.push(row(2, kind, text, why));
        }
    }
    out
}

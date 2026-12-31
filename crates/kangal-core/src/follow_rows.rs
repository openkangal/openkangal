// SPDX-License-Identifier: AGPL-3.0-or-later
//! The rows and mirrored components of a product in its tree
//! (docs/design/product-features.md).

use crate::asm_constraint::State;
use crate::asm_follow::{ProductFeature, RowMotion, TwinWay};
use crate::i18n::tr;
use crate::product::{ComponentId, Product};
use crate::session::Session;
use crate::workspace::assembly::{ProductRow, RowKind};

pub(crate) fn tree_rows(s: &Session, p: &Product) -> Vec<ProductRow> {
    let name = |c: ComponentId| p.component(c).map_or("?", |k| k.instance.as_str());
    let states = &s.cx.constraints.status.features;
    p.features
        .iter()
        .map(|f| {
            let (icon, text) = match f {
                ProductFeature::Row(r) => {
                    let of: Vec<&str> = r.of.iter().map(|c| name(*c)).collect();
                    let icon = match r.motion {
                        RowMotion::Spaced(_) => "asm_multi_instantiation",
                        RowMotion::Pattern(_) => "asm_reuse_pattern",
                    };
                    // With the originals, as one counts bolts.
                    let count = r.copies.len() + 1;
                    let text = format!("{} ({}: {count})", r.name, of.join(", "));
                    (icon, text)
                }
                ProductFeature::Twin(t) => {
                    let (of, image) = (name(t.of), name(t.image));
                    let mut text = format!("{} ({of}, {image})", t.name);
                    if t.way == TwinWay::Moved {
                        text += &format!(", {}", tr(s.lang, "asm_sym_moved_row"));
                    }
                    ("asm_symmetry", text)
                }
            };
            let state = states.iter().find(|(id, _)| *id == f.id()).map(|(_, s)| s);
            let problem = match state {
                Some(State::Broken(key)) => Some(tr(s.lang, key).to_owned()),
                _ => None,
            };
            ProductRow {
                depth: 1,
                kind: RowKind::Kinematic {
                    id: f.id(),
                    icon,
                    edit: "asm_row_edit",
                },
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
        })
        .collect()
}

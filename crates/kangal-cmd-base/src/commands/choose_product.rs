// SPDX-License-Identifier: AGPL-3.0-or-later
//! The wait for the product a new component goes into.

use crate::command::{Command, Cx, Flow, Request, SelFilter, SelItem};
use crate::product::{component_of, is_root_item, takes_components, view_id};

/// New Part, New Product, New Component and Existing Component run with
/// nothing selected: they wait for the product to go into, the tree's top
/// row or a sub-product. The pick is left selected; the workspace
/// then runs the command on it. A part is refused, and the prompt says so.
pub struct ChooseProduct {
    command: &'static str,
    refused: bool,
}

impl ChooseProduct {
    pub fn new(command: &'static str) -> Self {
        ChooseProduct {
            command,
            refused: false,
        }
    }
}

impl Command for ChooseProduct {
    fn id(&self) -> &'static str {
        self.command
    }

    fn prompt(&self) -> &'static str {
        if self.refused {
            "err_asm_target_part"
        } else {
            "prompt_asm_pick_product"
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::Component),
            point: false,
            dialog: false,
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        let (SelItem::Feature(f) | SelItem::Sub { feature: f, .. }) = item else {
            return Flow::Continue;
        };
        let Some(p) = cx.doc.product() else {
            return Flow::Continue;
        };
        match takes_components(p, *f) {
            Ok(()) => {
                let chosen = if is_root_item(*f) {
                    *f
                } else {
                    view_id(component_of(*f), 0)
                };
                cx.selection = vec![SelItem::Feature(chosen)];
                Flow::Finish
            }
            Err(_) => {
                self.refused = true;
                Flow::Continue
            }
        }
    }
}

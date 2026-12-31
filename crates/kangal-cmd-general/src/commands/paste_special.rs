// SPDX-License-Identifier: AGPL-3.0-or-later
//! Edit > Paste Special... (the Paste Special dialog, docs/design/
//! paste-special.md): what was copied is pasted as specified in the part
//! document (as Paste does: the features with their history), As Result
//! (each copied body's solid as a dead solid, no history) or As Result With
//! Link (the same, following the source body while both parts are open).
//!
//! The dialog opens at once with the target box filled from the selection
//! (a body or a geometrical set, or a feature in one), else the object in
//! work; an empty box is never an error while it is open. OK is one undo
//! step and selects what was pasted.

use crate::command::{Command, Cx, Field, FieldValue, Flow, Pick, Request, SelFilter, SelItem};
use crate::doc::{FeatureId, FeatureKind};
use crate::graphics::Graphics;
use crate::import::stored::ResultLink;
use crate::import::DatumSolid;

/// The ways to paste, in list order.
pub const MODES: &[&str] = &["ps_as_specified", "ps_as_result_link", "ps_as_result"];

const AS_SPECIFIED: usize = 0;
const AS_RESULT_LINK: usize = 1;
const AS_RESULT: usize = 2;

pub struct PasteSpecial {
    /// The body or geometrical set pasted into.
    target: Option<FeatureId>,
    mode: usize,
}

impl PasteSpecial {
    pub fn new() -> Self {
        PasteSpecial {
            target: None,
            // As Result With Link is offered first for a solid copied
            // from another part; As specified otherwise.
            mode: AS_SPECIFIED,
        }
    }

    /// The pasted solids of As Result (With Link), one per copied body;
    /// the ids made.
    fn paste_results(&self, cx: &mut Cx, body: FeatureId, link: bool) -> Vec<FeatureId> {
        let clip = cx.clipboard.clone();
        let mut made = Vec::new();
        for r in &clip.results {
            let kind = FeatureKind::DatumSolid(DatumSolid {
                source: r.file.clone(),
                solid: r.solid.clone().into(),
                link: link.then(|| ResultLink {
                    document: clip.document.clone(),
                    feature: r.feature,
                }),
            });
            let id = cx.doc.add_to(Some(body), "Solid", kind);
            if let Some(fill) = r.fill {
                let g = &mut cx.doc.state.graphics;
                g.set(
                    id,
                    Graphics {
                        fill: Some(fill),
                        ..g.of(id)
                    },
                );
            }
            made.push(id);
        }
        made
    }
}

impl Default for PasteSpecial {
    fn default() -> Self {
        Self::new()
    }
}

impl Command for PasteSpecial {
    fn id(&self) -> &'static str {
        "paste_special"
    }

    fn prompt(&self) -> &'static str {
        if self.target.is_none() {
            "prompt_paste_special_target"
        } else {
            "prompt_paste_special_ok"
        }
    }

    fn request(&self) -> Request {
        Request {
            pick: Some(SelFilter::TreeNode),
            point: false,
            dialog: true,
        }
    }

    fn held(&self) -> Vec<SelItem> {
        self.target.map(SelItem::Feature).into_iter().collect()
    }

    fn begin(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        self.target = cx
            .selection
            .first()
            .and_then(|item| cx.container_of_item(item))
            .or_else(|| cx.doc.in_work_container());
        // Copied from another part with solids: As Result With Link is
        // proposed.
        if !cx.clipboard.results.is_empty() && cx.clipboard.document != cx.doc.meta.id {
            self.mode = AS_RESULT_LINK;
        } else if cx.clipboard.is_empty() && !cx.clipboard.results.is_empty() {
            // Only a solid was copied (an Artisan body): it pastes As Result.
            self.mode = AS_RESULT;
        }
        Ok(Flow::Continue)
    }

    fn fields(&self) -> Vec<Field> {
        vec![
            Field {
                key: "f_ps_target",
                value: FieldValue::Slot {
                    filled: self.target.map(Pick::Feature),
                    active: true,
                },
            },
            Field {
                key: "f_ps_mode",
                value: FieldValue::Choice {
                    options: MODES,
                    selected: self.mode,
                },
            },
        ]
    }

    fn set_field(&mut self, key: &str, value: FieldValue) {
        match (key, value) {
            ("f_ps_mode", FieldValue::Choice { selected, .. }) if selected < MODES.len() => {
                self.mode = selected;
            }
            ("f_ps_target", FieldValue::Slot { filled: None, .. }) => self.target = None,
            _ => {}
        }
    }

    fn pick(&mut self, cx: &mut Cx, item: &SelItem) -> Flow {
        if let Some(c) = cx.container_of_item(item) {
            self.target = Some(c);
        }
        Flow::Continue
    }

    fn ok(&mut self, cx: &mut Cx) -> Result<Flow, &'static str> {
        if cx.clipboard.is_empty() && cx.clipboard.results.is_empty() {
            return Err("err_paste_special_empty");
        }
        if cx.clipboard.is_empty() && self.mode == AS_SPECIFIED {
            return Err("err_paste_special_result_only");
        }
        let Some(target) = self.target.filter(|&t| cx.doc.feature(t).is_some()) else {
            return Err("err_paste_special_target");
        };
        let clip = cx.clipboard.clone();
        let made = match self.mode {
            AS_SPECIFIED => {
                let loose = &clip.features[..clip.bodies_start()];
                if loose.iter().any(|f| f.kind.is_solid_feature()) && cx.doc.is_set(target) {
                    return Err("err_paste_into_set");
                }
                if loose.iter().any(|f| f.kind.is_geometry_feature()) && cx.doc.is_body(target) {
                    return Err("err_paste_geometry_into_body");
                }
                cx.doc.checkpoint();
                // From another document its outside references are not
                // kept (workspace.md).
                let same = clip.document == cx.doc.meta.id;
                if !same {
                    cx.note = clip.carry_note(&cx.doc);
                }
                let ids = cx.doc.paste_with(&clip, target, same);
                let split = clip.bodies_start();
                if split < ids.len() {
                    ids[split..]
                        .iter()
                        .copied()
                        .filter(|&id| {
                            matches!(cx.doc.feature(id).map(|f| &f.kind), Some(FeatureKind::Body))
                        })
                        .collect()
                } else {
                    ids
                }
            }
            mode => {
                if clip.results.is_empty() {
                    return Err("err_paste_special_no_result");
                }
                if !cx.doc.is_body(target) {
                    return Err("err_paste_into_set");
                }
                let link = mode == AS_RESULT_LINK;
                if link && clip.document == cx.doc.meta.id {
                    return Err("err_paste_link_same_part");
                }
                cx.doc.checkpoint();
                self.paste_results(cx, target, link)
            }
        };
        cx.selection = made.into_iter().map(SelItem::Feature).collect();
        Ok(Flow::Finish)
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_modes_are_three() {
        assert_eq!(MODES.len(), 3);
        assert_eq!(MODES[AS_RESULT], "ps_as_result");
    }
}

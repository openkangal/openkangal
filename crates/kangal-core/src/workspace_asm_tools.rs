// SPDX-License-Identifier: AGPL-3.0-or-later
//! The assembly tools that need documents besides the product
//! (docs/design/assembly.md): Replace Component, once the front end has
//! read the file chosen, and Reuse Pattern, which reads the pattern from
//! the part's own document. Their dialogs (commands/asm_tools.rs) leave
//! the request in the product session's `Cx::constraints`.

use super::asm_follow::{pattern_with, places_of};
use super::Workspace;
use crate::asm_constraint::State;
use crate::asm_datum::ElementName;
use crate::asm_requests::ReuseRequest;
use crate::doc::FeatureId;
use crate::naming::{FaceName, Instance, SubName};
use crate::product::{ComponentId, Link, Placement};

impl Workspace {
    /// Replace Component: the front end read the file chosen (the first
    /// counts). The components the dialog named become instances of its
    /// document where they are, as one undo step; an instance named after
    /// the old part number (`Bolt.2`) takes the new one's next name. The
    /// constraints on them stay: those whose elements the new document
    /// still has hold, the others are broken and named in a note. Returns
    /// how many components were replaced.
    pub(super) fn replace_files(&mut self, files: Vec<(String, Option<String>)>) -> usize {
        let waiting = |w: &Workspace, i: usize| w.docs[i].session.cx.constraints.replace.is_some();
        let j = match self.file_doc.and_then(|d| self.index(d)) {
            Some(j) if waiting(self, j) => j,
            _ => match (0..self.docs.len()).find(|&i| waiting(self, i)) {
                Some(j) => j,
                None => return 0,
            },
        };
        let Some(list) = self.docs[j].session.cx.constraints.replace.take() else {
            return 0;
        };
        let Some((text, location)) = files.into_iter().next() else {
            return 0;
        };
        let link = match self.component_file(j, &text, location, None) {
            Ok(link) => link,
            Err((key, problem)) => {
                let h = self.holder_mut();
                h.give_notice(key, problem);
                return 0;
            }
        };
        let Some((replaced, broken)) = self.put_in_place(j, &list, link) else {
            let s = &mut self.docs[j].session;
            s.cx.note = Some(("note_asm_replace_same", String::new()));
            s.take_note();
            return 0;
        };
        self.say_replaced(j, replaced, &broken);
        replaced
    }

    /// Makes the components `list` of product `j` instances of the document
    /// `link` points to: how many, and the constraints that lost an element.
    /// `None`: all of them are already.
    pub(super) fn put_in_place(
        &mut self,
        j: usize,
        list: &[ComponentId],
        link: Link,
    ) -> Option<(usize, Vec<String>)> {
        let (list, touched) = self.docs[j].session.replace_components(list, link)?;
        self.sync_products();
        let status = &self.docs[j].session.cx.constraints.status;
        let broken = touched
            .iter()
            .filter(|(id, _)| matches!(status.state(*id), Some(State::Broken(_))))
            .map(|(_, name)| name.clone())
            .collect();
        Some((list.len(), broken))
    }

    /// Says in product `j` what [`Workspace::put_in_place`] did.
    pub(super) fn say_replaced(&mut self, j: usize, replaced: usize, broken: &[String]) {
        let s = &mut self.docs[j].session;
        s.cx.note = Some(if broken.is_empty() {
            ("note_asm_replaced", replaced.to_string())
        } else {
            ("note_asm_replaced_broken", broken.join(", "))
        });
        s.take_note();
    }

    /// Reuse Pattern asked for in a product session: done here, before
    /// the views are made again (`sync_products`).
    pub(super) fn apply_reuse(&mut self) {
        for j in 0..self.docs.len() {
            let Some(request) = self.docs[j].session.cx.constraints.reuse.take() else {
                continue;
            };
            let done = if request.follow {
                self.follow_pattern(j, &request)
            } else {
                self.reuse(j, &request)
            };
            let s = &mut self.docs[j].session;
            match done {
                Ok(n) => {
                    s.cx.note = Some(("note_asm_reused", n.to_string()));
                    s.take_note();
                }
                Err(key) => s.error = Some(key),
            }
        }
    }

    /// Loose copies of the components of `r` ([`Workspace::reuse_one`]).
    fn reuse(&mut self, j: usize, r: &ReuseRequest) -> Result<usize, &'static str> {
        let first = r.components.first().ok_or("err_asm_reuse_pick")?;
        let mut made = self.reuse_one(j, r, *first, true)?;
        for c in &r.components[1..] {
            made += self.reuse_one(j, r, *c, false)?;
        }
        Ok(made)
    }

    /// Reuse Pattern in product document `j`: one instance of component `c`
    /// on every copy of the pattern (the original's
    /// place included when the component sits on a copy), placed by the
    /// pattern's motions taken into the product; with the constraints, a
    /// copy of each constraint between the component and the part, on
    /// the copies' faces. One undo step. Returns how many instances came.
    fn reuse_one(
        &mut self,
        j: usize,
        r: &ReuseRequest,
        component: ComponentId,
        checkpoint: bool,
    ) -> Result<usize, &'static str> {
        let p = self.docs[j]
            .session
            .cx
            .doc
            .product()
            .ok_or("err_asm_reuse_pick")?;
        if r.leaf != 0 {
            return Err("err_asm_reuse_part");
        }
        let doc_id = p
            .component(r.part)
            .and_then(|k| k.document())
            .ok_or("err_asm_reuse_part")?
            .to_owned();
        let k = self.index_permanent(&doc_id).ok_or("err_asm_reuse_part")?;
        let part = &self.docs[k].session;
        if part.cx.doc.is_product() {
            return Err("err_asm_reuse_part");
        }
        let (pattern, base) = pattern_with(part, r.face)?;
        let kind = &part
            .cx
            .doc
            .feature(pattern)
            .ok_or("err_asm_reuse_no_pattern")?
            .kind;
        let objects: Vec<FeatureId> = kind.pattern_objects().to_vec();
        let all = places_of(part, pattern)?;
        let from = all
            .iter()
            .find(|(n, _)| *n == base)
            .map(|(_, t)| t.inverse())
            .ok_or("err_asm_reuse_no_pattern")?;
        let s = &mut self.docs[j].session;
        let p = s.cx.doc.product().expect("a product");
        let (Some(w_part), Some(w_comp)) = (p.world(r.part), p.world(component)) else {
            return Err("err_asm_reuse_pick");
        };
        let comp = p.component(component).ok_or("err_asm_reuse_pick")?;
        let link = comp
            .document()
            .and_then(|d| p.link(d))
            .cloned()
            .ok_or("err_asm_reuse_pick")?;
        let parent = p.parent_of(component);
        // The constraints between the component and the part: made again.
        let originals: Vec<crate::asm_constraint::Constraint> = if r.constraints {
            p.constraints
                .iter()
                .filter(|k| {
                    k.kind.elements() >= 2
                        && !k.elements.is_empty()
                        && k.elements.iter().all(|e| {
                            e.component == component || (e.component == r.part && e.path.is_empty())
                        })
                        && k.elements.iter().any(|e| e.component == component)
                        && k.elements.iter().any(|e| e.component == r.part)
                })
                .cloned()
                .collect()
        } else {
            Vec::new()
        };
        let in_part = w_part.inverse();
        if checkpoint {
            s.cx.doc.checkpoint();
        }
        let p = s.cx.doc.product_mut().expect("a product");
        let mut added = 0;
        let mut last = None;
        for (n, motion) in all.iter().filter(|(n, _)| *n != base) {
            let step = from.then(motion);
            let world = w_comp.then(&in_part).then(&step).then(&w_part);
            let Some(c) = p.insert_document(parent, link.clone(), Placement::IDENTITY) else {
                continue;
            };
            p.set_world(c, &world);
            added += 1;
            last = Some(c);
            for k in &originals {
                let elements = k
                    .elements
                    .iter()
                    .map(|e| {
                        let mut e = e.clone();
                        if e.component == component {
                            e.component = c;
                        } else {
                            if let ElementName::Topology(name) = &mut e.name {
                                *name = moved_name(name, pattern, &objects, base, *n);
                            }
                        }
                        e
                    })
                    .collect();
                let id = p.add_constraint(k.kind, elements);
                if let Some(made) = p.constraint_mut(id) {
                    made.owner = k.owner;
                    made.active = k.active;
                }
            }
        }
        s.product_edited(last);
        Ok(added)
    }
}

/// An element name of the patterned part on instance `base` of the
/// pattern, as it is on instance `n`: the faces the pattern copies move
/// to that copy, the others stay.
fn moved_name(
    name: &SubName,
    pattern: FeatureId,
    objects: &[FeatureId],
    base: u32,
    n: u32,
) -> SubName {
    let mut change = |f: &mut FaceName| *f = moved_face(*f, pattern, objects, base, n);
    match name {
        SubName::Face(f) => {
            let mut f = *f;
            change(&mut f);
            SubName::Face(f)
        }
        SubName::Edge(m) => {
            let mut m = m.clone();
            m.each_face(&mut change);
            SubName::Edge(m)
        }
        SubName::Vertex(m) => {
            let mut m = m.clone();
            m.each_face(&mut change);
            SubName::Vertex(m)
        }
    }
}

fn moved_face(
    f: FaceName,
    pattern: FeatureId,
    objects: &[FeatureId],
    base: u32,
    n: u32,
) -> FaceName {
    // Where the face came from: the original's own name, or a copy's.
    let of = match f.instance {
        None if base == 1 && (objects.is_empty() || objects.contains(&f.feature)) => f.feature,
        Some(i) if f.feature == pattern && i.number == base => i.of,
        _ => return f,
    };
    if n == 1 {
        FaceName {
            feature: of,
            instance: None,
            seen: None,
            ..f
        }
    } else {
        FaceName {
            feature: pattern,
            instance: Some(Instance { of, number: n }),
            seen: None,
            ..f
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::naming::Role;
    use crate::sketch::ElementId;

    #[test]
    fn faces_of_the_patterned_feature_move_to_the_copy_and_back() {
        let hole = FeatureId(7);
        let pattern = FeatureId(9);
        let plate = FeatureId(2);
        let side = FaceName::new(hole, Role::Side, ElementId(3), 0);
        let top = FaceName::new(plate, Role::EndCap, ElementId(1), 0);
        // From the original to copy 3: the hole's face, not the plate's.
        let on3 = moved_face(side, pattern, &[hole], 1, 3);
        assert_eq!(on3, side.copied(pattern, 3));
        assert_eq!(moved_face(top, pattern, &[hole], 1, 3), top);
        // From copy 3 to the original and to copy 2.
        assert_eq!(moved_face(on3, pattern, &[hole], 3, 1), side);
        assert_eq!(
            moved_face(on3, pattern, &[hole], 3, 2),
            side.copied(pattern, 2)
        );
    }
}

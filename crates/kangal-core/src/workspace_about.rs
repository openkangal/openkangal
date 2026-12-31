// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a check of a product can ask of each part it shows (docs/design/
//! clash.md, "Rules" and "Threads"): where its threads are, what it is called
//! and what it is made of. Collected while the workspace walks the product.

use super::drawings::threads_of;
use crate::clash::rules::{About, Parts};
use crate::clash::Threads;
use crate::product::ComponentId;
use crate::session::Session;
use crate::standard_part::{threads, whole_part};
use kangal_kernel::hlr::ThreadCylinder;
use kangal_kernel::transform::Transform;
use std::collections::HashMap;
use std::rc::Rc;

/// The parts met so far.
#[derive(Default)]
pub(super) struct Abouts {
    pub(super) threads: Threads,
    pub(super) parts: Parts,
    /// The components of the root down to the one being walked.
    pub(super) above: Vec<ComponentId>,
    /// The threads of each part document in its own axes.
    own: HashMap<usize, Rc<Vec<ThreadCylinder>>>,
}

impl Abouts {
    /// Takes up part `part`, an instance of the open document `i` (`s`) that
    /// stands at `at`. `names`: the instances down to it. `material`: what the
    /// document is made of.
    pub(super) fn add(
        &mut self,
        (part, path): (u64, Vec<ComponentId>),
        (i, s): (usize, &Session),
        at: &Transform,
        names: &[&str],
        material: Option<String>,
    ) {
        let doc = &s.cx.doc;
        let own = self.own.entry(i).or_insert_with(|| {
            let mut all = threads_of(doc, &s.cx.build);
            all.extend(threads(doc, &s.cx.build));
            Rc::new(all)
        });
        let placed = own.iter().map(|t| (part, t.transformed(at)));
        self.threads.extend(placed);
        let mut properties = doc.state.properties.custom.clone();
        let material = material.or_else(|| doc.state.properties.material.clone());
        if let Some(material) = material {
            properties.insert("Material".into(), material);
        }
        self.parts.insert(
            part,
            About {
                at: *at,
                path,
                above: self.above.clone(),
                name: names.join("\\"),
                number: crate::part_number::of(doc).to_owned(),
                family: whole_part(doc).map(|(_, p)| p.choice.family.clone()),
                properties,
            },
        );
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! Every face, edge and corner an analysis stands on, to change them
//! (docs/design/naming.md, "Picks that rest on a number").

use super::{Analysis, Course, KeptResult, Support};
use crate::naming::Seen;

/// Names compare without what the element was when it was picked. An analysis
/// must not: to accept a pick again changes nothing else, and it is a change
/// to write, to undo and to save.
impl PartialEq for Support {
    fn eq(&self, other: &Support) -> bool {
        let told = |s: &Support| -> [Option<Seen>; 2] {
            let of_edge = s.edge.as_ref().and_then(|e| e.seen);
            [s.face.seen, of_edge]
        };
        self.is_same(other) && self.label == other.label && told(self) == told(other)
    }
}

impl Analysis {
    pub fn each_support(&mut self, see: &mut dyn FnMut(&mut Support)) {
        for size in self.meshes.iter_mut().flat_map(|m| &mut m.local_sizes) {
            size.supports.iter_mut().for_each(&mut *see);
        }
        for group in &mut self.groups {
            group.picked.iter_mut().for_each(&mut *see);
            group.found.iter_mut().for_each(&mut *see);
        }
        for c in &mut self.connections {
            c.first.faces.iter_mut().for_each(&mut *see);
            c.second.faces.iter_mut().for_each(&mut *see);
            c.line.iter_mut().for_each(&mut *see);
        }
        for study in &mut self.studies {
            let restraints = study.restraints.iter_mut();
            let restraints = restraints.chain(&mut study.off.restraints);
            let restraints = restraints.flat_map(|r| &mut r.supports);
            restraints.for_each(&mut *see);
            let loads = study.loads.iter_mut().chain(&mut study.off.loads);
            let loads = loads.flat_map(|l| &mut l.supports);
            loads.for_each(&mut *see);
            for kept in &mut study.kept {
                match &mut kept.what {
                    KeptResult::Picture(p) => {
                        p.axes.iter_mut().chain(&mut p.faces).for_each(&mut *see)
                    }
                    KeptResult::Path(p) => {
                        if let Course::Edge(on) = &mut p.course {
                            see(on);
                        }
                    }
                    _ => {}
                }
            }
        }
    }
}

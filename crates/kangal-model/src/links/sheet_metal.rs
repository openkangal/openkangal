// SPDX-License-Identifier: AGPL-3.0-or-later
//! The links of sheet metal's features (see [`crate::links`]).

use super::{LinkVisitor, Links};
use crate::doc::{
    SmBendFromFlat, SmClose, SmCorners, SmCutout, SmFlange, SmFromSolid, SmMark, SmOutline,
    SmRolled, SmStamp, SmTransition, SmWall, SmWallOnEdge,
};

/// Features whose only link is the sketch they may have.
macro_rules! links_by_sketch {
    ($($data:ty),* $(,)?) => {
        $(impl Links for $data {
            fn visit(&mut self, v: &mut dyn LinkVisitor) {
                if let Some(sketch) = &mut self.sketch {
                    v.feature(sketch);
                }
            }
        })*
    };
}
links_by_sketch!(SmWall, SmBendFromFlat, SmOutline, SmStamp, SmMark, SmRolled);

impl Links for SmTransition {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        for sketch in self.ends.iter_mut().flatten() {
            v.feature(sketch);
        }
    }
}

impl Links for SmFromSolid {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        let edges = self.open.iter_mut().flat_map(|m| &mut m.faces);
        for face in self.base.iter_mut().chain(edges) {
            v.face(face);
        }
    }
}

impl Links for SmCutout {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        if let Some(sketch) = &mut self.sketch {
            v.feature(sketch);
        }
        if let Some(home) = &mut self.flat {
            v.face(&mut home.face);
        }
    }
}

impl Links for SmWallOnEdge {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        for face in self.edges.iter_mut().flat_map(|e| &mut e.faces) {
            v.face(face);
        }
        let up_to = self.up_to.iter_mut().flat_map(|u| &mut u.face);
        let by = self.angle_by.iter_mut().flat_map(|b| &mut b.face);
        for r in up_to.chain(by) {
            v.reference(r);
        }
    }
}

impl Links for SmFlange {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        for face in self.edges.iter_mut().flat_map(|e| &mut e.faces) {
            v.face(face);
        }
        for r in self.up_to.iter_mut().flat_map(|u| &mut u.face) {
            v.reference(r);
        }
    }
}

impl Links for SmClose {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        for face in self.ends.iter_mut().flat_map(|e| &mut e.faces) {
            v.face(face);
        }
    }
}

impl Links for SmCorners {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        for face in self.corners.iter_mut().flat_map(|e| &mut e.faces) {
            v.face(face);
        }
    }
}

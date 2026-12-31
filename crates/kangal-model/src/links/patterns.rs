// SPDX-License-Identifier: AGPL-3.0-or-later
//! The links of transformations and patterns (see [`crate::links`]).

use super::{LinkVisitor, Links};
use crate::doc::{
    Affinity, AxisToAxis, CircPattern, CopyRules, Mirror, RectPattern, Rotation, Scaling, Symmetry,
    Translation, UserPattern,
};

/// Links that are references only, all given by `all_mut`.
macro_rules! links_by_all {
    ($($data:ty),* $(,)?) => {
        $(impl Links for $data {
            fn visit(&mut self, v: &mut dyn LinkVisitor) {
                self.all_mut().for_each(|r| v.reference(r));
            }
        })*
    };
}
links_by_all!(Translation, Rotation, Affinity);

impl Links for Symmetry {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        v.reference(&mut self.reference);
    }
}

impl Links for Scaling {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        v.reference(&mut self.reference);
    }
}

impl Links for AxisToAxis {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        v.reference(&mut self.reference);
        v.reference(&mut self.target);
    }
}

impl Links for CopyRules {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        self.sizes
            .iter_mut()
            .for_each(|g| v.feature(&mut g.feature));
    }
}

impl Links for RectPattern {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        for direction in [&mut self.first, &mut self.second] {
            if let Some(r) = &mut direction.reference {
                v.reference(r);
            }
        }
        self.objects.iter_mut().for_each(|id| v.feature(id));
        self.rules.visit(v);
    }
}

impl Links for CircPattern {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        if let Some(r) = &mut self.axis {
            v.reference(r);
        }
        self.objects.iter_mut().for_each(|id| v.feature(id));
        self.rules.visit(v);
    }
}

impl Links for UserPattern {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        if let Some(id) = &mut self.positions {
            v.feature(id);
        }
        if let Some(r) = &mut self.anchor {
            v.reference(r);
        }
        if let Some(r) = self
            .places
            .as_mut()
            .and_then(|p| p.reference_mut().as_mut())
        {
            v.reference(r);
        }
        self.objects.iter_mut().for_each(|id| v.feature(id));
        self.rules.visit(v);
    }
}

impl Links for Mirror {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        v.reference(&mut self.element);
        self.objects.iter_mut().for_each(|id| v.feature(id));
    }
}

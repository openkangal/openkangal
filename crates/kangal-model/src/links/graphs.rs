// SPDX-License-Identifier: AGPL-3.0-or-later
//! The links of graphs and textures. A graph keeps them as text in the options
//! of its nodes; what is picked there is shown as in every other feature
//! (docs/design/naming.md, "Picks that rest on a number").

use super::{LinkVisitor, Links};
use crate::artisan::{parameter_of, Artisan, DIMENSION, PARAMETER, REFERENCE};
use crate::artisan_part::{reference_of, stored};
use crate::implicit::ImplicitBody;
use crate::params::{expr, ParamRef};
use kangal_artisan::{Node, Value};

impl Links for Artisan {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        for node in &mut self.graph.graph.nodes {
            match &*node.ty {
                PARAMETER | DIMENSION => parameter(node, v),
                REFERENCE => reference(node, v),
                _ => {}
            }
        }
    }
}

fn parameter(node: &mut Node, v: &mut dyn LinkVisitor) {
    if let Some(ParamRef::Feature { mut feature, path }) = parameter_of(node) {
        v.feature(&mut feature);
        let text = expr::stored_ref(&ParamRef::Feature { feature, path });
        node.options.insert("parameter".into(), Value::Text(text));
    }
}

fn reference(node: &mut Node, v: &mut dyn LinkVisitor) {
    if let Some(mut r) = reference_of(node) {
        v.reference(&mut r);
        node.options.insert("reference".into(), stored(&r));
    }
}

impl Links for ImplicitBody {
    fn visit(&mut self, v: &mut dyn LinkVisitor) {
        self.inputs.iter_mut().for_each(|f| v.feature(f));
        if let Some(r) = &mut self.grading.direction {
            v.reference(r);
        }
        self.keep_out.bodies.iter_mut().for_each(|f| v.feature(f));
        let faces = self.grading.faces.iter_mut();
        for f in faces
            .chain(&mut self.keep_out.faces)
            .chain(&mut self.keep_out.open)
        {
            v.face(f);
        }
        if let Some(s) = &mut self.support {
            v.feature(&mut s.body);
            let marked = s.marks.iter_mut().map(|m| &mut m.face);
            for f in s.keep_free.iter_mut().chain(marked) {
                v.face(f);
            }
        }
    }
}

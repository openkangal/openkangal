// SPDX-License-Identifier: AGPL-3.0-or-later
//! The ways of looking at a product that are kept with it by name: clash
//! checks, exploded views, sections. They have numbers from the counter of the
//! components and rows in the tree, and change nothing in the product.

use crate::product::Product;

#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub enum Look {
    Check,
    Explosion,
    Section,
}

impl Look {
    /// The command that shows it.
    pub fn command(self) -> &'static str {
        match self {
            Look::Check => "asm_clash",
            Look::Explosion => "asm_taking_apart",
            Look::Section => "asm_sectioning",
        }
    }
}

impl Product {
    /// All of them, in the order of the tree: number, kind and name. The name
    /// of a check of an older file is empty.
    pub fn looks(&self) -> Vec<(u64, Look, &str)> {
        let apart = self.explosions.iter();
        let mut out: Vec<_> = apart
            .map(|e| (e.id, Look::Explosion, e.name.as_str()))
            .collect();
        let cuts = self.sections.iter();
        out.extend(cuts.map(|c| (c.id, Look::Section, c.name.as_str())));
        out.extend(self.checks().map(|c| (c.id, Look::Check, c.name.as_str())));
        out
    }

    pub fn look(&self, id: u64) -> Option<(Look, &str)> {
        let all = self.looks();
        let found = all.into_iter().find(|l| l.0 == id);
        found.map(|(_, look, name)| (look, name))
    }

    /// Removes those among `ids`.
    pub fn drop_looks(&mut self, ids: &[u64]) {
        self.explosions.retain(|e| !ids.contains(&e.id));
        self.sections.retain(|c| !ids.contains(&c.id));
        for id in ids {
            self.drop_check(*id);
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::taking_apart::Explosion;

    #[test]
    fn a_look_is_found_by_its_number_and_removed() {
        let mut p = Product::new();
        let named = |name: &str| Explosion {
            id: u64::MAX,
            name: name.into(),
            ..Explosion::default()
        };
        let one = p.keep_explosion(named("One"));
        let two = p.keep_explosion(named("Two"));
        assert_eq!(p.look(one), Some((Look::Explosion, "One")));
        p.drop_looks(&[one]);
        assert_eq!(p.look(one), None);
        assert_eq!(p.looks(), [(two, Look::Explosion, "Two")]);
    }
}

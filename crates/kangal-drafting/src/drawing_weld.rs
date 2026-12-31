// SPDX-License-Identifier: AGPL-3.0-or-later
//! Welding symbols that say what a weld of the product says
//! (docs/design/welds.md): the symbol keeps the number of the weld and its
//! signs as last taken.

use crate::drawing::View;
use crate::drawing_annot::{AnnotKind, StoredFinish, StoredWeld};

/// What the symbol of a weld says.
#[derive(Clone, Debug, PartialEq)]
pub struct WeldSign {
    pub number: u32,
    /// `None`: the drawings have no sign for its groove.
    pub weld: Option<StoredWeld>,
    pub size: String,
    pub length: String,
    pub finish: StoredFinish,
    pub all_around: bool,
    pub field: bool,
    pub tail: String,
}

impl WeldSign {
    /// Writes it into `kind`, a symbol of this weld. True when that changed.
    pub fn write(&self, kind: &mut AnnotKind) -> bool {
        let before = kind.clone();
        let AnnotKind::Weld {
            weld,
            size,
            length,
            finish,
            all_around,
            field,
            tail,
            seam,
            ..
        } = kind
        else {
            return false;
        };
        let Some(own) = self.weld.filter(|_| *seam == Some(self.number)) else {
            return false;
        };
        *weld = own;
        size.clone_from(&self.size);
        length.clone_from(&self.length);
        (*finish, *all_around, *field) = (self.finish, self.all_around, self.field);
        tail.clone_from(&self.tail);
        before != *kind
    }
}

/// Takes the signs of the welds the symbols of `v` stand for again. A weld that
/// is gone leaves its last signs, and its symbol is marked as lost. True when a symbol changed.
pub fn refresh(v: &mut View, signs: &[WeldSign]) -> bool {
    let mut changed = false;
    for a in &mut v.annotations {
        for sign in signs {
            changed |= sign.write(&mut a.kind);
        }
        a.lost |= is_gone(&a.kind, signs);
    }
    changed
}

/// Does the symbol stand for a weld that is not among `signs`: taken away, run
/// nowhere, or with a groove the drawings have no sign for?
fn is_gone(kind: &AnnotKind, signs: &[WeldSign]) -> bool {
    let AnnotKind::Weld {
        seam: Some(number), ..
    } = kind
    else {
        return false;
    };
    let mut there = signs.iter().filter(|s| s.weld.is_some());
    !there.any(|s| s.number == *number)
}

/// How many symbols of `v` stand for a weld that is gone.
pub fn gone_count(v: &View, signs: &[WeldSign]) -> usize {
    let all = v.annotations.iter();
    all.filter(|a| is_gone(&a.kind, signs)).count()
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::drawing::ViewCache;
    use crate::drawing_annot::{Annotation, StoredWeldSide, Target};

    #[test]
    fn a_symbol_whose_weld_is_gone_is_marked() {
        let sign = WeldSign {
            number: 1,
            weld: Some(StoredWeld::Fillet),
            size: "a5".into(),
            length: String::new(),
            finish: StoredFinish::None,
            all_around: false,
            field: false,
            tail: "135".into(),
        };
        let mut v = crate::test_view::view(ViewCache::default());
        v.annotations.push(Annotation {
            id: 7,
            kind: AnnotKind::Weld {
                weld: StoredWeld::VButt,
                side: StoredWeldSide::Arrow,
                size: "a3".into(),
                length: String::new(),
                finish: StoredFinish::None,
                all_around: false,
                field: false,
                tail: String::new(),
                seam: Some(1),
                target: Target::Point([0.0, 0.0]),
            },
            at: [10.0, 10.0],
            lost: false,
            pen: None,
        });
        let signs = [sign];
        assert!(refresh(&mut v, &signs));
        assert!(!v.annotations[0].lost && !refresh(&mut v, &signs));
        let there = crate::drawing_annot::view_strokes(&v, &v.annotations[0]);
        refresh(&mut v, &[]);
        assert!(v.annotations[0].lost);
        assert_eq!((gone_count(&v, &[]), gone_count(&v, &signs)), (1, 0));
        // The letters of the size say so.
        let gone = crate::drawing_annot::view_strokes(&v, &v.annotations[0]);
        assert_ne!(there, gone);
    }
}

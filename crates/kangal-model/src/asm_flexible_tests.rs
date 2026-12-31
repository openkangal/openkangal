// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the dialogs show for an element whose part may be gone.

use super::*;
use crate::asm_datum::Datum;
use crate::naming::{FaceName, Role, SubName};
use crate::reference::FramePart;
use crate::sketch::ElementId;

#[test]
fn the_element_of_a_lost_part_is_not_shown_on_another() {
    let vice: ComponentId = 2;
    let (placed, inner, data) = (Product::new(), Inner::new(), Data::new());
    // Of the vice's two jaws, 5 and 6, the first was taken out: the other
    // one has its number now.
    let mut paths = Paths::default();
    paths.push(part_id(vice, 0), vec![4]);
    paths.push(part_id(vice, 1), vec![6]);
    let built = AsBuilt {
        placed: &placed,
        shapes: &[],
        paths: &paths,
        inner: &inner,
        data: &data,
        changed: &[],
        threads: &Vec::new(),
    };
    let face = SubName::Face(FaceName::new(FeatureId(3), Role::EndCap, ElementId(1), 0));
    let datum = Datum::axis_of(None, FramePart::ALL[0]);
    for name in [ElementName::from(face), ElementName::from(datum)] {
        let of = |path: ComponentId| ElementRef {
            component: vice,
            path: vec![path],
            name: name.clone(),
        };
        let feature = match built.item_of(&of(6)) {
            SelItem::Sub { feature, .. } | SelItem::Feature(feature) => feature,
            other => panic!("{other:?}"),
        };
        assert_eq!(feature, view_id(part_id(vice, 1), 0), "the jaw left");
        let lost = built.item_of(&of(5));
        assert_eq!(lost, SelItem::Feature(view_id(vice, 0)), "the vice");
        assert!(built.element(&of(5)).is_none());
    }
}

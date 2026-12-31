// SPDX-License-Identifier: AGPL-3.0-or-later
//! What Bend Against Warping gives of a tool (docs/design/additive.md, "Bent the
//! other way"): the room of a mould against the warping of its part, and the
//! sheet as corrected press tools close on it. Both studies compare the whole
//! part, laid on the wanted one as well as a stiff motion can; no single places
//! are held to compare it.

use crate::analysis::{
    Analysis, FieldId, FieldValues, Study, FORMING, MOULDING, PRINT_BEND, TOOL_MOVED,
};
use crate::analysis_fields::{Fields, Skin, Step};
use crate::analysis_placed::PlacedBody;
use crate::analysis_source::Source;
use glam::DVec3;
use kangal_kernel::transform::Transform;
use std::sync::Arc;

/// Is `s` of the form `id` with all of these switched on?
fn has(s: &Study, id: &str, on: &[&str]) -> bool {
    let own = s.kind.form().filter(|f| f.of.id == id);
    own.is_some_and(|f| on.iter().all(|k| f.settings.is_on(k)))
}

/// Does `s` tell how the part of a mould warps?
pub(super) fn is_mould(s: &Study) -> bool {
    has(s, MOULDING.id, &["packs", "warps"])
}

/// Does `s` correct its press tools?
pub(super) fn is_press(s: &Study) -> bool {
    has(s, FORMING.id, &["release", "correct"])
}

/// The blank of `s`, which gets the sheet.
pub(super) fn blank<'a>(a: &Analysis, s: &Study, source: &'a Source) -> Option<&'a PlacedBody> {
    let own = s.solution.as_ref()?.bodies.first()?;
    source.placed_as(a.body(own.body)?.shown())
}

/// The sheet in the drawn tools and the way of each of its points into the
/// corrected ones, for a part that lies `at` its place: with the whole way it is
/// the sheet between the corrected tools. `None`: no tools were corrected.
pub(super) fn sheet(fields: &Fields, at: &Transform) -> Option<Fields> {
    // The last step is the sheet out of its tools.
    let [.., closed, out] = &fields.steps[..] else {
        return None;
    };
    let own = closed.forms.iter().find(|f| f.of == FieldId(&TOOL_MOVED))?;
    let nodes = &fields.skin.nodes;
    if [own.along.len(), closed.displacement.len()] != [nodes.len(); 2] {
        return None;
    }
    let back = at.inverse();
    let there = nodes.iter().zip(&closed.displacement).zip(&own.along);
    let drawn = there.map(|((p, d), way)| back.point(*p + *d - *way));
    let ways: Vec<DVec3> = own.along.iter().map(|way| back.vector(*way)).collect();
    let skin = Skin {
        nodes: drawn.collect(),
        // What was cut off is not of the part.
        triangles: (fields.skin.triangles.iter().enumerate())
            .filter(|(k, _)| !out.hides(*k))
            .map(|(_, t)| *t)
            .collect(),
        ..Skin::default()
    };
    Some(Fields {
        skin: Arc::new(skin),
        steps: vec![Step {
            forms: vec![FieldValues::directed(&PRINT_BEND, ways)],
            ..Step::default()
        }],
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    /// One corner of a sheet pressed down by 5 in tools that were moved by 0.25;
    /// its part stands 10 further along X, turned by a quarter about Z.
    #[test]
    fn the_sheet_between_corrected_tools_lies_in_its_own_part() {
        let turned = Transform::rotation(DVec3::ZERO, DVec3::Z, std::f64::consts::FRAC_PI_2);
        let at = turned
            .unwrap()
            .then(&Transform::translation(DVec3::X * 10.0));
        let flat = [
            DVec3::ZERO,
            DVec3::X * 4.0,
            DVec3::Y * 4.0,
            DVec3::splat(9.0),
        ];
        let nodes: Vec<DVec3> = flat.iter().map(|p| at.point(*p)).collect();
        let step = |deep: f64, hidden: Vec<u32>| Step {
            displacement: vec![DVec3::Z * -deep; 4],
            forms: vec![FieldValues::directed(
                &TOOL_MOVED,
                vec![DVec3::new(0.0, 0.1, -0.25); 4],
            )],
            hidden,
            ..Step::default()
        };
        let skin = Skin {
            nodes,
            triangles: vec![[0, 1, 2], [1, 2, 3]],
            ..Skin::default()
        };
        let fields = Fields {
            skin: Arc::new(skin),
            steps: vec![step(0.0, vec![]), step(5.0, vec![]), step(4.0, vec![1])],
        };
        let made = sheet(&fields, &at).unwrap();
        assert_eq!(made.skin.triangles, [[0, 1, 2]]);
        let ways = &made.steps[0].forms[0].along;
        // Y of the product is X of the part.
        let way = DVec3::new(0.1, 0.0, -0.25);
        for ((drawn, own), flat) in made.skin.nodes.iter().zip(ways).zip(flat) {
            assert!(own.distance(way) < 1e-12, "{own}");
            let whole = *drawn + *own;
            assert!(whole.distance(flat - DVec3::Z * 5.0) < 1e-12, "{whole}");
        }
        // Without a correction there is nothing to give.
        let mut plain = fields.clone();
        plain.steps.iter_mut().for_each(|s| s.forms.clear());
        assert!(sheet(&plain, &at).is_none());
    }
}

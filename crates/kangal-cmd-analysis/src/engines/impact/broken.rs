// SPDX-License-Identifier: AGPL-3.0-or-later
//! The outside of bodies that break: one skin with the triangles of every
//! moment, and which of them are not there in each
//! (docs/design/impact-cases.md, "Breaking").

use kangal_analysis::structure::Skins;
use std::collections::BTreeMap;

/// The face of a triangle that came up inside: it lies on none.
const NO_FACE: u32 = u32::MAX;

/// What the skins of all moments have together.
pub(super) struct Outside {
    /// Its triangles are body after body.
    pub skin: Skins,
    /// The face of its solid each triangle lies on, for each body.
    pub faces: Vec<Vec<u32>>,
    /// For each moment the triangles that are not there, by rising number.
    pub hidden: Vec<Vec<u32>>,
}

/// `whole`: the bodies as they were, with the faces of the solid under their
/// triangles. `moments`: the triangles outside in each, outwards. `parabolic`:
/// they come in fours, one for each side of an element.
pub(super) fn outside(
    whole: Skins,
    faces: Vec<Vec<u32>>,
    moments: &[&[[u32; 3]]],
    parabolic: bool,
) -> Outside {
    let group = if parabolic { 4 } else { 1 };
    // Nothing broke: no triangle is looked up.
    if moments.iter().all(|m| **m == whole.triangles[..]) {
        return Outside {
            skin: whole,
            faces,
            hidden: vec![Vec::new(); moments.len()],
        };
    }
    let mut own: Vec<Vec<[u32; 3]>> = (whole.bodies.iter())
        .map(|b| whole.triangles[b.skin.clone()].to_vec())
        .collect();
    let mut faces = faces;
    // The first triangle of a side stands for it: body, and place there.
    let mut known = BTreeMap::new();
    for (b, list) in own.iter().enumerate() {
        for (i, side) in list.chunks(group).enumerate() {
            known.insert(side[0], (b, i));
        }
    }
    let body_of = |n: u32| {
        let mut all = whole.bodies.iter();
        all.position(|b| b.nodes.contains(&(n as usize)))
    };
    let mut seen: Vec<Vec<(usize, usize)>> = Vec::with_capacity(moments.len());
    for moment in moments {
        let mut there = Vec::with_capacity(moment.len() / group);
        for side in moment.chunks(group) {
            let place = known.get(&side[0]).copied().or_else(|| {
                let b = body_of(side[0][0])?;
                let new = (b, own[b].len() / group);
                own[b].extend_from_slice(side);
                faces[b].extend(side.iter().map(|_| NO_FACE));
                known.insert(side[0], new);
                Some(new)
            });
            there.extend(place);
        }
        seen.push(there);
    }
    let mut skin = Skins {
        nodes: whole.nodes,
        triangles: Vec::new(),
        bodies: whole.bodies,
    };
    for (body, list) in skin.bodies.iter_mut().zip(&own) {
        let first = skin.triangles.len();
        skin.triangles.extend_from_slice(list);
        body.skin = first..skin.triangles.len();
    }
    let hidden = seen.iter().map(|there| {
        let mut gone = vec![true; skin.triangles.len()];
        for (b, i) in there {
            let first = skin.bodies[*b].skin.start + i * group;
            gone[first..first + group].fill(false);
        }
        let gone = gone.iter().enumerate().filter(|g| *g.1);
        gone.map(|(t, _)| t as u32).collect()
    });
    Outside {
        hidden: hidden.collect(),
        skin,
        faces,
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use glam::DVec3;
    use kangal_analysis::structure::BodyRange;

    /// Two bodies of two triangles; the first one breaks in the second
    /// moment, where another triangle comes up.
    #[test]
    fn what_comes_up_is_kept_with_its_body() {
        let whole = Skins {
            nodes: vec![DVec3::ZERO; 8],
            triangles: vec![[0, 1, 2], [1, 2, 3], [4, 5, 6], [5, 6, 7]],
            bodies: vec![
                BodyRange {
                    nodes: 0..4,
                    skin: 0..2,
                },
                BodyRange {
                    nodes: 4..8,
                    skin: 2..4,
                },
            ],
        };
        let start = whole.triangles.clone();
        let later = [[1, 2, 3], [0, 2, 3], [4, 5, 6], [5, 6, 7]];
        let faces = vec![vec![3, 1], vec![0, 0]];
        let same = outside(whole.clone(), faces.clone(), &[&start], false);
        assert_eq!(same.hidden, [Vec::<u32>::new()]);
        let out = outside(whole, faces, &[&start, &later], false);
        assert_eq!(out.skin.bodies[0].skin, 0..3);
        assert_eq!(out.skin.bodies[1].skin, 3..5);
        assert_eq!(out.skin.triangles[2], [0, 2, 3]);
        assert_eq!(out.faces, [vec![3, 1, NO_FACE], vec![0, 0]]);
        assert_eq!(out.hidden, [vec![2], vec![0]]);
    }

    /// The four triangles of a parabolic side stay together.
    #[test]
    fn sides_of_four_come_and_go_together() {
        let side = |n: u32| [[n, n + 1, n + 2], [n, n, n], [n, n, n], [n, n, n + 1]];
        let whole = Skins {
            nodes: vec![DVec3::ZERO; 9],
            triangles: side(0).to_vec(),
            bodies: vec![BodyRange {
                nodes: 0..9,
                skin: 0..4,
            }],
        };
        let out = outside(whole, vec![vec![5; 4]], &[&side(3)], true);
        assert_eq!(out.skin.triangles.len(), 8);
        assert_eq!(out.hidden, [vec![0, 1, 2, 3]]);
    }
}

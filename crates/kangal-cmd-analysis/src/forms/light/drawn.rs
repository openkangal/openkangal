// SPDX-License-Identifier: AGPL-3.0-or-later
//! The bodies as the pictures of a study of light have them: their display
//! triangles, joined at the corners within each face.

use crate::analysis::SolvedBody;
use crate::analysis_fields::Skin;
use crate::engines::BodyOf;
use glam::DVec3;
use std::collections::HashMap;

/// Told apart also by eyes that see red and green alike (M. Okabe, K. Ito
/// 2002).
pub(super) const INKS: [[u8; 3]; 7] = [
    [0, 114, 178],
    [230, 159, 0],
    [0, 158, 115],
    [213, 94, 0],
    [204, 121, 167],
    [86, 180, 233],
    [110, 110, 110],
];

pub(super) struct Drawn {
    pub(super) skin: Skin,
    /// The first node of each body, and one past the last.
    pub(super) first: Vec<usize>,
    /// The body of each node and its face there.
    pub(super) on: Vec<(usize, usize)>,
    /// Of the bodies an analysis lists.
    pub(super) bodies: Vec<SolvedBody>,
}

pub(super) fn drawn(bodies: &[BodyOf]) -> Drawn {
    let mut out = Drawn {
        skin: Skin::default(),
        first: vec![0],
        on: Vec::new(),
        bodies: Vec::new(),
    };
    for (b, body) in bodies.iter().enumerate() {
        let from = out.skin.triangles.len();
        let mut tris: Vec<_> = body.solid.mesh.tris.iter().collect();
        tris.sort_by_key(|t| t.face);
        // A corner two faces share is there for each: their angles differ.
        let mut known: HashMap<(u32, [u64; 3]), u32> = HashMap::new();
        for t in tris {
            let corner = |p: DVec3| {
                let key = (t.face, p.to_array().map(|x| (x + 0.0).to_bits()));
                *known.entry(key).or_insert_with(|| {
                    out.skin.nodes.push(p);
                    out.on.push((b, t.face as usize));
                    out.skin.nodes.len() as u32 - 1
                })
            };
            let corners = t.p.map(corner);
            out.skin.triangles.push(corners);
            out.skin.faces.push(t.face);
        }
        if let Some(id) = body.id {
            out.bodies.push(SolvedBody {
                body: id,
                nodes: [out.first[b], out.skin.nodes.len()],
                skin: [from, out.skin.triangles.len()],
            });
        }
        out.first.push(out.skin.nodes.len());
    }
    out
}

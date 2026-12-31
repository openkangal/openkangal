// SPDX-License-Identifier: AGPL-3.0-or-later
//! Models put together: the one that comes on top gets new numbers.

use crate::model::{Link, Load, Model, Place};

/// Where the numbers of a model that was put on top of another one begin.
#[derive(Clone, Copy, Debug, PartialEq, Eq)]
pub struct Start {
    pub point: u32,
    pub shell: usize,
    pub beam: usize,
    pub solid: u32,
    pub spring: usize,
}

impl Start {
    pub fn place(&self, place: Place) -> Place {
        match place {
            Place::Point(p) => Place::Point(p + self.point),
            Place::Solid { body, node } => Place::Solid {
                body: body + self.solid,
                node,
            },
        }
    }

    /// A load of the model as one of the whole. [`Load::Gravity`] and
    /// [`Load::Free`] act on everything there is.
    pub fn load(&self, mut load: Load) -> Load {
        match &mut load {
            Load::Force { place, .. } => *place = self.place(*place),
            Load::Pressure { shell, .. } | Load::OnShell { shell, .. } => *shell += self.shell,
            Load::OnEdge { shell, ends, .. } => {
                *shell += self.shell;
                ends.iter_mut().for_each(|p| *p += self.point);
            }
            Load::OnBeam { beam, .. } => *beam += self.beam,
            Load::Gravity(_) | Load::Free(_) => {}
        }
        load
    }

    fn link(&self, mut link: Link) -> Link {
        match &mut link {
            Link::Follow { place, of } => {
                *place = self.place(*place);
                of.iter_mut().for_each(|o| o.0 += self.point);
            }
            Link::Mean { point, of } => {
                *point += self.point;
                of.iter_mut().for_each(|o| o.0 = self.place(o.0));
            }
        }
        link
    }
}

impl Model {
    /// Adds everything of `other`, which nothing joins to this one yet.
    pub fn append(&mut self, other: Model) -> Start {
        let start = Start {
            point: self.points.len() as u32,
            shell: self.shells.len(),
            beam: self.beams.len(),
            solid: self.solids.len() as u32,
            spring: self.springs.len(),
        };
        let (layers, bars) = (self.layers.len(), self.bars.len());
        self.points.extend(other.points);
        self.layers.extend(other.layers);
        self.bars.extend(other.bars);
        self.solids.extend(other.solids);
        self.shells.extend(other.shells.into_iter().map(|s| {
            let mut s = s.with_points_from(start.point);
            s.layers += layers;
            s
        }));
        self.beams.extend(other.beams.into_iter().map(|mut b| {
            b.ends = b.ends.map(|p| p + start.point);
            b.bar += bars;
            b
        }));
        self.links
            .extend(other.links.into_iter().map(|l| start.link(l)));
        self.hinges.extend(other.hinges.into_iter().map(|mut h| {
            for p in [&mut h.point, &mut h.on, &mut h.own] {
                *p += start.point;
            }
            h
        }));
        self.holds.extend(other.holds.into_iter().map(|mut h| {
            h.place = start.place(h.place);
            h
        }));
        self.rails.extend(other.rails.into_iter().map(|mut r| {
            r.place = start.place(r.place);
            r
        }));
        self.springs.extend(other.springs.into_iter().map(|mut s| {
            s.of.iter_mut().for_each(|o| o.0 += start.point);
            s
        }));
        start
    }
}

#[cfg(test)]
mod tests {
    use crate::*;
    use glam::DVec3;

    /// A strip that is held and pulled; two of them put together do what each
    /// does alone.
    #[test]
    fn two_models_do_as_each_alone() {
        let strip = |thickness: f64| {
            let mut m = Model {
                points: [[0.0, 0.0], [10.0, 0.0], [10.0, 4.0], [0.0, 4.0]]
                    .map(|[x, y]| DVec3::new(x, y, 0.0))
                    .to_vec(),
                layers: vec![Layers::even(thickness, Ply::even(1000.0, 0.3, 0.0))],
                shells: vec![Shell::new(&[0, 1, 2, 3], 0, DVec3::X).unwrap()],
                ..Model::default()
            };
            m.hold_where(|p| p.x == 0.0, &[X, Y, Z, TURN_X, TURN_Y, TURN_Z]);
            let pull = Load::OnEdge {
                shell: 0,
                ends: [1, 2],
                force: [DVec3::new(1.0, 0.0, 0.2); 2],
            };
            (m, pull)
        };
        let ((mut one, first), (other, second)) = (strip(1.0), strip(2.0));
        let alone = [(&one, &first), (&other, &second)].map(|(m, l)| {
            let r = m.rest(&[vec![l.clone()]], &|| false).unwrap();
            r[0].at(Place::Point(1)).unwrap()[0]
        });
        let start = one.append(other);
        let loads = vec![first, start.load(second)];
        let r = one.rest(&[loads], &|| false).unwrap().remove(0);
        for (n, alone) in [1, start.point + 1].into_iter().zip(alone) {
            let own = r.at(Place::Point(n)).unwrap()[0];
            assert!((own - alone).length() < 1e-9 * alone.length());
        }
    }
}

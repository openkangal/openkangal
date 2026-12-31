// SPDX-License-Identifier: AGPL-3.0-or-later
//! Walls that are told instead of found: which face leads, how thick the wall
//! under it is and where its middle lies (docs/design/shells-and-beams.md,
//! "Walls by choice").
//!
//! The points of the shell stay in the middle of the wall as it is drawn, so
//! that they meet those of its neighbours. A wall of another thickness, or one
//! that lies elsewhere, has its middle beside them: an eccentric shell.

use crate::MidsurfaceError;
use glam::DVec3;
use kangal_geom::brep::FaceId;

/// How thick a wall that was chosen is.
#[derive(Clone, Debug, PartialEq)]
pub enum Thickness {
    /// The way to the face across, as for walls that are found.
    Found,
    /// The same at every place, however much it differs: a boss or a rib on
    /// the other side makes the wall thicker there.
    Everywhere,
    /// mm.
    Typed(f64),
    /// By the place along a direction: rows of place and thickness, mm, by
    /// rising place. Between two rows it runs straight, beyond them it stays.
    Along(DVec3, Vec<[f64; 2]>),
}

/// Where the middle of such a wall lies.
#[derive(Clone, Copy, Debug, PartialEq)]
pub enum Lies {
    /// In the middle of the wall as drawn.
    Middle,
    /// Half its thickness under the chosen face: that side stays.
    Under,
    /// So far under the chosen face, mm; below 0 above it.
    Off(f64),
}

/// A wall as the user says it.
#[derive(Clone, Debug, PartialEq)]
pub struct Chosen {
    /// The faces on one side of it. They lead.
    pub faces: Vec<FaceId>,
    pub thickness: Thickness,
    pub lies: Lies,
}

/// A wall under a triangle, seen from its leading face.
#[derive(Clone, Copy, Debug, PartialEq)]
pub(crate) struct Under {
    pub thickness: f64,
    /// Of the wall as it is drawn: the points lie half of it deep.
    pub drawn: f64,
    /// From the points to the middle of the wall, along the normal.
    pub offset: f64,
}

/// What was chosen for each face.
pub(crate) struct Choices<'a> {
    of: Vec<Option<&'a Chosen>>,
}

impl<'a> Choices<'a> {
    pub fn new(all: &'a [Chosen], faces: usize) -> Result<Choices<'a>, MidsurfaceError> {
        let mut of: Vec<Option<&Chosen>> = vec![None; faces];
        for one in all {
            let sound = match &one.thickness {
                Thickness::Typed(t) => t.is_finite() && *t > 0.0,
                Thickness::Along(way, rows) => {
                    way.is_finite()
                        && way.length() > 0.0
                        && !rows.is_empty()
                        && rows
                            .iter()
                            .all(|r| r[0].is_finite() && r[1].is_finite() && r[1] > 0.0)
                        && rows.windows(2).all(|w| w[0][0] <= w[1][0])
                }
                Thickness::Found | Thickness::Everywhere => true,
            };
            let placed = !matches!(one.lies, Lies::Off(by) if !by.is_finite());
            if !sound || !placed {
                return Err(MidsurfaceError::BadChoice("its thickness is no thickness"));
            }
            for face in &one.faces {
                let own = of.get_mut(*face);
                let own = own.ok_or(MidsurfaceError::BadChoice("its face is not there"))?;
                if own.is_some_and(|other| !std::ptr::eq(other, one)) {
                    return Err(MidsurfaceError::BadChoice("a face has two of them"));
                }
                *own = Some(one);
            }
        }
        Ok(Choices { of })
    }

    pub fn is_chosen(&self, face: FaceId) -> bool {
        self.of[face].is_some()
    }

    /// Is the thickness of this face that of the part at every place?
    pub fn is_read(&self, face: FaceId) -> bool {
        self.of[face]
            .is_none_or(|c| matches!(c.thickness, Thickness::Found | Thickness::Everywhere))
    }

    /// Is it read anew at every place?
    pub fn is_everywhere(&self, face: FaceId) -> bool {
        self.of[face].is_some_and(|c| c.thickness == Thickness::Everywhere)
    }

    /// The wall under a triangle of `face` with its middle at `at`. `usual`: the
    /// thickness by the rules for walls that are found; `across`: the way to
    /// whatever lies across; `typical`: that of the whole face.
    pub fn under(
        &self,
        face: FaceId,
        at: DVec3,
        (usual, across, typical): (f64, Option<f64>, f64),
    ) -> Result<Under, MidsurfaceError> {
        let found = |t: f64| Under {
            thickness: t,
            drawn: t,
            offset: 0.0,
        };
        let Some(one) = self.of[face] else {
            return Ok(found(usual));
        };
        let known = |t: f64| match t > 0.0 {
            true => Ok(t),
            false => Err(MidsurfaceError::NothingAcross(face)),
        };
        let (thickness, drawn) = match &one.thickness {
            Thickness::Found => (known(usual)?, usual),
            // The points stay level: only the wall under them changes.
            Thickness::Everywhere => (known(across.unwrap_or(usual))?, known(typical)?),
            Thickness::Typed(t) => (*t, if usual > 0.0 { usual } else { *t }),
            Thickness::Along(way, rows) => {
                let t = by_place(rows, at.dot(way.normalize()));
                (t, if usual > 0.0 { usual } else { t })
            }
        };
        // Depths under the chosen face.
        let middle = match (one.lies, &one.thickness) {
            (_, Thickness::Everywhere) | (Lies::Under, _) => 0.5 * thickness,
            (Lies::Middle, _) => 0.5 * drawn,
            (Lies::Off(by), _) => by,
        };
        Ok(Under {
            thickness,
            drawn,
            offset: 0.5 * drawn - middle,
        })
    }
}

fn by_place(rows: &[[f64; 2]], x: f64) -> f64 {
    let n = rows.partition_point(|r| r[0] <= x);
    match (n.checked_sub(1).map(|i| rows[i]), rows.get(n)) {
        (Some(a), Some(b)) => a[1] + (b[1] - a[1]) * (x - a[0]) / (b[0] - a[0]),
        (Some(a), None) => a[1],
        (None, Some(b)) => b[1],
        (None, None) => 0.0,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn one(thickness: Thickness, lies: Lies) -> Vec<Chosen> {
        vec![Chosen {
            faces: vec![0],
            thickness,
            lies,
        }]
    }

    fn under(all: &[Chosen], across: f64) -> Under {
        let own = Choices::new(all, 2).unwrap();
        own.under(0, DVec3::X * 5.0, (2.0, Some(across), 2.0))
            .unwrap()
    }

    /// Drawn 2 thick, its points 1 deep.
    #[test]
    fn a_wall_lies_where_it_is_told() {
        let typed = |lies| under(&one(Thickness::Typed(3.0), lies), 2.0);
        assert_eq!(typed(Lies::Middle).offset, 0.0);
        // The chosen side stays: the middle is 1.5 deep.
        assert_eq!(typed(Lies::Under).offset, -0.5);
        assert_eq!(typed(Lies::Off(0.0)).offset, 1.0);
        assert_eq!(typed(Lies::Off(0.0)).thickness, 3.0);
        // Under a boss of 4 more.
        let boss = under(&one(Thickness::Everywhere, Lies::Middle), 6.0);
        assert_eq!((boss.thickness, boss.drawn, boss.offset), (6.0, 2.0, -2.0));
    }

    #[test]
    fn a_table_runs_straight_and_stays_at_its_ends() {
        let rows = [[0.0, 1.0], [10.0, 3.0]];
        let at = [-1.0, 0.0, 5.0, 10.0, 99.0].map(|x| by_place(&rows, x));
        assert_eq!(at, [1.0, 1.0, 2.0, 3.0, 3.0]);
        let all = one(
            Thickness::Along(DVec3::X * 2.0, rows.to_vec()),
            Lies::Middle,
        );
        assert_eq!(under(&all, 2.0).thickness, 2.0);
    }

    #[test]
    fn what_makes_no_sense_is_refused() {
        for t in [0.0, -1.0, f64::NAN] {
            assert!(Choices::new(&one(Thickness::Typed(t), Lies::Middle), 1).is_err());
        }
        let mut two = one(Thickness::Found, Lies::Middle);
        two.extend(one(Thickness::Typed(1.0), Lies::Middle));
        assert!(Choices::new(&two, 1).is_err());
        assert!(Choices::new(&one(Thickness::Found, Lies::Middle), 0).is_err());
        let all = one(Thickness::Found, Lies::Middle);
        let own = Choices::new(&all, 1).unwrap();
        let none = own.under(0, DVec3::ZERO, (0.0, None, 0.0));
        assert_eq!(none, Err(MidsurfaceError::NothingAcross(0)));
    }
}

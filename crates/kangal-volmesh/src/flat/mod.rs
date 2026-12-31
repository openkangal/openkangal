// SPDX-License-Identifier: AGPL-3.0-or-later
//! The one flat mesher: triangles with six nodes over outlines in a plane.
//! It meshes the bodies of a slice alone (docs/design/slices.md), or one side
//! of the gap of a machine with the air around its bodies
//! (docs/design/machines.md, "The mesh"). Bodies that touch share their nodes.
//! The skin of a solid is meshed on its exact faces instead
//! ([`crate::surface_mesh`]).

mod chains;
mod delaunay;
mod fill;
mod lines;
pub mod plane;
mod size;

pub use kangal_field::flat::FlatMesh;
pub use plane::{Outline, P};

use std::fmt;

/// An outline by its number and a mark of its sides.
pub type Line = [u32; 2];

/// What [`FlatMesh::sides`] calls a marked line.
pub fn line_name([outline, mark]: Line) -> String {
    format!("{outline}:{mark}")
}

/// What is meshed. Outlines must not overlap.
#[derive(Clone, Copy, Debug)]
pub struct Domain<'a> {
    pub outlines: &'a [&'a Outline],
    /// Of each loop of each outline a mark for the way from every point to the
    /// next; ways with one mark become a named line ([`line_name`]). Empty:
    /// nothing is named.
    pub marks: &'a [Vec<Vec<u32>>],
    /// Sizes asked for along marked lines.
    pub wanted: &'a [(Line, f64)],
    /// Triangles around a full circle; `None`: bends ask for nothing.
    pub per_circle: Option<f64>,
    /// `None`: the bodies alone, with nothing between them.
    pub gap: Option<Gap>,
    /// The largest triangles.
    pub size: f64,
    /// How far the outlines may be off what was drawn.
    pub off: f64,
}

/// One side of the gap of a machine: everything out to the circle in the gap
/// where the two sides meet. A sector ends at two rays whose nodes belong
/// together.
#[derive(Clone, Copy, Debug)]
pub struct Gap {
    /// Is it the side within the gap?
    pub within: bool,
    /// The circle in the gap, and how many triangles stand on it.
    pub ring: f64,
    pub ring_elements: usize,
    /// Where the sector begins and how far it goes; all round without rays.
    pub start: f64,
    pub span: f64,
    pub is_sector: bool,
    /// Where the outer side ends.
    pub outside: f64,
}

/// A mesh with what the two sides of a gap need beside it.
#[derive(Clone, Debug, Default)]
pub struct FlatMeshed {
    /// Its bodies are the outlines by number; the air comes after them.
    pub mesh: FlatMesh,
    /// The number of the air.
    pub air: u32,
    /// The nodes on the circle in the gap by rising angle, corners and middles
    /// in turn. The end of a sector is left out: it belongs to its beginning.
    pub ring: Vec<u32>,
    /// Nodes of the second ray and those of the first they belong to.
    pub pairs: Vec<[u32; 2]>,
    /// Nodes at the very outside.
    pub rim: Vec<u32>,
    /// The node on the axis of a sector.
    pub tip: Option<u32>,
}

impl FlatMeshed {
    /// The outline triangle `t` lies in; `None`: air.
    pub fn outline(&self, t: usize) -> Option<u32> {
        Some(self.mesh.bodies[t]).filter(|b| *b != self.air)
    }
}

/// Why there is no mesh.
#[derive(Clone, Debug, PartialEq, Eq)]
pub enum FlatMeshError {
    /// In words.
    Failed(String),
    /// Two of the outlines lie on each other, by number.
    Overlap([usize; 2]),
}

impl fmt::Display for FlatMeshError {
    fn fmt(&self, f: &mut fmt::Formatter<'_>) -> fmt::Result {
        match self {
            FlatMeshError::Failed(why) => write!(f, "{why}"),
            FlatMeshError::Overlap(_) => write!(f, "two bodies overlap in the section"),
        }
    }
}

impl std::error::Error for FlatMeshError {}

pub fn mesh(domain: &Domain) -> Result<FlatMeshed, FlatMeshError> {
    let lines = lines::Lines::of(domain)?;
    fill::fill(domain, lines)
}

#[cfg(test)]
mod tests {
    use super::plane::{length, polar, sub, turned};
    use super::*;
    use std::f64::consts::{FRAC_PI_2, PI, TAU};

    fn area(m: &FlatMeshed, t: usize) -> f64 {
        let m = &m.mesh;
        // Exact for sides bent as parabolas: 2/3 of their height.
        let p = m.triangles[t].map(|n| m.nodes[n as usize]);
        let cross = |a: P, b: P, c: P| {
            let (u, v) = (sub(b, a), sub(c, a));
            0.5 * (u[0] * v[1] - u[1] * v[0])
        };
        let side = |a: P, b: P, m: P| 4.0 / 3.0 * cross(a, m, b);
        cross(p[0], p[1], p[2])
            + side(p[0], p[1], p[3])
            + side(p[1], p[2], p[4])
            + side(p[2], p[0], p[5])
    }

    #[test]
    fn a_disc_with_magnets_is_filled() {
        let iron = Outline::ring(5.0, 20.0, 400);
        let magnets: Vec<Outline> = (0..4)
            .map(|k| Outline::arc([20.0, 23.0], 0.3 + FRAC_PI_2 * f64::from(k), 1.1, 40))
            .collect();
        let outlines: Vec<&Outline> = std::iter::once(&iron).chain(&magnets).collect();
        let inner = Gap {
            within: true,
            ring: 23.3,
            ring_elements: 240,
            start: 0.0,
            span: TAU,
            is_sector: false,
            outside: 0.0,
        };
        let whole = Domain {
            outlines: &outlines,
            marks: &[],
            wanted: &[],
            per_circle: None,
            gap: Some(inner),
            size: 3.0,
            off: 1e-3,
        };
        let m = mesh(&whole).unwrap();
        let sum = |region: Option<u32>| -> f64 {
            (0..m.mesh.triangles.len())
                .filter(|t| m.outline(*t) == region)
                .map(|t| area(&m, t))
                .sum()
        };
        assert!(
            (sum(Some(0)) / (PI * 375.0) - 1.0).abs() < 2e-4,
            "{}",
            sum(Some(0))
        );
        assert!(
            (sum(Some(2)) / (0.55 * 129.0) - 1.0).abs() < 1e-3,
            "{}",
            sum(Some(2))
        );
        assert_eq!(m.ring.len(), 480);
        assert!((0..m.mesh.triangles.len()).all(|t| area(&m, t) > 0.0));

        // The other side of the gap, all round: a ring with nothing within.
        let yoke = Outline::ring(24.0, 30.0, 400);
        let outer = Domain {
            outlines: &[&yoke],
            gap: Some(Gap {
                within: false,
                ring: 23.7,
                outside: 34.0,
                ..inner
            }),
            ..whole
        };
        let m = mesh(&outer).unwrap();
        let all: f64 = (0..m.mesh.triangles.len()).map(|t| area(&m, t)).sum();
        let known = PI * (34.0 * 34.0 - 23.7 * 23.7);
        assert!((all / known - 1.0).abs() < 1e-4, "{all} {known}");

        // A quarter whose rays go through magnets and iron.
        let quarter = Domain {
            gap: Some(Gap {
                start: 0.6,
                span: FRAC_PI_2,
                is_sector: true,
                ring_elements: 60,
                ..inner
            }),
            ..whole
        };
        let m = mesh(&quarter).unwrap();
        let all: f64 = (0..m.mesh.triangles.len()).map(|t| area(&m, t)).sum();
        assert!((all / (PI * 23.3 * 23.3 / 4.0) - 1.0).abs() < 1e-4, "{all}");
        assert_eq!(m.ring.len(), 120);
        assert!(m.pairs.len() > 10 && m.tip.is_some());
        for [b, a] in &m.pairs {
            let [b, a] = [b, a].map(|n| m.mesh.nodes[*n as usize]);
            assert!(length(sub(b, turned(a, FRAC_PI_2))) < 1e-9);
        }
    }

    /// A narrow sector between two smooth circles: neither has a point of its
    /// halves there.
    #[test]
    fn a_narrow_sector_keeps_its_circles() {
        let yoke = Outline::ring(24.0, 30.0, 720);
        let narrow = Domain {
            outlines: &[&yoke],
            marks: &[],
            wanted: &[],
            per_circle: None,
            gap: Some(Gap {
                within: false,
                ring: 23.0,
                ring_elements: 24,
                start: 0.41,
                span: TAU / 40.0,
                is_sector: true,
                outside: 33.0,
            }),
            size: 2.0,
            off: 1e-3,
        };
        let m = mesh(&narrow).unwrap();
        let iron = (0..m.mesh.triangles.len()).filter(|t| m.outline(*t) == Some(0));
        let iron: f64 = iron.map(|t| area(&m, t)).sum();
        let known = PI * (900.0 - 576.0) / 40.0;
        assert!((iron / known - 1.0).abs() < 1e-3, "{iron} {known}");
    }

    /// A plate with a hole beside a second plate that touches it over a part
    /// of its side.
    #[test]
    fn bodies_alone_share_what_they_touch_and_keep_their_names() {
        let hole: Vec<P> = (0..90)
            .map(|i| polar(2.0, TAU * f64::from(i) / 90.0))
            .collect();
        let plate = Outline {
            loops: vec![
                vec![[-10.0, -5.0], [10.0, -5.0], [10.0, 5.0], [-10.0, 5.0]],
                hole,
            ],
        };
        let other = Outline {
            loops: vec![vec![[10.0, -2.0], [16.0, -2.0], [16.0, 2.0], [10.0, 2.0]]],
        };
        let marks = [vec![vec![0, 1, 2, 3], vec![4; 90]], vec![vec![0, 1, 2, 3]]];
        let both = Domain {
            outlines: &[&plate, &other],
            marks: &marks,
            wanted: &[([1, 1], 0.5)],
            per_circle: Some(24.0),
            gap: None,
            size: 2.0,
            off: 1e-3,
        };
        let m = mesh(&both).unwrap();
        m.mesh.check().unwrap();
        assert!(!m.mesh.bodies.contains(&m.air));
        let of = |b: u32| -> f64 {
            let all = (0..m.mesh.triangles.len()).filter(|t| m.mesh.bodies[*t] == b);
            all.map(|t| area(&m, t)).sum()
        };
        assert!((of(0) - (200.0 - 4.0 * PI)).abs() < 0.05, "{}", of(0));
        assert!((of(1) - 24.0).abs() < 1e-9, "{}", of(1));
        assert_eq!(m.mesh.pieces().1, 1);
        // The hole all round, the shared part once for each body.
        let long = |line: Line| -> f64 {
            let sides = &m.mesh.sides[&line_name(line)];
            let ends = sides.iter().map(|s| m.mesh.side_nodes(*s));
            ends.map(|[a, b, _]| length(sub(m.mesh.nodes[a as usize], m.mesh.nodes[b as usize])))
                .sum()
        };
        assert!((long([0, 4]) / (4.0 * PI) - 1.0).abs() < 0.01);
        assert!((long([0, 1]) - 10.0).abs() < 1e-9 && (long([1, 3]) - 4.0).abs() < 1e-9);
        assert!(m.mesh.sides[&line_name([0, 4])].len() >= 24);
        assert!(m.mesh.sides[&line_name([1, 1])].len() >= 8);
    }
}

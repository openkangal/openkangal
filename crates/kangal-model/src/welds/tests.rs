// SPDX-License-Identifier: AGPL-3.0-or-later
//! Seams on plates and tubes against numbers worked out by hand
//! (docs/design/welds.md, "Known answers").

use super::run::lay;
use super::*;
use crate::analysis::WeldForm;
use crate::welds::lines::SideOf;
use glam::DVec3;
use kangal_drafting::drawing_annot::{AnnotKind, StoredFinish, StoredWeld, StoredWeldSide, Target};
use kangal_kernel::brep::Solid;
use kangal_kernel::geom::{Frame, Mesh};
use kangal_kernel::primitive::{make_box, make_cylinder};
use kangal_kernel::tess::tessellate;

struct Drawn {
    solid: Solid,
    mesh: Mesh,
}

impl Drawn {
    fn new(solid: Solid) -> Drawn {
        let mesh = tessellate(&solid);
        Drawn { solid, mesh }
    }

    fn plate(lo: [f64; 3], hi: [f64; 3]) -> Drawn {
        let (lo, size) = (DVec3::from(lo), DVec3::from(hi) - DVec3::from(lo));
        let frame = Frame::new(lo, DVec3::Z, DVec3::X).unwrap();
        Drawn::new(make_box(&frame, size.x, size.y, size.z).unwrap())
    }

    fn side(&self, faces: Vec<usize>) -> SideOf<'_> {
        SideOf {
            solid: &self.solid,
            mesh: &self.mesh,
            faces,
        }
    }

    /// The face that looks along `out`.
    fn towards(&self, out: DVec3) -> SideOf<'_> {
        let looks = |f: &usize| {
            let own = self.mesh.tris.iter().filter(|t| t.face as usize == *f);
            let normal = |t: &kangal_kernel::geom::Tri| {
                let n = (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).normalize();
                n.dot(out) > 0.999
            };
            own.clone().count() > 0 && own.clone().all(normal)
        };
        let faces: Vec<usize> = (0..self.solid.faces.len()).filter(looks).collect();
        assert_eq!(faces.len(), 1);
        self.side(faces)
    }

    /// The edge whose points are all as `at` says.
    fn edge(&self, at: impl Fn(DVec3) -> bool) -> usize {
        let own = |e: &usize| self.side(Vec::new()).points(*e).into_iter().all(&at);
        (0..self.solid.edges.len()).find(own).expect("an edge")
    }
}

fn seam(bead: Bead) -> Seam {
    Seam {
        id: 1,
        number: 1,
        name: "Weld.1".into(),
        sides: Default::default(),
        edges: Vec::new(),
        bead,
        start: 0.0,
        end: 0.0,
        pieces: None,
        on_site: false,
        process: String::new(),
        quality: String::new(),
        density: FILLER,
        extra: Map::new(),
    }
}

fn fillet(size: Size) -> Seam {
    seam(Bead::Fillet { size, raised: 0.0 })
}

fn near(got: f64, want: f64) {
    assert!((got - want).abs() <= 1e-5 * want, "{got} vs {want}");
}

/// A ground plate and an upright one 10 thick, `long` in y, `up` above it.
fn corner(long: f64, up: f64) -> [Drawn; 2] {
    [
        Drawn::plate([0.0, 0.0, up], [10.0, long, 60.0 + up]),
        Drawn::plate([-50.0, 0.0, -12.0], [60.0, long, 0.0]),
    ]
}

#[test]
fn a_fillet_of_throat_5_over_100() {
    let [rib, ground] = corner(100.0, 0.0);
    let sides = [rib.towards(DVec3::X), ground.towards(DVec3::Z)];
    let w = fillet(Size::Throat(5.0));
    let now = lay(&w, &sides, &[], Now::default()).unwrap();
    assert_eq!((now.runs.len(), now.problem), (1, None));
    near(now.length, 100.0);
    near(now.area, 25.0);
    near(now.volume, 2500.0);
    near(now.mass, 0.019625);
    near(now.angle, std::f64::consts::FRAC_PI_2);
    // The thinner of 10 and 12.
    near(now.thickness, 10.0);
    // Its face ends on both plates.
    let face = now.runs[0].face[0];
    assert!((face[0].z - 5.0 * std::f64::consts::SQRT_2).abs() < 1e-9);
    assert!(face[1].z.abs() < 1e-9);
    // A leg of 5 is half of that metal.
    let w = fillet(Size::Leg(5.0));
    let now = lay(&w, &sides, &[], Now::default()).unwrap();
    near(now.volume, 1250.0);
    near(now.throat, 3.535534);
}

/// Round a tube the middle of the section is further out than the corner.
#[test]
fn a_fillet_round_a_tube() {
    let ground = Drawn::plate([-50.0, -50.0, -10.0], [50.0, 50.0, 0.0]);
    let frame = Frame::new(DVec3::ZERO, DVec3::Z, DVec3::X).unwrap();
    let tube = Drawn::new(make_cylinder(&frame, 20.0, 60.0).unwrap());
    let round = (0..tube.solid.faces.len()).find(|f| {
        let mut own = tube.mesh.tris.iter().filter(|t| t.face as usize == *f);
        own.any(|t| t.p.iter().any(|p| p.z < 1.0) && t.p.iter().any(|p| p.z > 1.0))
    });
    let sides = [tube.side(vec![round.unwrap()]), ground.towards(DVec3::Z)];
    let w = fillet(Size::Leg(5.0));
    let now = lay(&w, &sides, &[], Now::default()).unwrap();
    assert!(now.runs[0].closed);
    near(now.length, std::f64::consts::TAU * 20.0);
    near(now.volume, 1701.696);
}

#[test]
fn a_v_between_two_plates() {
    let left = Drawn::plate([0.0, 0.0, 0.0], [60.0, 100.0, 10.0]);
    let right = Drawn::plate([62.0, 0.0, 0.0], [120.0, 100.0, 10.0]);
    let sides = [left.towards(DVec3::X), right.towards(-DVec3::X)];
    let v = |gap, depth| {
        seam(Bead::Butt {
            groove: Groove::V,
            gap,
            land: 1.0,
            angle: 60f64.to_radians(),
            radius: 0.0,
            depth,
        })
    };
    let now = lay(&v(2.0, None), &sides, &[], Now::default()).unwrap();
    assert_eq!(now.problem, None);
    near(now.volume, 6676.54);
    near(now.mass, 0.0524108);
    assert_eq!(
        now.form(&v(2.0, None)),
        Some(WeldForm::Butt { throat: None })
    );
    // 6 deep: 2 x 6 and the V of 6 without a land.
    let now = lay(&v(2.0, Some(6.0)), &sides, &[], Now::default()).unwrap();
    near(now.area, 12.0 + 36.0 / 3f64.sqrt());
    near(now.throat, 6.0);
    let deep = lay(&v(2.0, Some(11.0)), &sides, &[], Now::default());
    assert_eq!(deep, Err("weld_deeper"));
    // The plates stand 2 apart, not 5.
    let now = lay(&v(5.0, None), &sides, &[], Now::default()).unwrap();
    assert_eq!(now.problem, Some("weld_other_gap"));
}

#[test]
fn a_weld_in_pieces() {
    let [rib, ground] = corner(400.0, 0.0);
    let sides = [rib.towards(DVec3::X), ground.towards(DVec3::Z)];
    let mut w = fillet(Size::Throat(5.0));
    w.pieces = Some(Pieces {
        length: 50.0,
        gap: 50.0,
    });
    let now = lay(&w, &sides, &[], Now::default()).unwrap();
    let row = now.runs[0].row.unwrap();
    assert_eq!(row.count, 4);
    near(row.rest, 25.0);
    // Four bars through the middle of the section, a third of the leg off both
    // plates.
    let there = Now {
        weighs: true,
        ..now.clone()
    };
    let metal = Metal::of(&w, &there).unwrap();
    assert_eq!(metal.bars.len(), 4);
    assert!(metal.bars.iter().all(|b| (b.volume - 1250.0).abs() < 0.02));
    let off = 5.0 * std::f64::consts::SQRT_2 / 3.0;
    let mid = |k: usize| metal.bars[k].ends[0].lerp(metal.bars[k].ends[1], 0.5);
    near(mid(0).x, 10.0 + off);
    near(mid(0).z, off);
    near((mid(0).y - mid(3).y).abs(), 300.0);
    near(mid(0).y + mid(3).y, 400.0);
    near(now.length, 200.0);
    near(now.volume, 5000.0);
    near(now.mass, 0.03925);
    // A study would take it for a whole one.
    assert_eq!(now.form(&w), None);
    w.process = "135".into();
    let said = words::sign(&w, &now);
    assert_eq!(said.length, "4 x 50 (50)");
    assert_eq!((said.size.as_str(), said.tail.as_str()), ("a5", "135"));
    let mut drawn = AnnotKind::Weld {
        weld: StoredWeld::Spot,
        side: StoredWeldSide::Other,
        size: "a3".into(),
        length: String::new(),
        finish: StoredFinish::Flush,
        all_around: true,
        field: true,
        tail: String::new(),
        seam: Some(2),
        target: Target::Point([0.0, 0.0]),
    };
    // The sign of another weld.
    assert!(!said.write(&mut drawn));
    if let AnnotKind::Weld { seam, .. } = &mut drawn {
        *seam = Some(1);
    }
    assert!(said.write(&mut drawn));
    assert!(!said.write(&mut drawn));
    let AnnotKind::Weld {
        size, side, weld, ..
    } = drawn
    else {
        panic!("a weld");
    };
    assert_eq!((size.as_str(), weld), ("a5", StoredWeld::Fillet));
    assert_eq!(side, StoredWeldSide::Other);
}

/// Parts 1 and 2; a mass typed for both has the weld in it.
#[test]
fn a_weld_weighs_where_its_parts_do() {
    use crate::asm_flexible::Paths;
    use crate::component_state::Weights;
    let element = |component| crate::asm_constraint::ElementRef {
        component,
        path: Vec::new(),
        name: crate::naming::SubName::Face(crate::naming::FaceName::new(
            crate::doc::FeatureId(1),
            crate::naming::Role::Side,
            crate::sketch::ElementId(0),
            0,
        ))
        .into(),
    };
    let mut w = fillet(Size::Throat(5.0));
    w.sides = [vec![element(1)], vec![element(2)]];
    let part = |c| crate::product::part_id(c, 0);
    let says = |none: &[u64], typed: &[u64]| {
        let weights = Weights {
            none: none.iter().copied().collect(),
            typed: vec![(typed.to_vec(), 3.0)],
        };
        weighs(&w, &Paths::default(), &weights)
    };
    assert!(says(&[], &[part(1)]));
    assert!(!says(&[part(2)], &[]));
    assert!(!says(&[], &[part(1), part(2)]));
}

/// The rib stands 2 mm above the ground: found is nothing, the chosen edge
/// gives a throat of 4.121 for 5.
#[test]
fn a_gap_makes_the_throat_smaller() {
    let [rib, ground] = corner(100.0, 2.0);
    let sides = [rib.towards(DVec3::X), ground.towards(DVec3::Z)];
    let w = fillet(Size::Throat(5.0));
    let nothing = lay(&w, &sides, &[], Now::default());
    assert_eq!(nothing, Err("weld_no_line"));
    let edge = rib.edge(|p| (p.z - 2.0).abs() < 1e-9 && (p.x - 10.0).abs() < 1e-9);
    let now = lay(&w, &sides, &[(0, edge)], Now::default()).unwrap();
    near(now.gap, 2.0);
    assert!((now.throat - 4.121).abs() < 5e-4, "{}", now.throat);
    assert_eq!(now.problem, Some("weld_gap"));
    let Some(WeldForm::Fillet { throat }) = now.form(&w) else {
        panic!("a fillet");
    };
    assert_eq!(throat, now.throat);
}

#[test]
fn a_weld_is_written_and_read() {
    let mut w = fillet(Size::Legs(5.0, 8.0));
    w.pieces = Some(Pieces {
        length: 50.0,
        gap: 40.0,
    });
    w.on_site = true;
    let text = serde_json::to_string(&w).unwrap();
    assert!(!text.contains("density"), "{text}");
    assert_eq!(serde_json::from_str::<Seam>(&text).unwrap(), w);
    let butt = seam(Bead::Butt {
        groove: Groove::U,
        gap: 2.0,
        land: 1.0,
        angle: 0.14,
        radius: 6.0,
        depth: Some(4.0),
    });
    let text = serde_json::to_string(&butt).unwrap();
    assert_eq!(serde_json::from_str::<Seam>(&text).unwrap(), butt);
}

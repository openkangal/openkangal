// SPDX-License-Identifier: AGPL-3.0-or-later
//! Lines of welds on plates and tubes, against what is drawn.

use super::*;
use kangal_kernel::geom::Frame;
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

    /// The side with the faces that look along `out`, at `level` along it.
    fn side(&self, out: DVec3, level: f64) -> SideOf<'_> {
        let faces = self.mesh.tris.iter().filter(|t| {
            let normal = (t.p[1] - t.p[0]).cross(t.p[2] - t.p[0]).normalize();
            normal.dot(out) > 0.999 && (t.p[0].dot(out) - level).abs() < 1e-6
        });
        let mut faces: Vec<usize> = faces.map(|t| t.face as usize).collect();
        faces.sort_unstable();
        faces.dedup();
        assert!(!faces.is_empty(), "a face at {level} along {out}");
        SideOf {
            solid: &self.solid,
            mesh: &self.mesh,
            faces,
        }
    }
}

const FILLET: WeldForm = WeldForm::Fillet { throat: 4.0 };

fn path_of(line: &Line) -> &[DVec3] {
    line.shape.places()
}

/// An upright plate on a ground plate: its two flanks are in reach of the
/// ground plate, its short ends stand flush with it.
fn bracket() -> [Drawn; 2] {
    [
        Drawn::plate([-40.0, 0.0, -12.0], [40.0, 60.0, 0.0]),
        Drawn::plate([-5.0, 0.0, 0.0], [5.0, 60.0, 60.0]),
    ]
}

/// The faces that touch are enough: the flanks are found.
#[test]
fn a_fillet_runs_on_both_flanks_of_a_plate() {
    let [ground, upright] = bracket();
    let sides = [ground.side(DVec3::Z, 0.0), upright.side(-DVec3::Z, 0.0)];
    let lines = welds(FILLET, &sides, &[]).unwrap();
    assert_eq!(lines.len(), 2, "not at the flush ends: {lines:?}");
    let mut at: Vec<f64> = Vec::new();
    for line in &lines {
        let path = path_of(line);
        assert_eq!(path.len(), 2);
        assert!((length(path) - 60.0).abs() < 1e-9);
        at.push(path[0].x);
        assert_eq!(line.ends[0], sides[0].faces);
        let flank = upright.solid.faces[line.ends[1][0]].normal(Default::default());
        assert!((flank.x - path[0].x.signum()).abs() < 1e-9, "{flank}");
    }
    at.sort_by(f64::total_cmp);
    assert_eq!(at, [-5.0, 5.0]);
}

/// With one flank chosen only that side is welded, whichever side is first.
#[test]
fn a_chosen_flank_is_welded_alone() {
    let [ground, upright] = bracket();
    let sides = [upright.side(DVec3::X, 5.0), ground.side(DVec3::Z, 0.0)];
    let lines = welds(FILLET, &sides, &[]).unwrap();
    assert_eq!(lines.len(), 1);
    assert!(path_of(&lines[0]).iter().all(|p| (p.x - 5.0).abs() < 1e-9));
}

/// A plate that stands inside the other one is welded all round, a tube
/// along its circle.
#[test]
fn a_weld_goes_all_round() {
    let ground = Drawn::plate([-40.0, -40.0, -12.0], [40.0, 40.0, 0.0]);
    let block = Drawn::plate([-10.0, -15.0, 0.0], [10.0, 15.0, 30.0]);
    let top = ground.side(DVec3::Z, 0.0);
    let round = |other: &Drawn| {
        let sides = [top.clone(), other.side(-DVec3::Z, 0.0)];
        let lines = welds(FILLET, &sides, &[]).unwrap();
        assert_eq!(lines.len(), 1);
        let path = path_of(&lines[0]).to_vec();
        assert!(path[0].distance(path[path.len() - 1]) < 1e-6, "closed");
        length(&path)
    };
    assert!((round(&block) - 100.0).abs() < 1e-9);
    let frame = Frame::new(DVec3::ZERO, DVec3::Z, DVec3::X).unwrap();
    let post = Drawn::new(make_cylinder(&frame, 12.0, 40.0).unwrap());
    let whole = std::f64::consts::TAU * 12.0;
    assert!((round(&post) / whole - 1.0).abs() < 0.005);
}

/// Two sheets that lap by 30 mm: a row of spots along the longest edge.
#[test]
fn spots_stand_in_a_row_beside_the_edge() {
    let lower = Drawn::plate([0.0, 0.0, 0.0], [80.0, 100.0, 1.5]);
    let upper = Drawn::plate([50.0, 0.0, 1.5], [130.0, 100.0, 2.5]);
    let sides = [lower.side(DVec3::Z, 1.5), upper.side(-DVec3::Z, -1.5)];
    let form = WeldForm::Spots {
        diameter: None,
        pitch: 25.0,
        inset: 10.0,
    };
    let lines = welds(form, &sides, &[]).unwrap();
    let WeldShape::Spots { places, diameter } = &lines[0].shape else {
        panic!("spots");
    };
    // 80 mm between the outer places: 3 gaps of 25, the rest shared.
    let mut along: Vec<f64> = places.iter().map(|p| p.y).collect();
    along.sort_by(f64::total_cmp);
    for (got, want) in along.iter().zip([12.5, 37.5, 62.5, 87.5]) {
        assert!((got - want).abs() < 1e-9, "{along:?}");
    }
    assert_eq!(places.len(), 4);
    let beside = [60.0, 70.0].map(|x| (places[0].x - x).abs() < 1e-9);
    assert!(beside.contains(&true), "{}", places[0]);
    // 5 times the root of the thinner sheet, 1 mm.
    assert!((diameter - 5.0).abs() < 1e-6, "{diameter}");
    let [thin, thick] = sheets(&sides, places[0]).unwrap();
    assert!((thin - 1.0).abs() < 1e-6 && (thick - 1.5).abs() < 1e-6);
}

/// The ends of two plates: along the middle, as thick as the plate.
#[test]
fn a_butt_weld_fills_the_end_of_a_plate() {
    let left = Drawn::plate([0.0, 0.0, 0.0], [60.0, 40.0, 10.0]);
    let right = Drawn::plate([60.0, 0.0, 0.0], [120.0, 40.0, 10.0]);
    let sides = [left.side(DVec3::X, 60.0), right.side(-DVec3::X, -60.0)];
    let line = &welds(WeldForm::Butt { throat: None }, &sides, &[]).unwrap()[0];
    let WeldShape::Butt { path, throat, out } = &line.shape else {
        panic!("a butt weld");
    };
    assert_eq!(*throat, 10.0);
    assert!((length(path) - 40.0).abs() < 1e-9);
    assert!(path
        .iter()
        .all(|p| (p.x - 60.0).abs() < 1e-9 && (p.z - 5.0).abs() < 1e-9));
    assert!(out.iter().all(|o| (o.z.abs() - 1.0).abs() < 1e-9));
}

#[test]
fn sides_without_a_corner_say_so() {
    let left = Drawn::plate([0.0, 0.0, 0.0], [60.0, 40.0, 10.0]);
    let far = Drawn::plate([90.0, 0.0, 0.0], [120.0, 40.0, 10.0]);
    let sides = [left.side(DVec3::Z, 10.0), far.side(DVec3::Z, 10.0)];
    assert!(welds(FILLET, &sides, &[]).is_err());
}

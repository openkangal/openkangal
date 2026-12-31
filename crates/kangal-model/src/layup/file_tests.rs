// SPDX-License-Identifier: AGPL-3.0-or-later
//! What is written of a layup comes back with the same numbers.

use super::build::Laid;
use super::{Layup, LayupFile, NamedStack, TurnRow, ZeroBy};
use crate::body::Body;
use glam::DVec3;
use kangal_composite::Layer;
use kangal_kernel::body::surface_patch;
use kangal_kernel::geom::Plane;
use kangal_kernel::surface::Surface;
use kangal_layup::area::Area;
use kangal_layup::rosette::Rosette;
use kangal_layup::skin::Skin;
use kangal_layup::zones::LaidPly;
use std::sync::Arc;

/// Two plies on a plate of 100 x 60; the second one within a rule.
fn case() -> (Layup, Laid) {
    let plane = Plane {
        origin: DVec3::ZERO,
        x: DVec3::X,
        y: DVec3::Y,
    };
    let sheet = surface_patch(&Surface::Plane(plane), [0.0, 100.0], [0.0, 60.0]).unwrap();
    let skin = Skin::new(&sheet, false).unwrap();
    let mut def = Layup {
        slant: 30.0,
        zero: ZeroBy::Round,
        turns: vec![TurnRow {
            at: [0.1, 1.0 / 3.0, 0.0],
            angle: 0.1 + 0.2,
        }],
        stacks: vec![NamedStack {
            name: "skin".into(),
            laminate: "[45/-45]".into(),
        }],
        ..Layup::default()
    };
    def.write("[0/skin@90]", 0).unwrap();
    def.plies.truncate(2);
    def.plies[1].rule = Some("ball(50,30,0; 20)".into());
    let whole = Area::whole(&skin, 0.01).unwrap();
    let plies: Vec<LaidPly> = (def.plies.iter())
        .map(|p| LaidPly {
            layer: Layer::new(p.material, p.angle),
            area: whole.clone(),
        })
        .collect();
    let laid = Laid {
        sheet: Arc::new(Body::new(sheet, Vec::new())),
        skin,
        rosette: Rosette::Direction(DVec3::X),
        materials: def.materials.clone(),
        names: def.plies.iter().map(|p| p.name.clone()).collect(),
        pieces: plies.iter().map(|p| vec![p.area.clone()]).collect(),
        plies,
        allowance: kangal_layup::Allowance::default(),
        source: None,
        slant: def.slant,
        ends: Vec::new(),
        kept: Vec::new(),
        in_field: Vec::new(),
        seamed: Vec::new(),
    };
    (def, laid)
}

#[test]
fn a_layup_comes_back_from_its_file() {
    let (def, laid) = case();
    let file = LayupFile::of(&def, &laid);
    let read = LayupFile::from_text(&file.to_text()).unwrap();
    assert_eq!(read, file, "every number comes back unchanged");
    assert!(read.plies[0].whole && !read.plies[1].whole);
    assert!(read.plies[0].rings[0].len() >= 4);

    let mut new = Layup::default();
    assert_eq!(read.into_layup(&mut new), Vec::<String>::new());
    assert_eq!(new, def);
}

#[test]
fn a_file_that_does_not_fit_is_refused_with_a_reason() {
    let (def, laid) = case();
    let why = |change: &dyn Fn(&mut LayupFile)| {
        let mut file = LayupFile::of(&def, &laid);
        change(&mut file);
        LayupFile::from_text(&file.to_text()).unwrap_err().0
    };
    assert!(why(&|f| f.plies[0].material = 99).contains("99"));
    assert!(why(&|f| f.plies[1].rule = Some("ball(".into())).contains("Ply.2"));
    assert!(why(&|f| f.materials.clear()).contains("no material"));
    assert!(LayupFile::from_text("{}").is_err());
}

#[test]
fn a_ply_whose_curves_are_unknown_is_named() {
    let (def, laid) = case();
    let mut file = LayupFile::of(&def, &laid);
    file.plies[1].rule = None;
    let mut new = Layup::default();
    assert_eq!(file.into_layup(&mut new), ["Ply.2"]);
}

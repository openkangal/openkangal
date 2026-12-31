// SPDX-License-Identifier: AGPL-3.0-or-later
//! The ribbon of an analysis in a narrow and in a wide window: the groups
//! every study uses keep their buttons, whatever kinds of study there are.

use super::study_map_tests::{empty_analysis, study_on_all};
use super::tests::harness_sized;
use super::App;
use crate::files::MemoryFiles;
use eframe::egui;
use egui_kittest::kittest::Queryable;
use egui_kittest::Harness;
use kangal_core::analysis::{Filled, StudyKind, WAVE_PORTS};
use kangal_core::i18n::tr;
use kangal_core::workbench::{Item, Toolbar};

type H = Harness<'static, App>;

fn has(h: &H, label: &str) -> bool {
    h.query_all_by_label(label).next().is_some()
}

/// How many of the large buttons of `group` are in sight, and how many it
/// has.
fn large(h: &H, group: &Toolbar) -> (usize, usize) {
    let s = &h.state().session;
    let pinned = s.ribbon_pinned(group);
    let name = |i: &Item| match i {
        Item::Single(id) => *id,
        Item::Family(f) => s.ribbon.current(f),
    };
    let in_sight = pinned.iter().filter(|i| has(h, tr(s.lang, name(i))));
    (in_sight.count(), pinned.len())
}

/// Every group the open study works with has at least two of its large
/// buttons at 1280 and all of them at 1920; the others have not even a name.
fn check(kind: Option<StudyKind>, own: Option<&str>) {
    for width in [1280.0, 1920.0] {
        let mut h = harness_sized(MemoryFiles::default(), egui::vec2(width, 900.0));
        empty_analysis(&mut h);
        if let Some(kind) = kind {
            let id = study_on_all(&mut h, kind);
            assert!(h.state_mut().session.choose_study(id));
        }
        h.run_steps(5);
        let s = &h.state().session;
        let (aside, shown): (Vec<_>, Vec<_>) =
            (s.ribbon_layout().into_iter()).partition(|g| s.ribbon_sets_aside(g));
        assert!(aside.len() > 20, "{width}: {} set aside", aside.len());
        assert!(own.is_none_or(|own| shown.iter().any(|g| g.name == own)));
        for g in &shown {
            let (there, all) = large(&h, g);
            let wanted = if width > 1500.0 { all } else { all.min(2) };
            assert!(there >= wanted, "{width}: {} has {there} of {all}", g.name);
        }
        for name in ["Conductors", "Circuit board", "Blocks"] {
            assert!(!has(&h, name), "{width}: {name}");
        }
    }
}

#[test]
fn a_static_study_has_the_common_groups_with_their_buttons() {
    check(Some(StudyKind::Static), None);
}

#[test]
fn a_study_of_waves_has_its_ports_beside_them() {
    let waves = StudyKind::Form(Filled::usual(&WAVE_PORTS));
    check(Some(waves), Some("tb_ana_wave_ports"));
}

#[test]
fn without_a_study_the_common_groups_have_their_buttons() {
    check(None, None);
}

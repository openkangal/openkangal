// SPDX-License-Identifier: AGPL-3.0-or-later
use super::*;
use crate::analysis::forms::Filled;
use crate::analysis::{Load, OverTime, StudyKind, BLOWING};

fn takes(kind: StudyKind, load: &Load) -> bool {
    kind.about().loads.is_some_and(|takes| takes(load))
}

#[test]
fn heat_takes_them_and_nothing_else_does() {
    let heat = [
        StudyKind::HeatSteady,
        StudyKind::HeatOverTime(OverTime::USUAL),
    ];
    let films = [
        &TURNING_SURFACE,
        &COOLED_WALL,
        &BLOWN_SURFACE,
        &BOILING_WALL,
        &FILM_BY_TEMPERATURE,
        &CHANNEL_STREAM,
        &COOLING_ITEM,
    ];
    let others = [
        &REGULATED_HEAT,
        &WALL_LAYERS,
        &RUBBING_FACES,
        &PART_BY_RESISTANCES,
        &SEEBECK_VALUES,
    ];
    for (form, holds) in (films.iter().map(|f| (f, true))).chain(others.iter().map(|f| (f, false)))
    {
        let load = Load::Form(Filled::usual(form));
        assert!(load.is_heat_wall());
        assert_eq!(load.sets_temperature(), holds, "{}", form.id);
        for kind in StudyKind::all_new() {
            let of_heat = heat.iter().any(|h| h.about().base == kind.about().base);
            assert_eq!(takes(kind, &load), of_heat, "{}", kind.about().base);
        }
    }
    let blowing = Load::Form(Filled::usual(&BLOWING));
    assert!(!blowing.is_heat_wall());
    assert!(heat.iter().all(|kind| !takes(*kind, &blowing)));
}

#[test]
fn each_way_to_turn_has_its_schedule() {
    let usual = Filled::usual(&TURNING_SURFACE);
    let table = |set: &[(&str, f64)]| {
        let all = set.iter().fold(usual, |f, (id, v)| f.with(id, *v).unwrap());
        Load::Form(all).rows_form()
    };
    assert!(table(&[]).is_none());
    let columns = |set: &[(&str, f64)]| table(set).unwrap().columns;
    assert_eq!(columns(&[("over_time", 1.0)]), 4);
    assert_eq!(columns(&[("over_time", 1.0), ("fluid", 1.0)]), 3);
    let bore = table(&[("over_time", 1.0), ("shape", 4.0)]).unwrap();
    assert!(bore.takes(&[vec![0.0, 0.1, 300.0, 0.1]]));
    // Nothing flows backwards, and no fluid is at 0 K.
    assert!(!bore.takes(&[vec![0.0, -0.1, 300.0, 0.1]]));
    assert!(!bore.takes(&[vec![0.0, 0.1, 0.0, 0.1]]));
}

/// Two rows at one time are a jump; time does not run back.
#[test]
fn a_schedule_rises() {
    let on = Filled::usual(&COOLED_WALL).with("over_time", 1.0).unwrap();
    let load = Load::Form(on);
    let row = |t: f64| vec![t, 500.0, 1500.0, 700.0, 2.0];
    assert!(load.takes_rows(&[row(0.0), row(5.0), row(5.0)]));
    assert!(!load.takes_rows(&[row(5.0), row(0.0)]));
}

#[test]
fn each_new_table_takes_what_it_can_mean() {
    let table = |form, set: &[(&str, f64)]| {
        let usual = Filled::usual(form);
        let all = set.iter().fold(usual, |f, (id, v)| f.with(id, *v).unwrap());
        Load::Form(all)
    };
    let layers = table(&WALL_LAYERS, &[]);
    // The first may be thicker than the second.
    assert!(layers.takes_rows(&[vec![10.0, 0.04, 30.0, 1400.0], vec![1.0, 50.0, 0.0, 0.0]]));
    assert!(!layers.takes_rows(&[vec![0.0, 0.04, 30.0, 1400.0]]));
    let film = table(&FILM_BY_TEMPERATURE, &[]);
    assert!(film.takes_rows(&[vec![300.0, 0.0], vec![400.0, 50.0]]));
    assert!(!film.takes_rows(&[vec![400.0, 50.0], vec![300.0, 0.0]]));
    let switch = table(&REGULATED_HEAT, &[]);
    assert!(switch.rows_form().is_none());
    let by_table = table(&REGULATED_HEAT, &[("way", 2.0)]);
    assert!(by_table.takes_rows(&[vec![353.0, 1.0], vec![373.0, 0.0]]));
    assert!(!by_table.takes_rows(&[vec![353.0, -1.0]]));
    let fan = table(&COOLING_ITEM, &[("kind", 1.0), ("blown_by", 1.0)]);
    assert!(fan.takes_rows(&[vec![0.0, 40.0], vec![12.0, 0.0]]));
    assert!(!fan.takes_rows(&[vec![0.0, 40.0]]));
    assert!(!fan.takes_rows(&[vec![12.0, 0.0], vec![0.0, 40.0]]));
    assert!(table(&COOLING_ITEM, &[("kind", 1.0)]).rows_form().is_none());
    let rubs = table(&RUBBING_FACES, &[("over_time", 1.0)]);
    assert!(rubs.takes_rows(&[vec![0.0, 2.0, 10.0], vec![4.0, 2.0, 0.0]]));
}

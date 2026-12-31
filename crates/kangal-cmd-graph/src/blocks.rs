// SPDX-License-Identifier: AGPL-3.0-or-later
//! The blocks that ask for a number of a design. Study Result: a number of a
//! study, read from what its kind gives (`analysis::Gives`), so that kinds
//! made later need nothing here. Part Value: a parameter of the design that
//! follows from others, such as what it costs.

use crate::analysis::{Load, Restraint, Shown, Study, VON_MISES_AWAY};
use crate::design_loop::{NUMBER, OF, RESULT, STUDY, VALUE};
use crate::graph_source::Sources;
use crate::units::Quantity as Q;
use kangal_artisan::node::{Access, Group, NodeDef, OptionSpec, PortSpec};
use kangal_artisan::{Node, Value, ValueType};
use kangal_loop::{give_found, Blocks, Role};

/// The number a new block asks for.
pub(crate) const USUAL: &str = "max_von_mises";
/// Numbers every study of a solid has beside those of its kind.
pub(crate) const SAFETY: &str = "safety_factor";
pub(crate) const MASS: &str = "mass";
/// Numbers that add up over the whole part. Of a part cut by symmetry they are those of
/// the piece that is drawn; a stress or a temperature is the same in the whole.
const SUMS: [&str; 7] = [
    MASS,
    "reaction",
    "energy",
    "blow_force",
    "forces",
    "heat_in",
    "heat_flows",
];
/// The safety factor by the largest stress away from false peaks.
pub(crate) const SAFETY_AWAY: &str = "safety_factor_away";

pub(crate) fn add(blocks: &mut Blocks) {
    blocks.add(study_result(), Role::Ask);
    let (catalogue, shape) = crate::item::block::for_design();
    blocks.add_shaped(catalogue, shape, Role::Choice);
    blocks.add(part_value(), Role::Ask);
    crate::chain::add(blocks);
}

fn part_value() -> NodeDef {
    NodeDef {
        id: VALUE,
        title: "Part Value",
        summary: "What a cost or a formula of the part gives for the design of the round",
        group: Group::Input,
        inputs: Vec::new(),
        outputs: vec![PortSpec::new(
            "value",
            ValueType::Number,
            Access::List,
            "The value",
        )],
        options: vec![OptionSpec {
            name: OF,
            default: Value::Text(String::new()),
            summary: "The parameter of a part or product",
        }],
        run: give_found,
    }
}

fn study_result() -> NodeDef {
    let option = |name, default: &str, summary| OptionSpec {
        name,
        default: Value::Text(default.into()),
        summary,
    };
    NodeDef {
        id: RESULT,
        title: "Study Result",
        summary: "A number of a study, computed for the design of the round",
        group: Group::Input,
        inputs: Vec::new(),
        outputs: vec![PortSpec::new(
            "value",
            ValueType::Number,
            Access::List,
            "The number, or one for each mode or part",
        )],
        options: vec![
            option(STUDY, "", "The study of an analysis"),
            option(NUMBER, USUAL, "Which number of it"),
        ],
        run: give_found,
    }
}

/// A number a study gives, for lists to choose from.
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Offered {
    pub id: &'static str,
    /// The text key of its name.
    pub name: &'static str,
    pub quantity: Q,
}

/// What a block can ask of `study`.
pub fn offered(study: &Study) -> Vec<Offered> {
    let gives = study.kind.about().gives;
    let mut out: Vec<Offered> = (gives.numbers.iter())
        .map(|g| Offered {
            id: g.id,
            name: g.name,
            quantity: g.quantity,
        })
        .collect();
    let more = [
        (
            SAFETY,
            "ana_safety",
            Q::Real,
            gives.fields.contains(&Shown::VonMises),
        ),
        (MASS, "ana_mass", Q::Mass, true),
        (
            VON_MISES_AWAY,
            "ana_max_von_mises_away",
            Q::Pressure,
            study.kind.has_peaks(),
        ),
        (
            SAFETY_AWAY,
            "ana_safety_away",
            Q::Real,
            study.kind.has_peaks(),
        ),
    ];
    for (id, name, quantity, _) in more.into_iter().filter(|m| m.3) {
        if out.iter().all(|o| o.id != id) {
            out.push(Offered { id, name, quantity });
        }
    }
    out
}

/// Does `n` give a sum over a part whose study holds it by planes it may have been cut
/// along? Then the whole part weighs more, carries more and takes more heat.
pub(crate) fn is_sum_as_drawn(n: &Node, sources: &Sources) -> bool {
    let option = |name: &str| n.options.get(name).map(Value::to_string);
    let number = option(NUMBER).unwrap_or_default();
    if n.ty != RESULT {
        return false;
    }
    let of = option(STUDY).unwrap_or_default();
    let study = sources.study(&of);
    study.is_some_and(|(_, study)| is_of_a_piece(study, &number))
}

fn is_of_a_piece(study: &Study, number: &str) -> bool {
    let mut held = study.restraints.iter();
    let mut loads = study.loads.iter();
    let cut = held.any(|r| r.what == Restraint::SurfaceSlider)
        || loads.any(|l| l.what == Load::HeatSymmetry);
    cut && SUMS.contains(&number)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::analysis::{Analysis, Item};

    #[test]
    fn the_stress_away_from_false_peaks_is_offered_where_it_is_looked_for() {
        let a = Analysis::with_static_case();
        let all = offered(&a.studies[0]);
        let has = |id: &str| all.iter().filter(|o| o.id == id).count();
        for id in [USUAL, VON_MISES_AWAY, SAFETY, SAFETY_AWAY] {
            assert_eq!(has(id), 1, "{id}");
        }
    }

    #[test]
    fn heat_of_a_part_cut_by_symmetry_is_that_of_the_piece() {
        let mut study = Analysis::with_static_case().studies[0].clone();
        assert!(!is_of_a_piece(&study, "heat_in"));
        study.loads.push(Item {
            id: 9001,
            name: "Symmetry Plane.1".into(),
            supports: Vec::new(),
            groups: Vec::new(),
            what: Load::HeatSymmetry,
            over_time: Vec::new(),
            rows: Vec::new(),
            varies: None,
        });
        for id in SUMS {
            assert!(is_of_a_piece(&study, id), "{id}");
        }
        assert!(!is_of_a_piece(&study, "hottest"));
    }
}

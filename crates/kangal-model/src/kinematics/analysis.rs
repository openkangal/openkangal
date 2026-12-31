// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a mechanism has and what it still lacks before it can be simulated
//! (docs/design/kinematics.md "Mechanism Analysis").

use super::machine::Machine;
use super::Mechanism;
use crate::asm_flexible::AsBuilt;
use crate::product::{ComponentId, Product};

/// One thing that keeps a mechanism from being simulated.
#[derive(Clone, Debug, PartialEq)]
pub struct Lack {
    /// The i18n key of the reason.
    pub key: &'static str,
    /// What it is about: a part, a joint or a number.
    pub about: Option<String>,
}

/// The state of a mechanism.
#[derive(Clone, Debug, PartialEq)]
pub struct Analysis {
    /// The degrees of freedom without and with its commands.
    pub free: usize,
    pub left: usize,
    pub lacks: Vec<Lack>,
}

impl Analysis {
    /// It has a fixed part, its joints work and its commands decide where
    /// every part is.
    pub fn can_simulate(&self) -> bool {
        self.lacks.is_empty()
    }
}

/// The name of component `c`, or of the one inside a flexible instance.
pub fn part_name(p: &Product, built: &AsBuilt, c: ComponentId) -> String {
    let name = |p: &Product, c| p.component(c).map(|k| k.instance.clone());
    match crate::asm_flexible::inner_of(c) {
        Some((holder, child)) => {
            let inside = built.inner.get(&holder).and_then(|d| name(d, child));
            let holder = name(p, holder).unwrap_or_default();
            format!("{holder}/{}", inside.unwrap_or_default())
        }
        None => name(p, c).unwrap_or_default(),
    }
}

/// The parts no chain of joints ties to the fixed part.
fn loose(m: &Mechanism, fixed: ComponentId) -> Vec<ComponentId> {
    let mut tied = vec![fixed];
    let mut at = 0;
    while at < tied.len() {
        let here = tied[at];
        for j in m.joints.iter().filter(|j| j.parts.contains(&here)) {
            for &c in &j.parts {
                if !tied.contains(&c) {
                    tied.push(c);
                }
            }
        }
        at += 1;
    }
    let mut out = m.parts();
    out.retain(|c| !tied.contains(c));
    out
}

/// What mechanism `m` is like as `machine` has it.
pub fn analyse(p: &Product, built: &AsBuilt, m: &Mechanism, machine: &Machine) -> Analysis {
    let mut lacks = Vec::new();
    let mut lack = |key, about: Option<String>| lacks.push(Lack { key, about });
    if m.joints.is_empty() {
        lack("kin_lack_joints", None);
    }
    match m.fixed {
        None => lack("kin_lack_fixed", None),
        Some(f) => {
            for c in loose(m, f) {
                lack("kin_lack_tied", Some(part_name(p, built, c)));
            }
        }
    }
    for (id, _) in &machine.broken {
        let name = m.joint(*id).map_or_else(String::new, |j| j.name.clone());
        lack("kin_lack_joint", Some(name));
    }
    if !machine.assembled {
        lack("kin_lack_assembled", None);
    }
    if machine.left > 0 {
        lack("kin_lack_command", Some(machine.left.to_string()));
    }
    // Each command must take one freedom away.
    let taken = machine.free - machine.left;
    if taken < machine.commands.len() {
        let over = machine.commands.len() - taken;
        lack("kin_lack_over", Some(over.to_string()));
    } else if machine.commands.is_empty() && machine.free == 0 && !m.joints.is_empty() {
        lack("kin_lack_locked", None);
    }
    Analysis {
        free: machine.free,
        left: machine.left,
        lacks,
    }
}

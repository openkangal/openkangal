// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the maker of a cluster can choose from for its outside: the free
//! ports and the settings of the blocks inside, each with a name to start
//! from.

use super::{ports, Definition, Inner, Outlet, Setting, MAX_NAME};
use crate::artisan::registry;
use crate::artisan_blocks::is_inner_option;
use kangal_artisan::node::Group;
use kangal_artisan::{Node, PortRef};

/// What is not shown outside yet.
#[derive(Clone, Debug, Default, PartialEq)]
pub struct Offered {
    pub inputs: Vec<Outlet>,
    pub outputs: Vec<Outlet>,
    pub settings: Vec<Setting>,
}

/// `wish`, or with the first free number behind it.
fn free<'a>(wish: &str, taken: impl Iterator<Item = &'a String>) -> String {
    let taken: Vec<&String> = taken.collect();
    let wish: String = wish.chars().take(MAX_NAME - 6).collect();
    let numbered = (2..).map(|k| format!("{wish} {k}"));
    let mut all = std::iter::once(wish.clone()).chain(numbered);
    all.find(|n| !taken.contains(&n))
        .expect("numbers do not end")
}

impl Definition {
    /// What the block `n` is called inside.
    pub fn title(&self, n: &Node) -> String {
        let own = self.blocks.names.get(&n.id).cloned();
        own.unwrap_or_else(|| {
            let def = registry().get(&n.ty);
            def.map_or_else(|| n.ty.clone(), |d| d.title.to_owned())
        })
    }

    /// The name a port or setting `what` of the block `n` gets outside: a
    /// block a person named says enough of its only one.
    fn wish(&self, n: &Node, what: &str, is_only: bool) -> String {
        let has_name = self.blocks.names.contains_key(&n.id);
        match has_name && is_only {
            true => self.title(n),
            false => format!("{} {what}", self.title(n)),
        }
    }

    pub fn offered(&self) -> Offered {
        let mut out = Offered::default();
        for n in &self.blocks.nodes {
            let Some(def) = registry().of(n) else {
                continue;
            };
            for p in &def.inputs {
                let port = PortRef::new(n.id, p.name);
                let is_wired = self.blocks.wires.iter().any(|w| w.to == port);
                if is_wired || self.inputs.iter().any(|o| o.port == port) {
                    continue;
                }
                let wish = self.wish(n, p.name, def.inputs.len() == 1);
                let name = free(&wish, self.inputs.iter().map(|o| &o.name));
                out.inputs.push(Outlet { name, port });
            }
            for p in &def.outputs {
                let port = PortRef::new(n.id, p.name);
                if self.outputs.iter().any(|o| o.port == port) {
                    continue;
                }
                let wish = self.wish(n, p.name, def.outputs.len() == 1);
                let name = free(&wish, self.outputs.iter().map(|o| &o.name));
                out.outputs.push(Outlet { name, port });
            }
            let options = def.options.iter().filter(|o| !is_inner_option(o.name));
            let options = options.map(|o| (o.name, Inner::Option(o.name.to_owned())));
            // The value of a slider, a switch, a number.
            let is_source = def.group == Group::Input && !def.inputs.is_empty();
            let values = def.inputs.iter().filter(|_| is_source);
            let values = values.map(|p| (p.name, Inner::Input(p.name.to_owned())));
            for (what, of) in values.chain(options) {
                let is_value = matches!(of, Inner::Input(_));
                let wish = self.wish(n, what, is_value);
                let name = free(&wish, self.settings.iter().map(|s| &s.name));
                let new = Setting {
                    name,
                    node: n.id,
                    of,
                };
                let same = |s: &Setting| (s.node, &s.of) == (new.node, &new.of);
                if !self.settings.iter().any(same) && ports::setting(self, &new).is_some() {
                    out.settings.push(new);
                }
            }
        }
        out
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the server keeps of each client: the tool sets it has turned on and
//! whether it was told of the map. One client's choice changes nothing for
//! another (docs/design/ability-map.md).

/// So many are remembered, as many as there are sessions over HTTP; the one
/// that came first goes first, and begins again as a new one would.
const MOST: usize = 256;

#[derive(Clone, Debug, Default)]
pub struct Client {
    /// The keys of the sets that are on beside the first one.
    pub sets: Vec<&'static str>,
    /// It has asked for the map, or was told where it is.
    pub knows_map: bool,
}

/// The clients by their session; without one they share the empty name.
#[derive(Debug, Default)]
pub struct Clients {
    all: Vec<(String, Client)>,
    /// Whose call is handled now.
    current: String,
    /// The sets a client begins with (`--tools`).
    start: Vec<&'static str>,
}

impl Clients {
    pub fn begin_with(&mut self, sets: Vec<&'static str>) {
        self.start = sets;
    }

    /// The sets a client begins with.
    pub fn start(&self) -> &[&'static str] {
        &self.start
    }

    /// The sets of the clients there are.
    pub fn sets(&self) -> Vec<(String, Vec<&'static str>)> {
        let of = |c: &(String, Client)| (c.0.clone(), c.1.sets.clone());
        self.all.iter().map(of).collect()
    }

    /// The calls from now on are those of `client`.
    pub fn switch(&mut self, client: &str) {
        if self.current != client {
            self.current = client.to_owned();
        }
    }

    /// The session of the client whose call is handled.
    pub fn name(&self) -> &str {
        &self.current
    }

    /// The client whose call is handled.
    pub fn current(&mut self) -> &mut Client {
        let at = self.all.iter().position(|c| c.0 == self.current);
        let at = at.unwrap_or_else(|| {
            if self.all.len() >= MOST {
                self.all.remove(0);
            }
            let sets = self.start.clone();
            let new = Client {
                sets,
                knows_map: false,
            };
            self.all.push((self.current.clone(), new));
            self.all.len() - 1
        });
        &mut self.all[at].1
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn what_one_client_turns_on_is_its_own() {
        let mut c = Clients::default();
        c.begin_with(vec!["vault"]);
        c.switch("a");
        c.current().sets.push("sketch");
        c.switch("b");
        assert_eq!(c.current().sets, ["vault"]);
        c.switch("a");
        assert_eq!(c.current().sets, ["vault", "sketch"]);
        for i in 0..MOST + 5 {
            c.switch(&i.to_string());
            c.current();
        }
        assert_eq!(c.all.len(), MOST);
    }
}

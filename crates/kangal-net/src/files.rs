// SPDX-License-Identifier: AGPL-3.0-or-later
//! Files of the project over the network: the package of a newer version
//! (docs/design/site.md, "The update"). One address is asked once; where it
//! sends on to is told and not followed.

use crate::http::{agent, Patience};
use crate::{may_ask, NOT_ENCRYPTED};
use kangal_update::fetch::{Answer, Net};
use std::time::Duration;

/// A package of a hundred megabytes on a slow line; the person can stop it.
const LONGEST: Duration = Duration::from_secs(2 * 3600);

pub struct Files {
    agent: ureq::Agent,
    /// For the head `User-Agent`: the program and its version.
    name: String,
}

impl Files {
    pub fn new(name: String) -> Files {
        let patience = Patience {
            all: LONGEST,
            ..Patience::default()
        };
        Files {
            agent: agent(patience, LONGEST),
            name,
        }
    }
}

impl Net for Files {
    fn ask(&self, url: &str) -> Option<Answer> {
        if !may_ask(url) {
            log::warn!(target: "kangal_net", "a file was not asked for: {NOT_ENCRYPTED}");
            return None;
        }
        let asked = self.agent.get(url).header("User-Agent", &self.name).call();
        let answer = asked.map_err(|why| {
            log::info!(target: "kangal_net", "a file was not reached: {why}");
        });
        let answer = answer.ok()?;
        let location = answer.headers().get("Location");
        Some(Answer {
            status: answer.status().as_u16(),
            location: location.and_then(|l| l.to_str().ok()).map(str::to_owned),
            body: Box::new(answer.into_body().into_reader()),
        })
    }
}

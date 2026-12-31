// SPDX-License-Identifier: AGPL-3.0-or-later
//! What the owner does for a release: signs the list
//! (`examples/sign_update.rs`). It needs the private key, which no program and no
//! folder of the project holds.

use crate::key;
use crate::list::List;
use ring::rand::SystemRandom;
use ring::signature::{Ed25519KeyPair, KeyPair};

pub struct Signer {
    pair: Ed25519KeyPair,
    document: Vec<u8>,
}

impl Signer {
    /// A new pair of keys.
    pub fn new() -> Option<Signer> {
        let made = Ed25519KeyPair::generate_pkcs8(&SystemRandom::new()).ok()?;
        Signer::read(made.as_ref())
    }

    /// The pair [`Signer::private`] wrote.
    pub fn read(document: &[u8]) -> Option<Signer> {
        let pair = Ed25519KeyPair::from_pkcs8(document).ok()?;
        Some(Signer {
            pair,
            document: document.to_vec(),
        })
    }

    /// The private key as a file holds it (PKCS #8).
    pub fn private(&self) -> &[u8] {
        &self.document
    }

    pub fn public(&self) -> [u8; 32] {
        let mut out = [0; 32];
        out.copy_from_slice(self.pair.public_key().as_ref());
        out
    }

    /// What the site is to give for `list`.
    pub fn answer(&self, list: &List) -> String {
        self.answer_of(&list.text())
    }

    pub(crate) fn answer_of(&self, text: &str) -> String {
        let signature = key::text(self.pair.sign(text.as_bytes()).as_ref());
        serde_json::json!({"list": text, "signature": signature}).to_string()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_kept_key_is_the_same_key() {
        let own = Signer::new().unwrap();
        let again = Signer::read(own.private()).unwrap();
        assert_eq!(own.public(), again.public());
        assert_ne!(own.public(), Signer::new().unwrap().public());
        assert!(Signer::read(b"no key").is_none());
    }
}

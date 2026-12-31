// SPDX-License-Identifier: AGPL-3.0-or-later
//! What a program keeps of itself and of its friends, in the folder of its
//! user.

use std::path::{Path, PathBuf};
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

use crate::{Friend, Friends, Hash, Identity, RemoteError};

struct Inner {
    folder: PathBuf,
    /// Made when it is first needed.
    identity: Mutex<Option<Identity>>,
    friends: Mutex<Friends>,
}

/// Shared by the window and by who computes.
#[derive(Clone)]
pub struct Home(Arc<Inner>);

fn whole<T>(lock: &Mutex<T>) -> MutexGuard<'_, T> {
    // Plain data: whole also after a panic of its holder.
    lock.lock().unwrap_or_else(PoisonError::into_inner)
}

impl Home {
    /// Reads the friends in `folder`; makes nothing there.
    pub fn at(folder: &Path) -> Home {
        Home(Arc::new(Inner {
            folder: folder.to_owned(),
            identity: Mutex::new(None),
            friends: Mutex::new(Friends::read(folder)),
        }))
    }

    /// The key of this program; the first time it is made.
    pub fn identity(&self) -> Result<Identity, RemoteError> {
        let mut own = whole(&self.0.identity);
        if let Some(own) = &*own {
            return Ok(own.clone());
        }
        let kept = Identity::kept(&self.0.folder)?;
        *own = Some(kept.clone());
        Ok(kept)
    }

    pub fn friends(&self) -> Vec<Friend> {
        whole(&self.0.friends).0.clone()
    }

    pub fn friend(&self, name: &str) -> Option<Friend> {
        whole(&self.0.friends).named(name).cloned()
    }

    pub(crate) fn friend_with(&self, key: &Hash) -> Option<Friend> {
        whole(&self.0.friends).of_key(key).cloned()
    }

    /// Changes the list there is in the folder: another program of this user
    /// may have changed it too.
    fn change(&self, f: impl FnOnce(&mut Friends)) -> Result<(), RemoteError> {
        let mut own = whole(&self.0.friends);
        let mut new = Friends::read(&self.0.folder);
        f(&mut new);
        new.write(&self.0.folder)?;
        *own = new;
        Ok(())
    }

    pub(crate) fn note(
        &self,
        key: &Hash,
        name: &str,
        address: Option<&str>,
        may_send: bool,
    ) -> Result<(), RemoteError> {
        self.change(|all| all.note(key, name, address, may_send))
    }

    pub(crate) fn computes_with(&self, key: &Hash, processor: &str) -> Result<(), RemoteError> {
        self.change(|all| all.computes_with(key, processor))
    }

    /// Ends a friendship on this side: it can send nothing any more, and gets
    /// nothing.
    pub fn forget(&self, name: &str) -> Result<(), RemoteError> {
        self.change(|all| all.forget(name))
    }
}

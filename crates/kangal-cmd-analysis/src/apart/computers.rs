// SPDX-License-Identifier: AGPL-3.0-or-later
//! The other computers of this program (docs/design/other-computers.md): the
//! friends that compute for it, and whether it computes for others. It does
//! neither before the program said where its key is kept ([`keep_in`]) and a
//! person asked for it.

use super::{launch, StudyJob};
use crate::options::computing::{MEMORY, PLACE, THREADS};
use crate::options::{Options, RowValue};
use kangal_remote::{
    says_source, Code, Friend, Home, Host, Limits, Pairing, Shown, There, LIMITS_ARGUMENT, PORT,
};
use kangal_simjob::{Job as _, Launch};
use std::path::Path;
use std::sync::{Arc, Mutex, MutexGuard, PoisonError};

/// What this computer computes for others. A worker can do more: it runs
/// packed models, which are foreign code in a file the job names.
const FOR_OTHERS: &[&str] = &[StudyJob::NAME];

/// What the window asks for before it begins.
#[derive(Clone, Debug, PartialEq, Eq)]
pub(crate) struct Offer {
    /// How others see this computer.
    pub name: String,
    pub port: u16,
    pub limits: Limits,
}

struct Own {
    home: Home,
    offer: Offer,
    host: Option<Host>,
}

static OWN: Mutex<Option<Own>> = Mutex::new(None);

fn own() -> MutexGuard<'static, Option<Own>> {
    OWN.lock().unwrap_or_else(PoisonError::into_inner)
}

/// The name the system gives this computer.
fn system_name() -> String {
    let named = ["COMPUTERNAME", "HOSTNAME"].map(|v| std::env::var(v).ok());
    let named = named.into_iter().flatten().find(|n| !n.trim().is_empty());
    named.unwrap_or_else(|| "Computer".into())
}

/// The key and the list of friends are in `folder`, the program is built from
/// the source of this hash. Opens nothing and makes nothing.
pub fn keep_in(folder: &Path, source: &str) {
    says_source(source);
    // Beside the window: what a program ended by force left of its rooms.
    let left = std::thread::Builder::new().name("left rooms".into());
    let _ = left.spawn(|| kangal_simjob::Program::this().clean());
    *own() = Some(Own {
        home: Home::at(folder),
        offer: Offer {
            name: system_name(),
            port: PORT,
            limits: Limits {
                at_once: 1,
                // Half of what there is: somebody works here.
                threads: (crate::options::computing::threads() / 2).max(1),
                memory: usual_memory(),
                hours: 24,
            },
        },
        host: None,
    });
}

fn usual_memory() -> usize {
    (Options::default().whole(&MEMORY).max(2) / 2) as usize
}

/// Has the program such a list at all?
pub(crate) fn is_there() -> bool {
    own().is_some()
}

pub(crate) fn friends() -> Vec<Friend> {
    own().as_ref().map_or_else(Vec::new, |o| o.home.friends())
}

/// The names of those that compute for us.
pub(crate) fn names() -> Vec<String> {
    let all = friends().into_iter().filter(|f| f.address.is_some());
    all.map(|f| f.name).collect()
}

/// How a study called `label` is computed on `friend`; `None`: it is no
/// friend any more. Its answer may have `memory` GB.
pub(crate) fn launch_on(friend: &str, label: &str, memory: usize) -> Option<Launch> {
    let own = own();
    let own = own.as_ref()?;
    let there = There::new(
        &own.home,
        friend,
        &own.offer.name,
        label,
        (memory as u64) << 30,
    )?;
    Some(Launch::Elsewhere(Arc::new(there)))
}

/// Begins to make the computer at `address` a friend by the code it shows.
pub(crate) fn befriend(address: &str, code: &str) -> Result<Pairing, String> {
    let code = Code::read(code).ok_or("The code has 32 signs, as the other computer shows it")?;
    let own = own();
    let own = own.as_ref().ok_or("There is no place to keep friends in")?;
    Ok(Pairing::begin(&own.home, &own.offer.name, address, code))
}

pub(crate) fn forget(friend: &str) -> Result<(), String> {
    let home = own().as_ref().map(|o| o.home.clone());
    home.map_or(Ok(()), |h| h.forget(friend).map_err(|e| e.to_string()))
}

/// What is asked for, or what it computes with now.
pub(crate) fn offer() -> Option<Offer> {
    own().as_ref().map(|o| o.offer.clone())
}

pub(crate) fn change_offer(f: impl FnOnce(&mut Offer)) {
    if let Some(own) = own().as_mut().filter(|o| o.host.is_none()) {
        f(&mut own.offer);
    }
}

/// Computes for others from now on, each study in a closed room, until [`close`] or the end of the
/// program.
pub(crate) fn open() -> Result<(), String> {
    let program = match launch() {
        Some(Launch::Process(program)) => program,
        _ => return Err("This program cannot start another one that computes".into()),
    };
    let mut own = own();
    let own = own.as_mut().ok_or("There is no place to keep friends in")?;
    if own.host.is_none() {
        let o = &own.offer;
        let host = Host::open(&own.home, &o.name, o.port, o.limits, program, FOR_OTHERS);
        own.host = Some(host.map_err(|e| e.to_string())?);
    }
    Ok(())
}

pub fn close() {
    // Dropped without the lock: it waits for its threads.
    let host = own().as_mut().and_then(|o| o.host.take());
    drop(host);
}

/// The friends whose computations run or wait here.
pub fn computed_for() -> Vec<String> {
    let work = hosting(Host::work).unwrap_or_default().into_iter();
    let going = work.filter(|(_, _, _, is_over)| !is_over);
    let names: std::collections::BTreeSet<String> = going.map(|(of, ..)| of).collect();
    names.into_iter().collect()
}

/// What `f` says of the open door; `None`: it is shut.
pub(crate) fn hosting<T>(f: impl FnOnce(&Host) -> T) -> Option<T> {
    own().as_ref().and_then(|o| o.host.as_ref()).map(f)
}

pub(crate) fn show_code() -> Result<(), String> {
    match hosting(Host::show_code) {
        Some(shown) => shown.map(|_| ()).map_err(|e| e.to_string()),
        None => Err("Let it compute for others first".into()),
    }
}

pub(crate) fn code() -> Option<Shown> {
    hosting(Host::code).flatten()
}

/// Is this a worker that computes for another computer? What it is given then
/// may not name any file of this one.
pub fn is_for_others() -> bool {
    std::env::args().any(|a| a == LIMITS_ARGUMENT)
}

/// In a worker that computes for another computer: threads, memory and the
/// place of the solver are those this one allows, not what the job brings.
pub(super) fn limit(options: &mut Options) {
    let mut args = std::env::args()
        .skip_while(|a| a != LIMITS_ARGUMENT)
        .skip(1);
    if let Some(own) = args.next() {
        allow(options, &own);
    }
}

fn allow(options: &mut Options, own: &str) {
    let numbers: Vec<i64> = own.split(',').filter_map(|n| n.parse().ok()).collect();
    if let [threads, memory] = numbers[..] {
        let _ = options.set(&THREADS, &RowValue::Whole(threads));
        let _ = options.set(&MEMORY, &RowValue::Whole(memory.max(1)));
        // Never the card: its driver is no part of the closed room.
        let _ = options.set(&PLACE, &RowValue::Choice(1));
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn the_limits_of_this_computer_count() {
        let mut o = Options::default();
        o.set(&THREADS, &RowValue::Whole(64)).unwrap();
        o.set(&PLACE, &RowValue::Choice(2)).unwrap();
        allow(&mut o, "3,5");
        assert_eq!((o.whole(&THREADS), o.whole(&MEMORY)), (3, 5));
        assert_eq!(o.choice(&PLACE), 1);
        allow(&mut o, "nonsense");
        assert_eq!(o.whole(&THREADS), 3);
    }
}

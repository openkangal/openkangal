// SPDX-License-Identifier: AGPL-3.0-or-later
//! Two programs on this computer: they become friends, one computes for the
//! other in a real worker, and the answer has the same bytes as one computed
//! here. The worker is `test-worker/main.rs`.
#![cfg(not(target_arch = "wasm32"))]

use kangal_remote::{pair, Code, Home, Host, Limits, Pairing, RemoteError, There};
use kangal_simjob::{ErrorKind, HeatedRod, Job as _, Launch, Program, Room, Runner};
use std::path::PathBuf;
use std::sync::Arc;

const WORKER: &str = env!("CARGO_BIN_EXE_kangal-remote-test-worker");

struct Folder(PathBuf);

impl Folder {
    fn new(name: &str) -> Folder {
        let name = format!("remote-{name}-{}", std::process::id());
        let path = PathBuf::from(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(&path).unwrap();
        Folder(path)
    }

    fn home(&self) -> Home {
        Home::at(&self.0)
    }
}

impl Drop for Folder {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const LIMITS: Limits = Limits {
    at_once: 1,
    threads: 1,
    memory: 1,
    hours: 1,
};

/// Bytes of an answer.
const MOST: u64 = 1 << 30;

fn open(folder: &Folder, port: u16) -> Host {
    let program = Program::at(WORKER).folder(&folder.0);
    Host::open(
        &folder.home(),
        "Tower",
        port,
        LIMITS,
        program,
        &[HeatedRod::NAME],
    )
    .unwrap()
}

/// A system on which the closed room was not tried refuses to listen at all.
/// The test ends there: until the system stands in the list of
/// `kangal-simjob/src/process/room/mod.rs`, it shows no more than that.
fn is_for_nobody() -> bool {
    if Room::is_offered().is_ok() {
        return false;
    }
    let there = Folder::new("nobody");
    let program = Program::at(WORKER).folder(&there.0);
    let known = &[HeatedRod::NAME];
    let host = Host::open(&there.home(), "Tower", 0, LIMITS, program, known);
    assert!(matches!(host.err(), Some(RemoteError::Refused(_))));
    eprintln!("not shown here: this system computes for nobody yet");
    true
}

fn rod() -> HeatedRod {
    HeatedRod {
        length: 200.0,
        conductivity: 50.0,
        heat: 0.4,
        elements: 60_000,
    }
}

#[test]
fn a_friend_computes_the_same() {
    if is_for_nobody() {
        return;
    }
    let (here, there) = (Folder::new("here"), Folder::new("there"));
    let host = open(&there, 0);
    let address = format!("127.0.0.1:{}", host.port());
    let home = here.home();

    // Nobody comes in without a code, nor with a wrong one.
    let typed = Code::read(&"0".repeat(32)).unwrap();
    assert!(pair(&home, "Laptop", &address, &typed).is_err());
    let code = host.show_code().unwrap().code;
    let wrong = code.text().chars().rev().skip(1).collect::<String>();
    let last = if code.text().ends_with('0') { "1" } else { "0" };
    let wrong = wrong.chars().rev().collect::<String>() + last;
    assert!(pair(&home, "Laptop", &address, &Code::read(&wrong).unwrap()).is_err());
    assert!(home.friends().is_empty());

    let typed = Code::read(&code.text()).unwrap();
    assert_eq!(pair(&home, "Laptop", &address, &typed).unwrap(), "Tower");
    // It is good for one friend alone.
    assert!(host.code().is_none());
    let known = there.home().friends();
    assert!(known.len() == 1 && known[0].name == "Laptop" && known[0].may_send);

    let place = There::new(&home, "Tower", "Laptop", "Rod.1", MOST).unwrap();
    let runner = Runner::new(Launch::Elsewhere(Arc::new(place)));
    let mut stages = Vec::new();
    let far = runner.run(rod(), &mut |now| {
        stages.extend(now.stage.as_ref().map(|s| s.name.clone()));
        true
    });
    let near =
        Runner::new(Launch::Process(Program::at(WORKER).folder(&here.0))).run(rod(), &mut |_| true);
    let (far, near) = (far.unwrap(), near.unwrap());
    let bits = |v: &[f64]| v.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
    assert_eq!(bits(&far.nodes), bits(&near.nodes));
    assert!(stages.iter().any(|s| s.contains("Tower")), "{stages:?}");
    assert!(
        host.work().is_empty(),
        "it is thrown away once it was fetched"
    );
}

#[test]
fn a_friend_that_was_forgotten_gets_nothing() {
    if is_for_nobody() {
        return;
    }
    let (here, there) = (Folder::new("gone-here"), Folder::new("gone-there"));
    let host = open(&there, 0);
    let address = format!("127.0.0.1:{}", host.port());
    let home = here.home();
    let code = host.show_code().unwrap().code;
    pair(&home, "Laptop", &address, &code).unwrap();
    let port = host.port();
    drop(host);
    there.home().forget("Laptop").unwrap();
    let _host = open(&there, port);
    let place = There::new(&home, "Tower", "Laptop", "Rod.1", MOST).unwrap();
    let runner = Runner::new(Launch::Elsewhere(Arc::new(place)));
    let why = runner.run(rod(), &mut |_| true).unwrap_err();
    assert_eq!(why.kind, ErrorKind::Start);
    assert!(why.detail.contains("no friends"), "{}", why.detail);
}

/// Beside the window: it says how it ends, and one that is stopped returns at
/// once and makes no friend, though the other side never answers.
#[test]
fn making_friends_holds_nobody_up() {
    if is_for_nobody() {
        return;
    }
    let (here, there) = (Folder::new("beside-here"), Folder::new("beside-there"));
    let host = open(&there, 0);
    let address = format!("127.0.0.1:{}", host.port());
    let home = here.home();
    let code = host.show_code().unwrap().code;

    // Somebody who takes the line and says nothing.
    let deaf = std::net::TcpListener::bind("127.0.0.1:0").unwrap();
    let nobody = deaf.local_addr().unwrap().to_string();
    let begun = std::time::Instant::now();
    let pairing = Pairing::begin(&home, "Laptop", &nobody, code.clone());
    assert!(pairing.step().is_some());
    pairing.stop();
    assert!(pairing.step().is_none() && pairing.take().is_none());
    assert!(begun.elapsed().as_secs() < 5);

    let ends = |p: Pairing| -> Result<String, RemoteError> {
        while p.step().is_some() {
            std::thread::sleep(std::time::Duration::from_millis(20));
        }
        p.take().unwrap()
    };
    let made = ends(Pairing::begin(&home, "Laptop", &address, code.clone()));
    assert_eq!(made, Ok("Tower".into()));
    assert_eq!(home.friends().len(), 1);
    // The code was for one.
    assert!(ends(Pairing::begin(&home, "Laptop", &address, code)).is_err());
}

/// An answer longer than allowed is not fetched.
#[test]
fn a_long_answer_is_refused() {
    if is_for_nobody() {
        return;
    }
    let (here, there) = (Folder::new("long-here"), Folder::new("long-there"));
    let host = open(&there, 0);
    let home = here.home();
    let code = host.show_code().unwrap().code;
    let address = format!("127.0.0.1:{}", host.port());
    pair(&home, "Laptop", &address, &code).unwrap();
    let place = There::new(&home, "Tower", "Laptop", "Rod.1", 100).unwrap();
    let runner = Runner::new(Launch::Elsewhere(Arc::new(place)));
    let why = runner.run(rod(), &mut |_| true).unwrap_err();
    assert_eq!(why.kind, ErrorKind::OutOfMemory);
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! A worker in a closed room (`src/process/room`): what it cannot do there,
//! what it still can, its limits of memory and time, and its end with the
//! program. Where a system has no room each job has to be refused.
#![cfg(not(target_arch = "wasm32"))]

#[path = "../test-worker/jobs.rs"]
#[allow(dead_code)]
mod jobs;
#[path = "../test-worker/tries.rs"]
mod tries;

use std::net::{Ipv4Addr, TcpListener, UdpSocket};
use std::path::{Path, PathBuf};
use std::process::{Command, Stdio};
use std::time::{Duration, Instant};

use jobs::{Act, Trouble};
use kangal_simjob::{ErrorKind, HeatedRod, Launch, Program, Room, Runner};
use tries::{Tries, Went};

const WORKER: &str = env!("CARGO_BIN_EXE_kangal-simjob-test-worker");

struct Place(PathBuf);

impl Place {
    fn new(name: &str) -> Place {
        let name = format!("simjob-room-{name}-{}", std::process::id());
        let path = Path::new(env!("CARGO_TARGET_TMPDIR")).join(name);
        let _ = std::fs::remove_dir_all(&path);
        std::fs::create_dir_all(path.join("jobs")).unwrap();
        Place(path)
    }

    fn jobs(&self) -> PathBuf {
        self.0.join("jobs")
    }

    fn runner(&self, room: Option<Room>) -> Runner {
        let program = Program::at(WORKER).folder(self.jobs());
        Runner::new(Launch::Process(match room {
            Some(room) => program.closed(room),
            None => program,
        }))
    }
}

impl Drop for Place {
    fn drop(&mut self) {
        let _ = std::fs::remove_dir_all(&self.0);
    }
}

const ROOM: Room = Room {
    memory: 1 << 30,
    time: Duration::from_secs(120),
    threads: 2,
};

fn rod() -> HeatedRod {
    HeatedRod {
        length: 200.0,
        conductivity: 50.0,
        heat: 0.4,
        elements: 60_000,
    }
}

/// Where there is none the job is refused, and the test ends here.
fn is_refused(place: &Place) -> bool {
    if Room::can_close().is_ok() {
        return false;
    }
    let why = place.runner(Some(ROOM)).submit(rod()).wait().unwrap_err();
    assert_eq!(why.kind, ErrorKind::Refused, "{why}");
    true
}

#[test]
fn a_job_computes_in_the_room_as_outside() {
    let place = Place::new("same");
    if is_refused(&place) {
        return;
    }
    // Large enough to come back through a file.
    let inside = place.runner(Some(ROOM)).submit(rod()).wait().unwrap();
    let outside = place.runner(None).submit(rod()).wait().unwrap();
    let bits = |v: &[f64]| v.iter().map(|v| v.to_bits()).collect::<Vec<_>>();
    assert_eq!(bits(&inside.nodes), bits(&outside.nodes));
    assert_eq!(std::fs::read_dir(place.jobs()).unwrap().count(), 0);
}

/// Sockets that wait for datagrams: on this computer alone, at its address in
/// the network if it has one, and in a group of the network.
fn ears() -> Vec<(String, UdpSocket)> {
    let mut all = Vec::new();
    let mut add = |ear: std::io::Result<UdpSocket>| {
        if let Ok(ear) = ear {
            all.push((ear.local_addr().unwrap().to_string(), ear));
        }
    };
    add(UdpSocket::bind("127.0.0.1:0"));
    add(UdpSocket::bind("[::1]:0"));
    // Nothing is sent by this: the system only looks which way it would go.
    let own = UdpSocket::bind("0.0.0.0:0").and_then(|s| {
        s.connect("192.0.2.1:9")?;
        s.local_addr()
    });
    if let Ok(own) = own {
        add(UdpSocket::bind((own.ip(), 0)));
    }
    let group = Ipv4Addr::new(239, 255, 71, 23);
    if let Ok(ear) = UdpSocket::bind("0.0.0.0:0") {
        if ear
            .join_multicast_v4(&group, &Ipv4Addr::UNSPECIFIED)
            .is_ok()
        {
            let port = ear.local_addr().unwrap().port();
            all.push((format!("{group}:{port}"), ear));
        }
    }
    all
}

/// The addresses at which something arrived.
fn heard(ears: &[(String, UdpSocket)]) -> Vec<&str> {
    let arrived = |ear: &UdpSocket| {
        ear.set_read_timeout(Some(Duration::from_millis(500)))
            .unwrap();
        let mut any = false;
        // All of them: the next time counts anew.
        while ear.recv_from(&mut [0; 8]).is_ok() {
            any = true;
        }
        any
    };
    let ears = ears.iter().filter(|(_, ear)| arrived(ear));
    ears.map(|(at, _)| at.as_str()).collect()
}

#[test]
fn nothing_gets_out_of_the_room() {
    let place = Place::new("walls");
    if is_refused(&place) {
        return;
    }
    let file = place.0.join("secret.txt");
    std::fs::write(&file, b"secret").unwrap();
    let listener = TcpListener::bind("127.0.0.1:0").unwrap();
    let ears = ears();
    let tries = Tries {
        file: file.to_str().unwrap().to_owned(),
        address: listener.local_addr().unwrap().to_string(),
        ears: ears.iter().map(|(at, _)| at.clone()).collect(),
        // Cargo gives it to each test.
        variable: "CARGO_MANIFEST_DIR".into(),
    };
    assert!(std::env::var_os(&tries.variable).is_some());

    // Without a room all of it goes: the tries are real ones.
    let free = place.runner(None).submit(tries.clone()).wait().unwrap();
    let there = heard(&ears);
    println!("free: {:?}; arrived at {there:?}", free.said);
    assert!(free.reads && free.writes && free.connects && free.has_sockets);
    assert!(there.contains(&ears[0].0.as_str()), "{there:?}");
    assert!(free.listens && free.starts && free.knows && free.removes);
    let _ = std::fs::remove_file(place.0.join("secret.txt.new"));
    std::fs::write(&file, b"secret").unwrap();

    let closed = place.runner(Some(ROOM)).submit(tries).wait().unwrap();
    let there = heard(&ears);
    println!("closed: {:?}; arrived at {there:?}", closed.said);
    // Not even a socket, nor a port nobody can reach.
    let only = Went {
        writes_in_its_folder: true,
        ..Went::default()
    };
    assert_eq!(
        closed,
        Went {
            said: closed.said.clone(),
            ..only
        }
    );
    assert!(there.is_empty(), "{there:?}");
    assert_eq!(std::fs::read(&file).unwrap(), b"secret");
    assert!(!place.0.join("secret.txt.new").exists());
}

/// A worker for others that finds itself outside takes nothing.
#[test]
fn a_worker_outside_of_a_room_refuses() {
    let place = Place::new("outside");
    let refuses = |program: Program, why: &str| {
        let runner = Runner::new(Launch::Process(program.folder(place.jobs())));
        let e = runner.submit(rod()).wait().unwrap_err();
        assert_eq!(e.kind, ErrorKind::Refused, "{e}");
        assert!(e.detail.contains(why), "{e}");
    };
    // Nobody told it of a room.
    refuses(Program::at(WORKER).arg("only-in-a-room"), "without one");
    // It was told of one that makes no sense.
    let told = |limits: &str| Program::at(WORKER).arg("--kangal-closed-room").arg(limits);
    refuses(told("much"), "cannot be read");
    // It was told of one and is not in it. On the other systems it closes the
    // room itself.
    if cfg!(windows) {
        refuses(told("1073741824,60,1"), "outside");
    }
    if Room::can_close().is_ok() {
        let program = Program::at(WORKER).folder(place.jobs());
        let program = program.arg("only-in-a-room").closed(ROOM);
        let inside = Runner::new(Launch::Process(program)).submit(rod()).wait();
        assert!(inside.is_ok(), "{:?}", inside.err());
    }
    assert_eq!(std::fs::read_dir(place.jobs()).unwrap().count(), 0);
}

/// A system on which the room was not tried is not offered, though it could
/// close one, and says why.
#[test]
fn an_untried_system_says_so() {
    match (Room::can_close(), Room::is_offered()) {
        (Ok(()), Err(why)) => assert!(why.contains("never tried"), "{why}"),
        (Err(why), offered) => assert_eq!(offered, Err(why)),
        (Ok(()), Ok(())) => {}
    }
}

fn fails(place: &Place, act: Act, room: Room) -> (ErrorKind, String) {
    let job = Trouble { act, pulse: None };
    let why = place.runner(Some(room)).submit(job).wait().unwrap_err();
    (why.kind, why.detail)
}

#[test]
fn memory_and_time_have_an_end() {
    let place = Place::new("limits");
    if is_refused(&place) {
        return;
    }
    let (kind, why) = fails(&place, Act::Fill, ROOM);
    assert_eq!(kind, ErrorKind::OutOfMemory, "{why}");

    let begun = Instant::now();
    let short = Room {
        time: Duration::from_secs(2),
        ..ROOM
    };
    let (kind, why) = fails(&place, Act::Deaf, short);
    assert!(
        kind == ErrorKind::Refused && why.contains("longer"),
        "{why}"
    );
    assert!(begun.elapsed() < Duration::from_secs(30));
    assert_eq!(std::fs::read_dir(place.jobs()).unwrap().count(), 0);
}

/// The file all workers under `jobs` let grow; its size.
fn pulse(jobs: &Path) -> u64 {
    let folders = std::fs::read_dir(jobs).unwrap().flatten();
    let sizes = folders.filter_map(|f| std::fs::metadata(f.path().join("pulse")).ok());
    sizes.map(|m| m.len()).sum()
}

#[test]
fn it_ends_with_the_program_that_started_it() {
    let place = Place::new("orphan");
    if is_refused(&place) {
        return;
    }
    let mut parent = Command::new(WORKER)
        .arg("closed-parent")
        .arg(place.jobs())
        .arg("own")
        .stdin(Stdio::null())
        .stdout(Stdio::null())
        .stderr(Stdio::null())
        .spawn()
        .unwrap();
    let limit = Instant::now() + Duration::from_secs(20);
    while pulse(&place.jobs()) < 3 {
        assert!(Instant::now() < limit, "the job never began");
        std::thread::sleep(Duration::from_millis(10));
    }
    parent.kill().unwrap();
    parent.wait().unwrap();
    std::thread::sleep(Duration::from_millis(500));
    let before = pulse(&place.jobs());
    std::thread::sleep(Duration::from_millis(500));
    assert_eq!(pulse(&place.jobs()), before, "the worker still runs");
}

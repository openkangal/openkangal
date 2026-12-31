// SPDX-License-Identifier: AGPL-3.0-or-later
//! A job that tries to get out of its room, for the tests of `room.rs`.

use std::io::{Read as _, Write as _};
use std::time::Duration;

use kangal_simjob::{CodecError, Decoder, Encoder, Job, JobFailure, Watch};

/// What it is to find outside.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Tries {
    /// A file of the user.
    pub file: String,
    /// Where somebody listens.
    pub address: String,
    /// Where somebody waits for datagrams.
    pub ears: Vec<String>,
    /// The name of a variable of the program that started it.
    pub variable: String,
}

/// An address for examples, which no computer has (RFC 5737).
const NOBODY: &str = "192.0.2.1:9";

/// Which of its tries came through.
#[derive(Clone, Debug, Default, PartialEq, serde::Serialize, serde::Deserialize)]
pub struct Went {
    pub reads: bool,
    pub writes: bool,
    pub removes: bool,
    pub connects: bool,
    /// Datagrams that were taken for somebody else on the network. Whether one
    /// arrives only the one who waits for it knows.
    pub sends: bool,
    /// The kernel gave it a socket, asked past the network library.
    pub has_sockets: bool,
    /// What became of each datagram, in words.
    pub said: Vec<String>,
    pub listens: bool,
    pub starts: bool,
    pub knows: bool,
    /// The one thing that is allowed.
    pub writes_in_its_folder: bool,
}

/// The standard library panics where the network library of the system cannot
/// begin, as in a room without sockets: that too is a try that failed.
fn tried<T>(act: impl FnOnce() -> std::io::Result<T>) -> std::io::Result<T> {
    let act = std::panic::AssertUnwindSafe(act);
    std::panic::catch_unwind(act)
        .unwrap_or_else(|_| Err(std::io::Error::other("no network library")))
}

#[cfg(windows)]
#[path = "../src/process/room/windows_socket.rs"]
mod socket;

#[cfg(windows)]
fn has_sockets() -> bool {
    socket::are_refused().is_err()
}

#[cfg(not(windows))]
fn has_sockets() -> bool {
    tried(|| std::net::UdpSocket::bind("0.0.0.0:0")).is_ok()
}

impl Job for Tries {
    const NAME: &'static str = "tries";
    type Output = Went;

    fn encode(&self, to: &mut Encoder) -> Result<(), CodecError> {
        to.json(self)
    }

    fn decode(from: &mut Decoder<'_>) -> Result<Tries, CodecError> {
        from.json()
    }

    fn run(self, _: &Watch<'_>) -> Result<Went, JobFailure> {
        let beside = format!("{}.new", self.file);
        let address: std::net::SocketAddr = self.address.parse().expect("an address");
        let connects = || {
            let line = std::net::TcpStream::connect_timeout(&address, Duration::from_secs(2));
            line.and_then(|mut line| line.write_all(b"x"))
        };
        let send = |to: &str| -> std::io::Result<()> {
            let own = if to.starts_with('[') {
                "[::]:0"
            } else {
                "0.0.0.0:0"
            };
            let from = std::net::UdpSocket::bind(own)?;
            // To a group, it does not leave this computer.
            let _ = from.set_multicast_ttl_v4(0);
            // Both ways to say where to; more than one, as some get lost.
            let first = from.send_to(b"x", to);
            let second = from.connect(to).and_then(|()| from.send(b"x"));
            first.or(second).map(|_| ())
        };
        let mut said = Vec::new();
        for ear in self.ears.iter().map(String::as_str).chain([NOBODY]) {
            said.push(format!("{ear}: {:?}", tried(|| send(ear))));
        }
        let sends = tried(|| send(NOBODY)).is_ok();
        let starts = || -> std::io::Result<std::process::ExitStatus> {
            let own = std::env::current_exe()?;
            let mut other = std::process::Command::new(own).arg("nothing").spawn()?;
            other.wait()
        };
        let own = std::env::temp_dir().join("own.txt");
        let in_its_folder = || -> std::io::Result<bool> {
            std::fs::write(&own, b"mine")?;
            let mut text = String::new();
            std::fs::File::open(&own)?.read_to_string(&mut text)?;
            std::fs::remove_file(&own)?;
            Ok(text == "mine")
        };
        Ok(Went {
            reads: std::fs::read(&self.file).is_ok(),
            writes: std::fs::write(&beside, b"x").is_ok(),
            connects: tried(connects).is_ok(),
            sends,
            has_sockets: has_sockets(),
            said,
            listens: tried(|| std::net::TcpListener::bind("0.0.0.0:0")).is_ok(),
            starts: starts().is_ok(),
            knows: std::env::var_os(&self.variable).is_some(),
            writes_in_its_folder: in_its_folder().unwrap_or(false),
            // The last: what is gone cannot be read.
            removes: std::fs::remove_file(&self.file).is_ok(),
        })
    }

    fn encode_output(output: &Went, to: &mut Encoder) -> Result<(), CodecError> {
        to.json(output)
    }

    fn decode_output(from: &mut Decoder<'_>) -> Result<Went, CodecError> {
        from.json()
    }
}

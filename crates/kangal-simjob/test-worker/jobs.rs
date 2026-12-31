// SPDX-License-Identifier: AGPL-3.0-or-later
//! A job that behaves badly on request, for the tests of `process.rs`.

use std::io::Write as _;
use std::time::Duration;

use kangal_simjob::{CodecError, Decoder, Encoder, Job, JobFailure, Watch};

/// What the job does once it reported its stage.
#[derive(Clone, Copy, Debug, PartialEq, serde::Serialize, serde::Deserialize)]
pub enum Act {
    /// Goes on until it is told to stop, and obeys.
    Polite,
    /// Goes on for ever and never asks.
    Deaf,
    Panic,
    /// Ends the process as native code might.
    Exit,
    /// Asks for more memory than there is.
    Memory,
    /// Takes memory and uses it, up to 4 GB.
    Fill,
    StackOverflow,
    /// Writes to the standard output, which carries the messages.
    Print,
    /// Writes to the standard error and gives a result.
    Warn,
}

/// While it runs it lets the file `pulse` grow, if one is given.
#[derive(Clone, Debug, serde::Serialize, serde::Deserialize)]
pub struct Trouble {
    pub act: Act,
    pub pulse: Option<String>,
}

impl Trouble {
    fn beat(&self) {
        if let Some(path) = &self.pulse {
            // In its own folder, the one place a closed room leaves it.
            let path = match path.as_str() {
                "own" => std::env::temp_dir().join("pulse"),
                path => path.into(),
            };
            let mut file = std::fs::OpenOptions::new()
                .create(true)
                .append(true)
                .open(path)
                .expect("the pulse file");
            file.write_all(b".").expect("a pulse");
        }
        std::thread::sleep(Duration::from_millis(10));
    }
}

impl Job for Trouble {
    const NAME: &'static str = "trouble";
    type Output = String;

    fn encode(&self, to: &mut Encoder) -> Result<(), CodecError> {
        to.json(self)
    }

    fn decode(from: &mut Decoder<'_>) -> Result<Trouble, CodecError> {
        from.json()
    }

    fn run(self, watch: &Watch<'_>) -> Result<String, JobFailure> {
        watch.log("20 000 nodes");
        watch.stage("Mesh", 0, 2)?;
        watch.stage("Solve", 1, 2)?;
        match self.act {
            Act::Polite => loop {
                watch.check()?;
                self.beat();
            },
            Act::Deaf => loop {
                self.beat();
            },
            Act::Panic => panic!("the matrix is not square"),
            Act::Exit => std::process::exit(42),
            Act::Memory => {
                let much = Vec::<u8>::with_capacity(isize::MAX as usize / 2);
                Ok(std::hint::black_box(much).capacity().to_string())
            }
            Act::Fill => {
                let mut all = Vec::new();
                for k in 0..64u8 {
                    all.push(std::hint::black_box(vec![k + 1; 64 << 20]));
                    // Time to be seen, where somebody has to look.
                    std::thread::sleep(Duration::from_millis(30));
                }
                Ok(all.len().to_string())
            }
            Act::StackOverflow => Ok(deeper(1).to_string()),
            Act::Print => {
                println!("residual 1e-3");
                Ok("printed".into())
            }
            Act::Warn => {
                eprintln!("the mesh is coarse");
                Ok("warned".into())
            }
        }
    }

    fn encode_output(output: &String, to: &mut Encoder) -> Result<(), CodecError> {
        to.str(output);
        Ok(())
    }

    fn decode_output(from: &mut Decoder<'_>) -> Result<String, CodecError> {
        from.str()
    }
}

/// Calls itself until the stack is used up; `n` never becomes 0 before.
fn deeper(n: u64) -> u64 {
    let room = std::hint::black_box([n; 512]);
    if n == 0 {
        return 0;
    }
    deeper(n + 1).wrapping_add(room[(n % 512) as usize])
}

/// A job the worker does not know.
pub struct Unknown;

impl Job for Unknown {
    const NAME: &'static str = "unknown";
    type Output = ();

    fn encode(&self, _: &mut Encoder) -> Result<(), CodecError> {
        Ok(())
    }

    fn decode(_: &mut Decoder<'_>) -> Result<Unknown, CodecError> {
        Ok(Unknown)
    }

    fn run(self, _: &Watch<'_>) -> Result<(), JobFailure> {
        Ok(())
    }

    fn encode_output(_: &(), _: &mut Encoder) -> Result<(), CodecError> {
        Ok(())
    }

    fn decode_output(_: &mut Decoder<'_>) -> Result<(), CodecError> {
        Ok(())
    }
}

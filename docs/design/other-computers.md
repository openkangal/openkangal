# Other computers

A study can be computed on another computer of the house. Code: `crates/kangal-remote` (friends, line, jobs of others),
`kangal-simjob/src/elsewhere.rs` (the seam: a job as bytes), `kangal-cmd-analysis/src/apart/computers.rs` and
`commands/computers.rs` (the window), `kangal-core/src/runs` (`Run::on`).

## What a person decides

Nothing listens and nothing connects by itself. A person lets a computer compute for others, for as long as the program runs;
makes two computers friends; and chooses in the run list which study goes where. An agent, a macro or a plugin
(`acting::is_other`) can do the last alone: it cannot open the port, make friends, forget them or read the code. Only the window
has a list of friends: `openkangal --mcp` and `openkangal-run` never call `keep_computers_in`.

## Friends

Each program has a key pair (Ed25519), made when first needed, in `computer-key.pk8` in the user's folder. The computer that
will compute shows a code of 32 signs: 120 bits of the hash of its public key and 40 bits of chance. Who types it goes on only when
the key the other side proves begins with those bits, then sends the 40. So neither side can be taken for another one. A code is
good for ten minutes, one friend and five wrong guesses. A short code that is only a hash could be met by trying keys.

Making friends goes on beside the window (`pairing.rs`): it says what it waits for (an answer at the address, the greeting, the
word on the code), and Stop Waiting or closing the window ends it at once. Finding a name or an address can hold a thread for
seconds; that thread ends by itself. The friend is noted under the same lock that stops it, so one that was stopped never turns
up later. The other computer may have noted this one already; the window says so.

From then on the line is TLS 1.3 with bare keys (RFC 7250) on both sides; each takes only a hash in its list
(`computers.json`). No line is taken up again from an earlier one and no early data is sent, since that can be played twice.
Who is no friend hears nothing but "no friends", in messages of 4 KiB at the most (see below); addresses of the open internet are
closed at once.

A friend is trusted: what it sends goes through our decoder in the worker, never in the window's process, and it can load the
memory and the processor up to the limits given. The whole part travels with a study.

## The line

One side asks, the other answers (`wire.rs`): hello, pair, offer, piece, begin, look, stop, fetch, thanks. There is no command, no
path and no text of a program among them. Lengths are looked at before memory is taken. Input and output go in pieces of
4 MiB with their hashes.

The name of a job is 128 chance bits made by who sends it, before the first word. The same name twice is the same job, so each
line begins with the offer, whatever happened to the last one: the answer lists the pieces that are lacking. A line that breaks is
made again after 5, 10, 20 ... 300 s; the other computer computes on. One that never answered is tried three times.

## What an attacker could try

| What | What stands against it | Where |
|---|---|---|
| Guess the code | 40 bits, five guesses, ten minutes, compared in even time; a wrong guess ends the line. Five wrong ones by a stranger spoil the code: the person shows a new one | `host.rs` `pairs` |
| Stand in for the computer that shows the code | its key must begin with the 120 bits of the code; the other 40 are sent only then | `code.rs`, `line.rs` |
| Listen, change or play again what was said | TLS 1.3 with both keys, nothing taken up again, no early data | `line.rs` |
| Hold all lines, or send a byte now and then | 48 lines, 24 of strangers, 12 of one address; whoever is no friend after 20 s is closed, whatever it sends | `gate.rs` |
| Say a great length or count | looked at before memory is taken: 4 KiB from strangers, 16 MiB and 64 KiB from friends, texts 16 KiB, logs 200 lines, no more pieces wanted than there are | `wire.rs`, `there.rs` |
| Fill the memory with jobs | 8 of one friend, 64 of all; inputs and answers together no more than the GB allowed; after a day without a question they go | `jobs.rs` |
| Send an answer without end | the one who asked refuses what is longer than its own Memory for the equations, before the first piece | `there.rs` |
| Name a file by a piece or a job | pieces have numbers, jobs 16 bytes of chance; neither becomes a path. The worker's folder has a name of its own | `pieces.rs`, `jobs.rs` |
| Read or change files, reach the network, start a program by a fault of ours | the closed room, below | `kangal-simjob` `process/room` |
| Have foreign code run | only studies are computed for others. The worker of others does not know the jobs that run packed models, and refuses a study with one before it looks for the file, which may be a path to a third computer | `computers.rs` `FOR_OTHERS`, `apart/mod.rs`, `forms/blocks` |
| Take more threads, memory or the card | the limits of this computer replace those of the job | `computers.rs` `limit`, the closed room |
| Look at, stop or fetch the job of another | each question names a job and counts only with the key that sent it; for all others the job does not exist. Beside its owner only the person at this computer ends jobs (all of them), and forgetting a friend ends its jobs within half a minute | `jobs.rs` `with`, `stop`, `sweep` |
| Write over the window by a name or a refusal | one line, limited, without signs that cannot be seen or turn the text round | `friends.rs` `one_line` |
| Use an agent, a macro or a plugin | it can neither open the port nor make friends nor read the code, and nothing of this window is recorded | `commands/computers.rs` |

What is left, and has to be known:

- A friend is trusted with the processor: a study holds a turn for the hours allowed, or until
  the person ends it. A study made to find a fault in our reader or solver stays in the closed room.
- What the room does not hold. Windows: the container can read the folders of Windows and of programs installed for all; it has a
  small folder of its own beside that of the job, gone with it. That it gets no socket is up to the kernel, not to a service or a
  setting of the person. Linux: it can see whether a file is there and how large it is, not what is in it. macOS: memory is looked at from
  outside, so it can go over for a moment; a worker taken over could outlive our program until its time of the processor is up.
- All rooms rest on the system: a fault of its kernel opens them.
- An answer is read in the program that asked. The readers hold every length and number of a node or face against what is there
  (`analysis_results.rs`, `meshed_bytes.rs`), and `apart/fits.rs` whose it is, whether it is of the right kind, whether its bodies
  lie in its fields, whether the step its picture shows first is there, and whether that step has the usual value of the kind (of a
  described kind any of its values). One that does not fit is computed here. Whether the numbers are right nobody can see.
- With many addresses in the house one can still hold the places of strangers, for 20 s each. Then friends that come anew wait;
  lines that are open stay.
- While a code is shown a stranger that greets learns the name of this computer and the version of the program.
- The key lies in a file. Who can read the folder of the user can be this computer.

## The closed room

A worker that computes for others is held by the system, not by our code (`kangal-simjob/src/process/room`, `Program::closed`). It
can write in the folder of its job alone, reaches no network, starts no program, sees no file of the user and of the variables of
the program only those it needs to start. No rights of an administrator are needed. It makes sure that it is inside before it reads
a byte of the job. Without a room it refuses, whoever started it, and `Host::open` refuses to listen: there is no way round.

One list (`TRIED` in `room/mod.rs`) names the systems on which `tests/room.rs` has passed. On all others the program says that the
room was never tried there and computes for nobody. A system gets in with a passed run and with nothing
else. The list is empty: on Windows the tests of the room have passed, those of two programs with it are to follow. To send studies to others no room is needed.

| | Windows | Linux | macOS |
|---|---|---|---|
| Files | app container without capabilities and without the rights all containers share, one for each job; the folder of the job is opened to it | Landlock: its folder alone | Seatbelt: its folder and the libraries of the system |
| Network | no socket: the kernel refuses its device | no socket (filter of system calls) | forbidden |
| Programs | none (policy and job object) | none (filter); threads go | forbidden |
| Memory | job object | limit on data | the program looks five times a second |
| Time | job object, and the program | limit on the processor, and the program | the same |
| Ends with the program | the job object closes | signal, and its input closes | its input closes |
| Needs | Windows 10 of 2017 (1703) or later | kernel 5.13 with Landlock on, x86-64 or ARM64 | any |

The whole process may have twice the memory for the equations and 2 GB more. Its time ends after the hours the person allows;
time of the processor is that times the threads.

On Windows the container must be able to read our own program. Where the program lies in a folder of the user, the file gets an
entry that lets this one container read and run it, taken away when the job is over. In Program Files every container may read it.
A note beside the folder of the job, which the program holds open, says what was opened. When the program was ended by force, the
next start (and the next computation) finds the note free and takes back the entry, the container and the folder.
The answer is taken from the file itself, never through a link a worker may have laid there.

Windows starts nothing in a container without `LOCALAPPDATA`, from which it works out the folder of the container (error 203). The worker
gets the folder of its job there, not the real place, which holds the name of the user; once inside it takes that folder for its own
temporary files too.

A container alone does not shut the network of Windows: the device of all sockets (`\Device\Afd`) is open to every container, and
only the firewall stands behind it. A datagram to a group of the network was seen to get past it. So the worker is also opted out of
"all application packages", the rights all containers share. The kernel then refuses the socket itself, and with it go the name
service, the service manager and the start of other components of the system. The worker asks the kernel for a socket before it reads
a byte of the job and refuses the work when it gets one, or when it cannot tell (`process/room/windows_socket.rs`).

The plugins of this computer are not started in such a worker, and it computes on the processor, never on the card: the driver
of a card is no part of the room.

Turns: of the friends with the fewest studies that run, the one whose last turn is longest ago comes next, with its first study.

## Builds and digits

The encoding of a job may differ between two builds of one version, so both must have the same `source()`: a hash over all
sources, made by the build script of the window (`kangal-remote/source_hash.rs`; ends of lines and tests do not count). A program
that has none goes by the hash of its own file.

The digits are equal only on the same kind of processor: the solvers choose their instructions by it, and the functions of the
system differ. The list of friends says when a computer is of another kind.

## Limits

Threads, memory and the place of the solver are those of the computer that computes; they follow the worker's arguments
(`--kangal-own-limits`) and replace what the job brings. Inputs and outputs that wait are held in memory, no more than the GB
allowed. What nobody asks for in a day is thrown away. What the other computer cannot do comes back and is computed here.

## Not here

A job that outlives the program that sent it (the list is not saved, so closing it ends the job); choosing by itself which
computer is faster; programs that queue jobs on a cluster; one system over several computers; the card of another computer by its
own choice; finding computers in the network; IPv6 for the computer that listens; the plugins of the other one, which are not compared: a job it
does not know is refused.

## Tests

`kangal-simjob/tests/room.rs`: the same digits inside; reading, writing, removing, connecting, sending, starting a program and
reading a variable, which go outside and not inside; memory; time; the end with the program. They hold for the system they run on:
each has to be run on all three.

`kangal-remote`: codes, keys, pieces (the case of nine pieces with a damaged one), every message and every cut, both keys on a real
line, jobs of one friend against another, the limits of the table above; `tests/two_programs.rs`: friends, a rod with the same bits as here, a friend forgotten, an
answer that is too long, making friends with one that never answers.
`kangal-commands` `core_tests/runs_tests.rs`: another computer takes nothing of this one.

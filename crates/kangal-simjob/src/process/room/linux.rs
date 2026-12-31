// SPDX-License-Identifier: AGPL-3.0-or-later
//! The closed room of Linux: the worker closes it around itself before it
//! reads its job, and nothing opens it again. Landlock leaves it the folder
//! of its job alone; a filter of system calls takes away the network, other
//! programs and processes, and what Landlock does not look at (modes, owners
//! and times of files); limits end what takes too much. None of it needs
//! rights of an administrator.

use std::ffi::{CString, OsStr, OsString};
use std::io;
use std::os::unix::ffi::OsStrExt as _;
use std::path::Path;

use super::{surroundings, Room};
use crate::process::started::Started;

/// The room is closed from inside.
pub struct Walls;

impl Walls {
    pub fn make(_: &Room, _: &Path) -> io::Result<Walls> {
        Ok(Walls)
    }

    pub fn start(&self, program: &OsStr, args: &[OsString], folder: &Path) -> io::Result<Started> {
        let mut command = std::process::Command::new(program);
        command.args(args).env_clear().envs(surroundings(folder));
        Started::by(command)
    }
}

/// The limit of the system holds.
pub fn memory_of(_: u32) -> Option<u64> {
    None
}

/// What Landlock knows on this kernel; 0: it is not there or switched off.
fn landlock() -> i64 {
    const VERSION: u32 = 1;
    let nothing = std::ptr::null::<u8>();
    // SAFETY: with this flag and no structure it only answers.
    let version =
        unsafe { libc::syscall(libc::SYS_landlock_create_ruleset, nothing, 0usize, VERSION) };
    version.max(0) as i64
}

pub fn is_offered() -> Result<(), String> {
    if calls::ARCH == 0 {
        return Err("no closed room is known for this kind of processor".into());
    }
    match landlock() {
        0 => Err("its Linux has no Landlock, which is needed for a closed room".into()),
        _ => Ok(()),
    }
}

fn done(what: &str, outcome: i64) -> Result<i64, String> {
    match outcome {
        ..=-1 => Err(format!("{what}: {}", io::Error::last_os_error())),
        n => Ok(n),
    }
}

/// Nothing of a room outlives its worker here.
pub fn clean(_: &Path) {}

pub fn enter(room: &Room, folder: &Path) -> Result<(), String> {
    is_offered()?;
    // What follows holds for the thread that asks and those it starts.
    let threads = std::fs::read_dir("/proc/self/task").map_err(|e| e.to_string())?;
    if threads.count() != 1 {
        return Err("a thread runs already that would stay outside".into());
    }
    let one: libc::c_ulong = 1;
    let zero: libc::c_ulong = 0;
    // SAFETY: numbers alone.
    unsafe {
        done(
            "no new rights",
            libc::prctl(libc::PR_SET_NO_NEW_PRIVS, one, zero, zero, zero).into(),
        )?;
        // The program that waits ends: so does this one, whatever it does.
        let kill = libc::SIGKILL as libc::c_ulong;
        done(
            "its end with the program",
            libc::prctl(libc::PR_SET_PDEATHSIG, kill, zero, zero, zero).into(),
        )?;
        // Files something left open without a word; 0, 1 and 2 are the line.
        let most = libc::c_uint::MAX;
        done(
            "open files",
            libc::syscall(libc::SYS_close_range, 3 as libc::c_uint, most, 0) as i64,
        )?;
    }
    limits(room)?;
    files(folder)?;
    calls::filter()
}

fn limits(room: &Room) -> Result<(), String> {
    let of = |n: u64| libc::rlimit {
        rlim_cur: n as libc::rlim_t,
        rlim_max: n as libc::rlim_t,
    };
    // SAFETY: each is given a whole structure that is only read.
    unsafe {
        // All memory it can write to, the stacks too.
        let memory = libc::setrlimit(libc::RLIMIT_DATA, &of(room.memory));
        done("a limit on its memory", memory.into())?;
        let time = libc::setrlimit(libc::RLIMIT_CPU, &of(room.processor()));
        done("a limit on its time", time.into())?;
        let file = libc::setrlimit(libc::RLIMIT_FSIZE, &of(room.memory));
        done("a limit on its files", file.into())?;
        let core = libc::setrlimit(libc::RLIMIT_CORE, &of(0));
        done("no picture of its memory", core.into())?;
    }
    Ok(())
}

/// Of files it sees the folder of its job alone.
fn files(folder: &Path) -> Result<(), String> {
    /// As `struct landlock_ruleset_attr`: files, ports, signals.
    #[repr(C)]
    struct Rules {
        files: u64,
        net: u64,
        scoped: u64,
    }
    /// As `struct landlock_path_beneath_attr`.
    #[repr(C, packed)]
    struct Beneath {
        allowed: u64,
        parent: i32,
    }
    const BENEATH: u32 = 1;
    // Bits of `LANDLOCK_ACCESS_FS_*`: write, read, list, remove a folder and
    // a file, make a folder and a file; shorten (version 3).
    const OWN: u64 = 1 << 1 | 1 << 2 | 1 << 3 | 1 << 4 | 1 << 5 | 1 << 7 | 1 << 8 | 1 << 14;

    let version = landlock();
    // How many rights each version knows. All are taken away first.
    let known = match version {
        1 => 13,
        2 => 14,
        3 | 4 => 15,
        _ => 16,
    };
    let rules = Rules {
        files: (1 << known) - 1,
        net: if version >= 4 { 3 } else { 0 },
        scoped: if version >= 6 { 3 } else { 0 },
    };
    // An older kernel wants the shorter structure it knows.
    let size: usize = match version {
        ..=3 => 8,
        4 | 5 => 16,
        _ => 24,
    };
    let path = CString::new(folder.as_os_str().as_bytes()).map_err(|e| e.to_string())?;
    // SAFETY: the structures are those of the kernel and live until each call
    // is back; the descriptors made here are closed here.
    unsafe {
        let made = libc::syscall(libc::SYS_landlock_create_ruleset, &rules, size, 0u32);
        let set = done("a rule for files", made as i64)? as libc::c_int;
        let open = libc::O_PATH | libc::O_DIRECTORY | libc::O_NOFOLLOW | libc::O_CLOEXEC;
        let parent = libc::open(path.as_ptr(), open);
        done("its folder", parent.into())?;
        let beneath = Beneath {
            allowed: OWN & rules.files,
            parent,
        };
        let added = libc::syscall(libc::SYS_landlock_add_rule, set, BENEATH, &beneath, 0u32);
        done("a rule for its folder", added as i64)?;
        let closed = libc::syscall(libc::SYS_landlock_restrict_self, set, 0u32);
        done("walls for files", closed as i64)?;
        libc::close(parent);
        libc::close(set);
    }
    Ok(())
}

/// The filter of system calls, as a program for the kernel (classic BPF).
mod calls {
    use super::done;

    /// One step: `struct sock_filter`.
    #[repr(C)]
    #[derive(Clone, Copy)]
    struct Step {
        code: u16,
        yes: u8,
        no: u8,
        k: u32,
    }

    /// `struct sock_fprog`.
    #[repr(C)]
    struct Steps {
        count: u16,
        first: *const Step,
    }

    /// Loads a word of what is asked.
    const LOAD: u16 = 0x20;
    const IS: u16 = 0x15;
    #[cfg(target_arch = "x86_64")]
    const IS_AT_LEAST: u16 = 0x35;
    const HAS: u16 = 0x45;
    const ANSWER: u16 = 0x06;

    /// Where in `struct seccomp_data`: the call, the processor, and the lower
    /// half of the first argument.
    const CALL: u32 = 0;
    const PROCESSOR: u32 = 4;
    const FIRST: u32 = 16;

    const YES: u32 = 0x7fff_0000;
    const NO: u32 = 0x0005_0000;
    const END: u32 = 0x8000_0000;

    /// The calls of both processors below have these numbers: signals to
    /// others by a handle, rings of calls, mounts, handles and files of others,
    /// modes and attributes of files, another root.
    #[cfg(any(target_arch = "x86_64", target_arch = "aarch64"))]
    const NEW: [u32; 15] = [
        424, 425, 428, 429, 430, 434, 438, 440, 442, 452, 463, 466, 467, 469, 472,
    ];
    /// Unknown to a kernel: then the usual call is used, whose flags can be
    /// looked at.
    const CLONE3: u32 = 435;

    // The numbers were held against the kernel's own tables:
    // arch/x86/entry/syscalls/syscall_64.tbl, and scripts/syscall.tbl for ARM64.

    /// socket, connect, socketpair; fork, vfork, execve, execveat; kill,
    /// tkill, rt_sigqueueinfo, rt_tgsigqueueinfo, ptrace; shared memory,
    /// semaphores and queues; truncate, chmod, chown, lchown, utime, utimes,
    /// futimesat, utimensat, fchownat, fchmodat, xattr; mount, chroot,
    /// unshare, setns; keys; perf, bpf, userfaultfd, memory of others, kcmp.
    #[cfg(target_arch = "x86_64")]
    const OLD: &[u32] = &[
        41, 42, 53, 57, 58, 59, 322, 62, 200, 129, 297, 101, 29, 30, 31, 64, 65, 66, 220, 68, 69,
        70, 71, 240, 76, 90, 92, 94, 132, 235, 261, 280, 260, 268, 188, 189, 197, 198, 165, 161,
        272, 308, 248, 249, 250, 298, 321, 323, 310, 311, 312,
    ];
    #[cfg(target_arch = "aarch64")]
    const OLD: &[u32] = &[
        198, 203, 199, 221, 281, 129, 130, 138, 240, 117, 194, 195, 196, 190, 191, 192, 193, 186,
        187, 188, 189, 180, 45, 53, 54, 88, 5, 6, 14, 15, 40, 51, 97, 268, 217, 218, 219, 241, 280,
        282, 270, 271, 272,
    ];
    #[cfg(target_arch = "x86_64")]
    pub const ARCH: u32 = 0xc000_003e;
    #[cfg(target_arch = "aarch64")]
    pub const ARCH: u32 = 0xc000_00b7;
    /// clone; tgkill, prlimit64: only on itself.
    #[cfg(target_arch = "x86_64")]
    const CLONE_AND_ITSELF: (u32, [u32; 2]) = (56, [234, 302]);
    #[cfg(target_arch = "aarch64")]
    const CLONE_AND_ITSELF: (u32, [u32; 2]) = (220, [131, 261]);

    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    mod unknown {
        pub const NEW: [u32; 0] = [];
        pub const OLD: &[u32] = &[];
        pub const ARCH: u32 = 0;
        pub const CLONE_AND_ITSELF: (u32, [u32; 2]) = (0, [0, 0]);
    }
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    pub use unknown::ARCH;
    #[cfg(not(any(target_arch = "x86_64", target_arch = "aarch64")))]
    use unknown::{CLONE_AND_ITSELF, NEW, OLD};

    fn steps(own: u32) -> Vec<Step> {
        const THREAD: u32 = libc::CLONE_THREAD as u32;
        let step = |code, yes, no, k| Step { code, yes, no, k };
        let answer = |k| step(ANSWER, 0, 0, k);
        let refused = answer(NO | libc::EPERM as u32);
        let mut all = vec![
            step(LOAD, 0, 0, PROCESSOR),
            step(IS, 1, 0, ARCH),
            answer(END),
            step(LOAD, 0, 0, CALL),
        ];
        // A second set of calls with other numbers.
        #[cfg(target_arch = "x86_64")]
        all.extend([step(IS_AT_LEAST, 0, 1, 0x4000_0000), refused]);
        for call in OLD.iter().chain(&NEW) {
            all.extend([step(IS, 0, 1, *call), refused]);
        }
        all.extend([step(IS, 0, 1, CLONE3), answer(NO | libc::ENOSYS as u32)]);
        let (clone, itself) = CLONE_AND_ITSELF;
        // Threads, no processes.
        all.extend([
            step(IS, 0, 4, clone),
            step(LOAD, 0, 0, FIRST),
            step(HAS, 1, 0, THREAD),
            refused,
            answer(YES),
        ]);
        for call in itself {
            all.extend([
                step(IS, 0, 5, call),
                step(LOAD, 0, 0, FIRST),
                step(IS, 2, 0, own),
                step(IS, 1, 0, 0),
                refused,
                answer(YES),
            ]);
        }
        all.push(answer(YES));
        all
    }

    pub fn filter() -> Result<(), String> {
        const SET_FILTER: u32 = 1;
        let all = steps(std::process::id());
        let program = Steps {
            count: all.len() as u16,
            first: all.as_ptr(),
        };
        // SAFETY: the kernel copies the steps before it is back.
        let set = unsafe { libc::syscall(libc::SYS_seccomp, SET_FILTER, 0u32, &program) };
        done("a filter of system calls", set as i64).map(|_| ())
    }

    #[cfg(all(test, target_arch = "x86_64"))]
    mod tests {
        use super::*;

        /// What the filter says to a call, as the kernel reads it.
        fn says(call: u32, first: u32) -> u32 {
            let all = steps(77);
            let (mut at, mut word) = (0, 0);
            loop {
                let s = all[at];
                at += 1;
                let mut jump = |is: bool| at += usize::from(if is { s.yes } else { s.no });
                match s.code {
                    LOAD => {
                        word = match s.k {
                            CALL => call,
                            PROCESSOR => ARCH,
                            _ => first,
                        }
                    }
                    IS => jump(word == s.k),
                    IS_AT_LEAST => jump(word >= s.k),
                    HAS => jump(word & s.k != 0),
                    _ => return s.k,
                }
            }
        }

        /// Against the numbers of the crate for the C library.
        #[test]
        fn the_numbers_are_those_of_the_system() {
            let known = [
                libc::SYS_socket,
                libc::SYS_connect,
                libc::SYS_socketpair,
                libc::SYS_fork,
                libc::SYS_vfork,
                libc::SYS_execve,
                libc::SYS_execveat,
                libc::SYS_kill,
                libc::SYS_tkill,
                libc::SYS_ptrace,
                libc::SYS_shmget,
                libc::SYS_truncate,
                libc::SYS_chmod,
                libc::SYS_chown,
                libc::SYS_utimensat,
                libc::SYS_fchmodat,
                libc::SYS_setxattr,
                libc::SYS_mount,
                libc::SYS_unshare,
                libc::SYS_keyctl,
                libc::SYS_bpf,
                libc::SYS_process_vm_readv,
                libc::SYS_io_uring_setup,
                libc::SYS_pidfd_open,
            ];
            for call in known {
                assert_eq!(says(call as u32, 0), NO | libc::EPERM as u32, "{call}");
            }
            assert_eq!(libc::SYS_clone3 as u32, CLONE3);
            let (clone, itself) = CLONE_AND_ITSELF;
            assert_eq!(libc::SYS_clone as u32, clone);
            let own = [libc::SYS_tgkill as u32, libc::SYS_prlimit64 as u32];
            assert_eq!(own, itself);
        }

        #[test]
        fn each_call_gets_its_answer() {
            let refused = NO | libc::EPERM as u32;
            for call in [41, 42, 57, 59, 62, 76, 101, 425, 469, 0x4000_0000 + 41] {
                assert_eq!(says(call, 0), refused, "{call}");
            }
            // read, write, mmap, futex, getrandom.
            for call in [0, 1, 9, 202, 318] {
                assert_eq!(says(call, 0), YES, "{call}");
            }
            assert_eq!(says(CLONE3, 0), NO | libc::ENOSYS as u32);
            assert_eq!(says(56, libc::CLONE_THREAD as u32 | 0x100), YES);
            assert_eq!(says(56, libc::SIGCHLD as u32), refused);
            for call in [234, 302] {
                assert_eq!(says(call, 77), YES);
                assert_eq!(says(call, 0), YES);
                assert_eq!(says(call, 78), refused);
            }
        }
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! The closed room of Windows, closed by the program that starts the worker:
//! an app container without a single capability, so without the files of the
//! user, opted out of what is open to all containers, so without a socket, and
//! a job object that ends it with the program and limits memory, time and the
//! number of processes to one. No rights of an administrator are needed.
//!
//! Two things outside have to let the container in, for as long as it is
//! there: the folder of the job, and the file of our own program, which it
//! has to read to start. A note beside the folder says so while the room is
//! there, so that the next start can take back what a program that was ended
//! by force left ([`clean`]).

use std::ffi::{c_void, OsStr, OsString};
use std::fs::{File, OpenOptions};
use std::io::{self, Read as _, Write as _};
use std::mem::{size_of, size_of_val};
use std::os::windows::ffi::OsStrExt as _;
use std::os::windows::fs::OpenOptionsExt as _;
use std::os::windows::io::{AsRawHandle as _, FromRawHandle as _, OwnedHandle};
use std::path::{Path, PathBuf};
use std::ptr::{from_mut, from_ref, null, null_mut};
use std::sync::{Mutex, PoisonError};

use windows_sys::Win32::Foundation::{
    LocalFree, SetHandleInformation, HANDLE, HANDLE_FLAG_INHERIT,
};
use windows_sys::Win32::Security::Authorization::{
    ConvertSidToStringSidW, ConvertStringSecurityDescriptorToSecurityDescriptorW,
    GetNamedSecurityInfoW, SetEntriesInAclW, SetNamedSecurityInfoW, ACCESS_MODE, EXPLICIT_ACCESS_W,
    GRANT_ACCESS, REVOKE_ACCESS, SDDL_REVISION_1, SE_FILE_OBJECT, TRUSTEE_IS_SID,
    TRUSTEE_IS_UNKNOWN, TRUSTEE_W,
};
use windows_sys::Win32::Security::Isolation::{
    CreateAppContainerProfile, DeleteAppContainerProfile, DeriveAppContainerSidFromAppContainerName,
};
use windows_sys::Win32::Security::{
    FreeSid, GetSecurityDescriptorDacl, GetSecurityDescriptorSacl, GetTokenInformation,
    TokenIsAppContainer, ACL, DACL_SECURITY_INFORMATION, LABEL_SECURITY_INFORMATION,
    NO_INHERITANCE, PROTECTED_DACL_SECURITY_INFORMATION, PSID, SECURITY_CAPABILITIES, TOKEN_QUERY,
};
use windows_sys::Win32::System::JobObjects::{
    CreateJobObjectW, JobObjectBasicUIRestrictions, JobObjectExtendedLimitInformation,
    SetInformationJobObject, JOBOBJECT_BASIC_UI_RESTRICTIONS, JOBOBJECT_EXTENDED_LIMIT_INFORMATION,
    JOB_OBJECT_LIMIT_ACTIVE_PROCESS, JOB_OBJECT_LIMIT_JOB_TIME, JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE,
    JOB_OBJECT_LIMIT_PROCESS_MEMORY,
};
use windows_sys::Win32::System::Pipes::CreatePipe;
use windows_sys::Win32::System::Threading::{
    CreateProcessW, DeleteProcThreadAttributeList, GetCurrentProcess, GetExitCodeProcess,
    InitializeProcThreadAttributeList, OpenProcessToken, TerminateProcess,
    UpdateProcThreadAttribute, WaitForSingleObject, BELOW_NORMAL_PRIORITY_CLASS,
    CREATE_UNICODE_ENVIRONMENT, DETACHED_PROCESS, EXTENDED_STARTUPINFO_PRESENT,
    PROCESS_INFORMATION, PROC_THREAD_ATTRIBUTE_ALL_APPLICATION_PACKAGES_POLICY,
    PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY, PROC_THREAD_ATTRIBUTE_HANDLE_LIST,
    PROC_THREAD_ATTRIBUTE_JOB_LIST, PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES,
    STARTF_USESTDHANDLES, STARTUPINFOEXW,
};

#[path = "windows_socket.rs"]
mod socket;

use super::{surroundings, Room};
use crate::process::ending::Ending;
use crate::process::folder;
use crate::process::started::{Process, Started};

/// May read and run a file: `FILE_GENERIC_READ | FILE_GENERIC_EXECUTE`.
const READ_AND_RUN: u32 = 0x0012_00a9;
/// `PROCESS_CREATION_CHILD_PROCESS_RESTRICTED`.
const NO_CHILDREN: u32 = 1;
/// `PROCESS_CREATION_ALL_APPLICATION_PACKAGES_OPT_OUT`.
const NOTHING_COMMON: u32 = 1;
/// All of `JOB_OBJECT_UILIMIT_*`: clipboard, desktops, settings, log-off.
const NO_DESKTOP: u32 = 0xff;
/// The end of the name of a note; before it stands the name of the folder.
const NOTE: &str = ".room";
/// The code a worker ends with that was ended from here.
const ENDED: u32 = 1;

/// Changes of the rights of our program are read, changed and written: one
/// after the other.
static RIGHTS: Mutex<()> = Mutex::new(());

fn wide(text: &OsStr) -> Vec<u16> {
    text.encode_wide().chain([0]).collect()
}

fn is_done(outcome: i32) -> io::Result<()> {
    match outcome {
        0 => Err(io::Error::last_os_error()),
        _ => Ok(()),
    }
}

/// For calls that give their error back.
fn is_zero(outcome: u32) -> io::Result<()> {
    match outcome {
        0 => Ok(()),
        code => Err(io::Error::from_raw_os_error(code as i32)),
    }
}

/// Memory the system gave, to be given back.
struct Lent(*mut c_void);

impl Drop for Lent {
    fn drop(&mut self) {
        // SAFETY: only what `LocalFree` takes back is put in here; nothing at
        // all is no fault.
        unsafe { LocalFree(self.0) };
    }
}

pub fn is_offered() -> Result<(), String> {
    // Every Windows that runs this program has it.
    Ok(())
}

/// The program looks at nothing: the limit of the job object holds.
pub fn memory_of(_: u32) -> Option<u64> {
    None
}

/// From this variable the system works out where the folder of a container is,
/// and starts nothing in one without it (error 203).
const PLACE: &str = "LOCALAPPDATA";

/// The worker makes sure that it is inside before it reads its job. There is
/// no second thread yet.
pub fn enter(_: &Room, folder: &Path) -> Result<(), String> {
    let mut token: HANDLE = null_mut();
    let mut inside = 0u32;
    let mut size = 0u32;
    // SAFETY: the token is that of this process and closed below; the answer
    // is one number, whose size is told.
    let asked = unsafe {
        is_done(OpenProcessToken(
            GetCurrentProcess(),
            TOKEN_QUERY,
            &mut token,
        ))
        .and_then(|()| {
            let _own = OwnedHandle::from_raw_handle(token);
            is_done(GetTokenInformation(
                token,
                TokenIsAppContainer,
                from_mut(&mut inside).cast(),
                size_of::<u32>() as u32,
                &mut size,
            ))
        })
    };
    asked.map_err(|e| e.to_string())?;
    match inside {
        0 => return Err("it was started outside of its room".into()),
        _ => {}
    }
    // Decision: the worker looks itself whether it is refused a socket, before
    // it reads a byte of somebody else. A Windows that lets it make one gets
    // no such work, whatever the program that started it believes.
    socket::are_refused()?;
    // The system put a folder below [`PLACE`] there that nobody made.
    for name in ["TEMP", "TMP", PLACE] {
        std::env::set_var(name, folder);
    }
    Ok(())
}

/// Lets the container read and run `program`, or takes that away again.
/// Nobody else's rights change.
fn change_program(sid: PSID, program: &Path, how: ACCESS_MODE) -> io::Result<()> {
    let _one = RIGHTS.lock().unwrap_or_else(PoisonError::into_inner);
    let path = wide(program.as_os_str());
    let (mut old, mut new): (*mut ACL, *mut ACL) = (null_mut(), null_mut());
    let mut all = null_mut();
    // SAFETY: the old list lies in `all`, the new one is one of its own;
    // both are given back after they were used.
    unsafe {
        is_zero(GetNamedSecurityInfoW(
            path.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            &mut old,
            null_mut(),
            &mut all,
        ))?;
        let _all = Lent(all);
        if old.is_null() {
            // Open to everybody: a list would close it.
            return Ok(());
        }
        let entry = EXPLICIT_ACCESS_W {
            grfAccessPermissions: READ_AND_RUN,
            grfAccessMode: how,
            grfInheritance: NO_INHERITANCE,
            Trustee: TRUSTEE_W {
                TrusteeForm: TRUSTEE_IS_SID,
                TrusteeType: TRUSTEE_IS_UNKNOWN,
                ptstrName: sid.cast(),
                ..Default::default()
            },
        };
        is_zero(SetEntriesInAclW(1, &entry, old, &mut new))?;
        let _new = Lent(new.cast());
        is_zero(SetNamedSecurityInfoW(
            path.as_ptr(),
            SE_FILE_OBJECT,
            DACL_SECURITY_INFORMATION,
            null_mut(),
            null_mut(),
            new,
            null(),
        ))
    }
}

/// Opens a file that nobody else has open, nor can while it is.
fn alone() -> OpenOptions {
    let mut how = OpenOptions::new();
    how.share_mode(0);
    how
}

/// Where the note of the job in `folder` is: beside it, where its worker
/// cannot write.
fn note_of(folder: &Path) -> Option<PathBuf> {
    let name = folder.file_name()?.to_str()?;
    Some(folder.with_file_name(format!("{name}{NOTE}")))
}

/// Takes back what rooms left whose program was ended by force: the entry at
/// the program file, the container and the folder of the job. A room that is
/// in use holds its note, and is left alone.
pub fn clean(base: &Path) {
    let Ok(entries) = std::fs::read_dir(base) else {
        return;
    };
    for note in entries.flatten().map(|e| e.path()) {
        let name = note.file_name().and_then(|n| n.to_str());
        let name = name.and_then(|n| n.strip_suffix(NOTE));
        if let Some(name) = name.filter(|n| folder::is_name(n)) {
            clean_one(&note, name);
        }
    }
}

fn clean_one(note: &Path, name: &str) {
    let Ok(mut open) = alone().read(true).open(note) else {
        return;
    };
    let mut program = String::new();
    if open.read_to_string(&mut program).is_err() {
        return;
    }
    let of = wide(OsStr::new(name));
    let mut sid: PSID = null_mut();
    // SAFETY: a text that ends with 0 and a place for the answer, which is
    // given back below. It follows from the name alone, whether the container
    // is there or not.
    unsafe {
        if DeriveAppContainerSidFromAppContainerName(of.as_ptr(), &mut sid) < 0 {
            return;
        }
        // An entry of this one container is all that can go here.
        let there = !program.is_empty() && Path::new(&program).is_file();
        let closed = !there || change_program(sid, Path::new(&program), REVOKE_ACCESS).is_ok();
        FreeSid(sid);
        if DeleteAppContainerProfile(of.as_ptr()) < 0 || !closed {
            // The next start tries again.
            return;
        }
    }
    folder::remove(&note.with_file_name(name));
    drop(open);
    let _ = std::fs::remove_file(note);
}

/// The room of one job; gone when dropped, which is after the worker's end.
pub struct Walls {
    room: Room,
    /// Of the container: that of the folder of the job, so no two are one.
    name: Vec<u16>,
    sid: PSID,
    /// The program that was opened to it.
    opened: Mutex<Option<PathBuf>>,
    /// The note, open as long as the room is there, so that nobody else can
    /// open it, and where it is.
    note: Mutex<Option<File>>,
    note_at: PathBuf,
}

impl Walls {
    pub fn make(room: &Room, folder: &Path) -> io::Result<Walls> {
        let name = folder.file_name().map(wide);
        let name = name.ok_or_else(|| io::Error::other("a folder without a name"))?;
        let note_at = note_of(folder).ok_or_else(|| io::Error::other("a folder without a name"))?;
        // Before there is anything it would have to tell of.
        let note = alone().write(true).create_new(true).open(&note_at)?;
        let shown = wide(OsStr::new("Computation for another computer"));
        let mut sid: PSID = null_mut();
        // SAFETY: texts that end with 0, no capability, a place for the answer.
        let made = unsafe {
            CreateAppContainerProfile(
                name.as_ptr(),
                shown.as_ptr(),
                shown.as_ptr(),
                null(),
                0,
                &mut sid,
            )
        };
        if made < 0 {
            drop(note);
            let _ = std::fs::remove_file(&note_at);
            return Err(io::Error::from_raw_os_error(made & 0xffff));
        }
        let walls = Walls {
            room: *room,
            name,
            sid,
            opened: Mutex::new(None),
            note: Mutex::new(Some(note)),
            note_at,
        };
        walls.open_folder(folder)?;
        Ok(walls)
    }

    /// The folder of the job is there for its owner, the system and the
    /// container, for nobody else; what is made in it follows.
    fn open_folder(&self, folder: &Path) -> io::Result<()> {
        let mut text = null_mut();
        // SAFETY: the name of the container is valid; the text is given back.
        unsafe { is_done(ConvertSidToStringSidW(self.sid, &mut text))? };
        let _text = Lent(text.cast());
        // SAFETY: a text of the system that ends with 0.
        let sid = unsafe {
            let length = (0..).take_while(|i| *text.add(*i) != 0).count();
            String::from_utf16_lossy(std::slice::from_raw_parts(text, length))
        };
        // Full rights for the owner and the system; read, write and delete for
        // the container. The label lets a process of low integrity write.
        let rights = format!(
            "D:P(A;OICI;FA;;;OW)(A;OICI;FA;;;SY)(A;OICI;0x1301bf;;;{sid})S:(ML;OICI;NW;;;LW)"
        );
        let rights = wide(OsStr::new(&rights));
        let mut all = null_mut();
        // SAFETY: a text that ends with 0; what it becomes is given back. Both
        // lists lie in it and are used before that.
        unsafe {
            is_done(ConvertStringSecurityDescriptorToSecurityDescriptorW(
                rights.as_ptr(),
                SDDL_REVISION_1,
                &mut all,
                null_mut(),
            ))?;
            let _all = Lent(all);
            let (mut there, mut usual) = (0, 0);
            let (mut who, mut label): (*mut ACL, *mut ACL) = (null_mut(), null_mut());
            is_done(GetSecurityDescriptorDacl(
                all, &mut there, &mut who, &mut usual,
            ))?;
            is_done(GetSecurityDescriptorSacl(
                all, &mut there, &mut label, &mut usual,
            ))?;
            let path = wide(folder.as_os_str());
            is_zero(SetNamedSecurityInfoW(
                path.as_ptr(),
                SE_FILE_OBJECT,
                DACL_SECURITY_INFORMATION
                    | PROTECTED_DACL_SECURITY_INFORMATION
                    | LABEL_SECURITY_INFORMATION,
                null_mut(),
                null_mut(),
                who,
                label,
            ))
        }
    }

    /// Writes down which program is opened, before it is.
    fn notes(&self, program: &OsStr) -> io::Result<()> {
        let mut note = self.note.lock().unwrap_or_else(PoisonError::into_inner);
        match (note.as_mut(), program.to_str()) {
            (Some(note), Some(program)) => {
                note.write_all(program.as_bytes())?;
                note.sync_all()
            }
            _ => Err(io::Error::other("the path of the program is no text")),
        }
    }

    /// The object that ends what is in it with the last handle to it, which
    /// this program has alone.
    fn limits(&self) -> io::Result<OwnedHandle> {
        let mut all = JOBOBJECT_EXTENDED_LIMIT_INFORMATION::default();
        all.BasicLimitInformation.LimitFlags = JOB_OBJECT_LIMIT_KILL_ON_JOB_CLOSE
            | JOB_OBJECT_LIMIT_ACTIVE_PROCESS
            | JOB_OBJECT_LIMIT_PROCESS_MEMORY
            | JOB_OBJECT_LIMIT_JOB_TIME;
        all.BasicLimitInformation.ActiveProcessLimit = 1;
        // In steps of 100 ns.
        let time = self.room.processor().saturating_mul(10_000_000);
        all.BasicLimitInformation.PerJobUserTimeLimit = i64::try_from(time).unwrap_or(i64::MAX);
        all.ProcessMemoryLimit = usize::try_from(self.room.memory).unwrap_or(usize::MAX);
        let desktop = JOBOBJECT_BASIC_UI_RESTRICTIONS {
            UIRestrictionsClass: NO_DESKTOP,
        };
        // SAFETY: a new object without a name, closed by its owner; both
        // structures are those of the questions, with their sizes.
        unsafe {
            let job = CreateJobObjectW(null(), null());
            if job.is_null() {
                return Err(io::Error::last_os_error());
            }
            let own = OwnedHandle::from_raw_handle(job);
            is_done(SetInformationJobObject(
                job,
                JobObjectExtendedLimitInformation,
                from_ref(&all).cast(),
                size_of_val(&all) as u32,
            ))?;
            is_done(SetInformationJobObject(
                job,
                JobObjectBasicUIRestrictions,
                from_ref(&desktop).cast(),
                size_of_val(&desktop) as u32,
            ))?;
            Ok(own)
        }
    }

    pub fn start(&self, program: &OsStr, args: &[OsString], folder: &Path) -> io::Result<Started> {
        // Where programs are installed for all, every container may read them
        // and we may change nothing: then this fails and need not succeed.
        self.notes(program)?;
        if change_program(self.sid, Path::new(program), GRANT_ACCESS).is_ok() {
            let mut opened = self.opened.lock().unwrap_or_else(PoisonError::into_inner);
            *opened = Some(program.into());
        }
        let job = self.limits()?;
        let (its_input, input) = pipe()?;
        let (output, its_output) = pipe()?;
        let (errors, its_errors) = pipe()?;
        let ends = [&its_input, &its_output, &its_errors].map(|h| h.as_raw_handle());

        let inside = SECURITY_CAPABILITIES {
            AppContainerSid: self.sid,
            ..Default::default()
        };
        let own_job = job.as_raw_handle();
        let mut more = Attributes::new(5)?;
        // SAFETY: what each points to lives until the process is made.
        unsafe {
            more.add(PROC_THREAD_ATTRIBUTE_SECURITY_CAPABILITIES, &inside)?;
            // Decision: a container alone is not enough. The device of all
            // sockets is open to every container, and only the firewall stands
            // behind it: datagrams to a group were seen to get past it. Without
            // the rights all containers share, the kernel refuses the socket
            // itself, and most services of the system with it. A Windows older
            // than this attribute (1703) starts no worker.
            more.add(
                PROC_THREAD_ATTRIBUTE_ALL_APPLICATION_PACKAGES_POLICY,
                &NOTHING_COMMON,
            )?;
            more.add(PROC_THREAD_ATTRIBUTE_HANDLE_LIST, &ends)?;
            more.add(PROC_THREAD_ATTRIBUTE_JOB_LIST, &own_job)?;
            more.add(PROC_THREAD_ATTRIBUTE_CHILD_PROCESS_POLICY, &NO_CHILDREN)?;
        }
        let mut how = STARTUPINFOEXW::default();
        how.StartupInfo.cb = size_of::<STARTUPINFOEXW>() as u32;
        how.StartupInfo.dwFlags = STARTF_USESTDHANDLES;
        how.StartupInfo.hStdInput = ends[0];
        how.StartupInfo.hStdOutput = ends[1];
        how.StartupInfo.hStdError = ends[2];
        how.lpAttributeList = more.list();

        let mut line = Vec::new();
        quote(program, &mut line);
        for arg in args {
            line.push(u16::from(b' '));
            quote(arg, &mut line);
        }
        line.push(0);
        // The folder of the job, which it knows anyway: the real place holds
        // the name of the user and is nothing to it.
        let mut known = surroundings(folder);
        known.push((PLACE.into(), folder.into()));
        let known = block(known);
        let (path, at) = (wide(program), wide(folder.as_os_str()));
        let mut made = PROCESS_INFORMATION::default();
        // SAFETY: all texts end with 0 and the block with two; the handles
        // are open; the longer structure is announced by its size and flag.
        unsafe {
            for end in ends {
                is_done(SetHandleInformation(
                    end,
                    HANDLE_FLAG_INHERIT,
                    HANDLE_FLAG_INHERIT,
                ))?;
            }
            is_done(CreateProcessW(
                path.as_ptr(),
                line.as_mut_ptr(),
                null(),
                null(),
                1,
                EXTENDED_STARTUPINFO_PRESENT
                    | CREATE_UNICODE_ENVIRONMENT
                    | DETACHED_PROCESS
                    | BELOW_NORMAL_PRIORITY_CLASS,
                known.as_ptr().cast(),
                at.as_ptr(),
                from_ref(&how).cast(),
                &mut made,
            ))?;
            drop(OwnedHandle::from_raw_handle(made.hThread));
        }
        let walled = Walled {
            // SAFETY: the handle is new and this is its one owner.
            process: unsafe { OwnedHandle::from_raw_handle(made.hProcess) },
            _job: job,
            id: made.dwProcessId,
        };
        Ok(Started {
            process: Process::Walled(walled),
            input: Box::new(File::from(input)),
            output: Box::new(File::from(output)),
            errors: Box::new(File::from(errors)),
        })
    }
}

impl Drop for Walls {
    fn drop(&mut self) {
        let opened = self
            .opened
            .get_mut()
            .unwrap_or_else(PoisonError::into_inner);
        if let Some(program) = opened.take() {
            let _ = change_program(self.sid, &program, REVOKE_ACCESS);
        }
        // SAFETY: made in `make`, and no process is in it any more. Its own
        // folder, which the system made, goes with it.
        unsafe {
            DeleteAppContainerProfile(self.name.as_ptr());
            FreeSid(self.sid);
        }
        // The last: until here it tells of what is still there.
        let note = self.note.get_mut().unwrap_or_else(PoisonError::into_inner);
        drop(note.take());
        let _ = std::fs::remove_file(&self.note_at);
    }
}

/// A pipe: the end that is read, the end that is written.
fn pipe() -> io::Result<(OwnedHandle, OwnedHandle)> {
    let (mut read, mut write): (HANDLE, HANDLE) = (null_mut(), null_mut());
    // SAFETY: places for two handles, each of which gets one owner.
    unsafe {
        is_done(CreatePipe(&mut read, &mut write, null(), 0))?;
        Ok((
            OwnedHandle::from_raw_handle(read),
            OwnedHandle::from_raw_handle(write),
        ))
    }
}

/// What a process is told at its start beyond the usual.
struct Attributes(Vec<usize>);

impl Attributes {
    fn new(count: u32) -> io::Result<Attributes> {
        let mut size = 0;
        // SAFETY: the first call only says the size, the second gets it, in
        // words so that it lies as the system wants it.
        unsafe {
            InitializeProcThreadAttributeList(null_mut(), count, 0, &mut size);
            let mut own = vec![0usize; size.div_ceil(size_of::<usize>()).max(1)];
            is_done(InitializeProcThreadAttributeList(
                own.as_mut_ptr().cast(),
                count,
                0,
                &mut size,
            ))?;
            Ok(Attributes(own))
        }
    }

    fn list(&mut self) -> *mut c_void {
        self.0.as_mut_ptr().cast()
    }

    /// # Safety
    /// `value` is what `which` wants, and lives until the process is made.
    unsafe fn add<T>(&mut self, which: u32, value: &T) -> io::Result<()> {
        is_done(UpdateProcThreadAttribute(
            self.list(),
            0,
            which as usize,
            from_ref(value).cast(),
            size_of::<T>(),
            null_mut(),
            null(),
        ))
    }
}

impl Drop for Attributes {
    fn drop(&mut self) {
        // SAFETY: made in `new`.
        unsafe { DeleteProcThreadAttributeList(self.list()) };
    }
}

/// `arg` so that the other side reads it as one argument: quotes and the
/// strokes before them get a stroke each.
fn quote(arg: &OsStr, line: &mut Vec<u16>) {
    const QUOTE: u16 = b'"' as u16;
    const STROKE: u16 = b'\\' as u16;
    line.push(QUOTE);
    let mut strokes = 0;
    for c in arg.encode_wide() {
        match c {
            STROKE => strokes += 1,
            QUOTE => {
                line.extend(std::iter::repeat_n(STROKE, strokes + 1));
                strokes = 0;
            }
            _ => strokes = 0,
        }
        line.push(c);
    }
    line.extend(std::iter::repeat_n(STROKE, strokes));
    line.push(QUOTE);
}

/// `NAME=value` one after the other, by name, each with a 0 and one more at
/// the end.
fn block(mut all: Vec<(OsString, OsString)>) -> Vec<u16> {
    all.sort_by_key(|(name, _)| name.to_string_lossy().to_uppercase());
    let mut out = Vec::new();
    for (name, value) in all {
        out.extend(name.encode_wide());
        out.push(u16::from(b'='));
        out.extend(value.encode_wide());
        out.push(0);
    }
    out.push(0);
    out
}

/// A process in a room.
pub struct Walled {
    process: OwnedHandle,
    /// Closing it ends the process, also when this program is ended.
    _job: OwnedHandle,
    id: u32,
}

impl Walled {
    pub fn id(&self) -> u32 {
        self.id
    }

    /// How it ended, once it did.
    pub fn ended(&self) -> Option<Ending> {
        self.wait(0).then(|| {
            let mut code = 0;
            // SAFETY: the handle is open.
            unsafe { GetExitCodeProcess(self.process.as_raw_handle(), &mut code) };
            Ending {
                code: Some(code as i32),
                signal: None,
            }
        })
    }

    fn wait(&self, milliseconds: u32) -> bool {
        // SAFETY: the handle is open.
        unsafe { WaitForSingleObject(self.process.as_raw_handle(), milliseconds) == 0 }
    }

    pub fn end(&mut self) {
        // SAFETY: the handle is open.
        unsafe { TerminateProcess(self.process.as_raw_handle(), ENDED) };
        self.wait(u32::MAX);
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn arguments_arrive_as_they_are() {
        let quoted = |arg: &str| {
            let mut line = Vec::new();
            quote(OsStr::new(arg), &mut line);
            String::from_utf16(&line).unwrap()
        };
        assert_eq!(quoted("a b"), r#""a b""#);
        assert_eq!(quoted(r"C:\a\"), r#""C:\a\\""#);
        assert_eq!(quoted(r#"a\"b"#), r#""a\\\"b""#);
        assert_eq!(quoted(""), r#""""#);
    }

    /// How often `program` is open to some container.
    fn entries(program: &Path) -> usize {
        let out = std::process::Command::new("icacls").arg(program).output();
        let out = String::from_utf8_lossy(&out.unwrap().stdout).into_owned();
        // By its number, or by the name of the job.
        out.matches("S-1-15-2-").count() + out.matches("kangal-job-").count()
    }

    #[test]
    fn what_a_program_ended_by_force_left_is_cleaned() {
        let base = std::env::temp_dir().join(format!("room-left-{}", std::process::id()));
        std::fs::create_dir_all(&base).unwrap();
        // A file of the test stands for the program.
        let program = base.join("program.exe");
        std::fs::write(&program, b"MZ").unwrap();
        let room = Room {
            memory: 1 << 30,
            time: std::time::Duration::from_secs(1),
            threads: 1,
        };
        let job = folder::JobFolder::create(&base).unwrap();
        let place = job.path().to_owned();
        let walls = Walls::make(&room, &place).unwrap();
        walls.notes(program.as_os_str()).unwrap();
        let before = entries(&program);
        change_program(walls.sid, &program, GRANT_ACCESS).unwrap();
        assert_eq!(entries(&program), before + 1);
        // In use: nothing happens.
        clean(&base);
        let note = note_of(&place).unwrap();
        assert!(note.exists() && place.is_dir());
        assert_eq!(entries(&program), before + 1);
        // Ended by force: the system closes the note, nobody cleans.
        drop(walls.note.lock().unwrap().take());
        std::mem::forget(walls);
        std::mem::forget(job);
        clean(&base);
        assert!(!note.exists() && !place.exists());
        assert_eq!(entries(&program), before);
        std::fs::remove_dir_all(&base).unwrap();
    }

    #[test]
    fn the_surroundings_are_one_block() {
        let all = vec![("b".into(), "2".into()), ("A".into(), "1".into())];
        assert_eq!(String::from_utf16(&block(all)).unwrap(), "A=1\0b=2\0\0");
    }
}

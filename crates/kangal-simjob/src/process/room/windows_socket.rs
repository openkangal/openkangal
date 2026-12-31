// SPDX-License-Identifier: AGPL-3.0-or-later
//! Does the system give this process a socket? Asked of the kernel, as
//! code that has taken over a worker would, not through the network library,
//! which may refuse for reasons of its own. The tries of `tests/room.rs` ask
//! the same way.

use std::ptr::null_mut;

/// `STATUS_ACCESS_DENIED`.
const DENIED: i32 = 0xC000_0022_u32 as i32;
/// `GENERIC_READ | GENERIC_WRITE | SYNCHRONIZE`.
const READ_AND_WRITE: u32 = 0xC010_0000;
/// `OBJ_CASE_INSENSITIVE`.
const ANY_CASE: u32 = 0x40;
/// `FILE_SHARE_READ | FILE_SHARE_WRITE`.
const SHARED: u32 = 3;
/// `FILE_OPEN_IF`.
const OPEN_OR_MAKE: u32 = 3;

#[repr(C)]
struct Text {
    bytes: u16,
    room: u16,
    start: *const u16,
}

#[repr(C)]
struct Named {
    size: u32,
    root: *mut std::ffi::c_void,
    name: *const Text,
    how: u32,
    rights: *const std::ffi::c_void,
    quality: *const std::ffi::c_void,
}

#[link(name = "ntdll")]
extern "system" {
    fn NtCreateFile(
        handle: *mut *mut std::ffi::c_void,
        access: u32,
        named: *const Named,
        outcome: *mut [usize; 2],
        size: *const i64,
        attributes: u32,
        share: u32,
        what: u32,
        options: u32,
        more: *const u8,
        more_bytes: u32,
    ) -> i32;
    fn NtClose(handle: *mut std::ffi::c_void) -> i32;
}

/// What the network library hands over with a new socket: the entry
/// `AfdOpenPacketXX` with a datagram socket of IPv4.
fn packet() -> Vec<u8> {
    const NAME: &[u8] = b"AfdOpenPacketXX";
    // Without a connection and by messages; group 0; IPv4, datagrams, UDP; no
    // name of a transport.
    let numbers = [0x11u32, 0, 2, 2, 17, 0, 0, 0];
    let value: Vec<u8> = numbers.iter().flat_map(|n| n.to_le_bytes()).collect();
    let mut out = vec![0, 0, 0, 0, 0, NAME.len() as u8];
    out.extend((value.len() as u16).to_le_bytes());
    out.extend(NAME);
    out.push(0);
    out.extend(value);
    out
}

/// `Ok`: it was refused for want of rights. Else in words what happened:
/// also a refusal for any other reason, which would prove nothing.
pub fn are_refused() -> Result<(), String> {
    let name: Vec<u16> = r"\Device\Afd\Endpoint".encode_utf16().collect();
    let bytes = (2 * name.len()) as u16;
    let text = Text {
        bytes,
        room: bytes,
        start: name.as_ptr(),
    };
    let named = Named {
        size: std::mem::size_of::<Named>() as u32,
        root: null_mut(),
        name: &text,
        how: ANY_CASE,
        rights: null_mut(),
        quality: null_mut(),
    };
    let packet = packet();
    let (mut handle, mut outcome) = (null_mut(), [0; 2]);
    // SAFETY: the structures are those of the call and live through it; the
    // packet is told with its length; a handle that is given is closed.
    let status = unsafe {
        let status = NtCreateFile(
            &mut handle,
            READ_AND_WRITE,
            &named,
            &mut outcome,
            null_mut(),
            0,
            SHARED,
            OPEN_OR_MAKE,
            0,
            packet.as_ptr(),
            packet.len() as u32,
        );
        if status >= 0 {
            NtClose(handle);
        }
        status
    };
    match status {
        DENIED => Ok(()),
        0.. => Err("it can make a socket there".into()),
        other => Err(format!(
            "whether it can make a socket is not known ({other:#010x})"
        )),
    }
}

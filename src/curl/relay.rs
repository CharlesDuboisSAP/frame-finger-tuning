//! Hand off successful submissions locally. SteamVR may suppress background
//! action handles during Dashboard even while the driver is producing bones.
use super::Hand;
use std::{os::unix::net::UnixDatagram, sync::Mutex};
static SOCKET: Mutex<Option<UnixDatagram>> = Mutex::new(None);
extern "C" {
    fn getuid() -> u32;
    fn clock_gettime(clock: i32, ts: *mut [i64; 2]) -> i32;
}

// Called only on the existing 500 ms housekeeping tick. No filesystem
// access, allocation or blocking lock on SteamVR's skeleton callback.
pub fn refresh() {
    let Ok(mut slot) = SOCKET.try_lock() else {
        return;
    };
    if slot.is_some() {
        return;
    }
    let path = format!("/run/user/{}/framecurl-v1.sock", unsafe { getuid() });
    if !std::path::Path::new(&path).exists() {
        return;
    }
    let Ok(sock) = UnixDatagram::unbound() else {
        return;
    };
    if sock.set_nonblocking(true).is_ok() && sock.connect(path).is_ok() {
        *slot = Some(sock);
    }
}

pub fn publish(side: usize, mode: u8, bones: &Hand) {
    let Ok(mut slot) = SOCKET.try_lock() else {
        return;
    };
    let Some(sock) = slot.as_ref() else { return };
    let mut stamp = [0i64; 2];
    if unsafe { clock_gettime(1, &mut stamp) } != 0 {
        return;
    }
    let ns = stamp[0] * 1_000_000_000 + stamp[1];
    let mut frame = [0u8; 1008];
    frame[..8].copy_from_slice(&ns.to_le_bytes());
    frame[8] = mode;
    frame[9] = side as u8;
    // Hand is 31 repr(C) bones of eight f32 values, without padding.
    const _: () = assert!(std::mem::size_of::<Hand>() == 992);
    frame[16..]
        .copy_from_slice(unsafe { std::slice::from_raw_parts(bones.as_ptr().cast::<u8>(), 992) });
    if let Err(e) = sock.send(&frame) {
        if e.kind() != std::io::ErrorKind::WouldBlock {
            *slot = None;
        }
    }
}

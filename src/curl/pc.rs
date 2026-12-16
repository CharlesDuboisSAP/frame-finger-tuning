//! PC companion for Steam Link. Operates only as a vrpathreg OpenVR driver.
mod compat;
#[allow(dead_code)]
mod filter;
static VERIFIED: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
use filter::{valid, Bone, Hand};
use std::{
    ffi::{c_char, c_void, CStr},
    fs,
    path::PathBuf,
    ptr,
    sync::{
        atomic::{AtomicU32, AtomicU64, AtomicUsize, Ordering::*},
        Mutex, OnceLock,
    },
    time::Instant,
};
type P = *mut c_void;
type S = *const c_char;
type Update = unsafe extern "C" fn(P, u64, i32, *const Bone, u32) -> i32;
#[repr(C)]
struct Input005 {
    boolean: usize,
    update_bool: usize,
    scalar: usize,
    update_scalar: usize,
    haptic: usize,
    create_skeleton: usize,
    update_skeleton: AtomicUsize,
}
#[repr(C)]
struct Props {
    read: unsafe extern "C" fn(P, u64, *mut Read, u32) -> i32,
    write: usize,
    err: usize,
    container: unsafe extern "C" fn(P, u32) -> u64,
}
#[repr(C)]
struct Read {
    key: i32,
    buf: P,
    size: u32,
    tag: u32,
    needed: u32,
    err: i32,
}
#[repr(C)]
struct Context {
    get: unsafe extern "C" fn(P, S, *mut i32) -> P,
}

#[repr(C)]
struct Provider {
    init: unsafe extern "C" fn(P, P) -> i32,
    cleanup: unsafe extern "C" fn(P),
    versions: extern "C" fn(P) -> *const S,
    frame: unsafe extern "C" fn(P),
    block: extern "C" fn(P) -> bool,
    enter: extern "C" fn(P),
    leave: extern "C" fn(P),
}

unsafe fn table<'a, T>(p: P) -> &'a T {
    &**p.cast::<*const T>()
}
unsafe fn name_matches(props: P, container: u64, key: i32, expected: &[u8]) -> bool {
    let mut buf = [0u8; 96];
    let mut r = Read {
        key,
        buf: buf.as_mut_ptr().cast(),
        size: 96,
        tag: 5,
        needed: 0,
        err: -1,
    };
    (table::<Props>(props).read)(props, container, &mut r, 1) == 0
        && r.err == 0
        && r.tag == 5
        && buf.starts_with(expected)
}

use std::net::UdpSocket;
#[link(name = "kernel32")]
extern "system" {
    fn VirtualProtect(p: P, size: usize, access: u32, previous: *mut u32) -> i32;
    fn VirtualQuery(p: P, info: *mut Page, len: usize) -> usize;
    fn GetModuleHandleW(name: *const u16) -> P;
}
#[repr(C)]
#[derive(Default)]
struct Page {
    base: usize,
    allocation: usize,
    original: u32,
    part: u32,
    length: usize,
    state: u32,
    access: u32,
    kind: u32,
}
#[link(name = "bcrypt")]
extern "system" {
    fn BCryptOpenAlgorithmProvider(
        p: *mut P,
        name: *const u16,
        impl_name: *const u16,
        flags: u32,
    ) -> i32;
    fn BCryptHash(
        p: P,
        key: P,
        keylen: u32,
        bytes: *const u8,
        size: u32,
        digest: *mut u8,
        n: u32,
    ) -> i32;
    fn BCryptCloseAlgorithmProvider(p: P, flags: u32) -> i32;
}
fn hash(p: &std::path::Path) -> String {
    let Ok(data) = fs::read(p) else {
        return String::new();
    };
    unsafe {
        let mut alg = ptr::null_mut();
        let name: Vec<u16> = "SHA256\0".encode_utf16().collect();
        if BCryptOpenAlgorithmProvider(&mut alg, name.as_ptr(), ptr::null(), 0) != 0 {
            return String::new();
        }
        let mut digest = [0u8; 32];
        let rc = BCryptHash(
            alg,
            ptr::null_mut(),
            0,
            data.as_ptr(),
            data.len() as u32,
            digest.as_mut_ptr(),
            32,
        );
        BCryptCloseAlgorithmProvider(alg, 0);
        if rc != 0 {
            return String::new();
        }
        digest.iter().map(|v| format!("{v:02x}")).collect()
    }
}
fn supported() -> bool {
    let Ok(server) = std::env::current_exe() else {
        return false;
    };
    let Some(root) = server.ancestors().nth(3) else {
        return false;
    };
    compat::verified(
        &hash(&server),
        &hash(&root.join("drivers/vrlink/bin/win64/driver_vrlink.dll")),
        false,
    )
}
fn dir() -> PathBuf {
    PathBuf::from(std::env::var_os("LOCALAPPDATA").unwrap_or_default()).join("FrameCurlLink")
}
fn report(s: &str) {
    let warn = if VERIFIED.load(Relaxed) {
        String::new()
    } else {
        compat::warning()
    };
    let _ = fs::write(
        dir().join("status.txt"),
        format!("pid={} {s} {warn}\n", std::process::id()),
    );
}
static PREV: OnceLock<Update> = OnceLock::new();
static API: AtomicUsize = AtomicUsize::new(0);
static PROPS: AtomicUsize = AtomicUsize::new(0);
static IDS: [AtomicU32; 2] = [const { AtomicU32::new(64) }; 2];
static SEEN: AtomicU64 = AtomicU64::new(0);
static COUNT: [AtomicU64; 2] = [const { AtomicU64::new(0) }; 2];
static LAST_ID: AtomicU32 = AtomicU32::new(64);
struct Source {
    when: Instant,
    mode: u8,
    bones: Hand,
}
static POSE: [Mutex<Option<Source>>; 2] = [const { Mutex::new(None) }; 2];
struct Stream {
    socket: UdpSocket,
    last: Instant,
    packets: u64,
    mode: u8,
    flags: u8,
}
static STREAM: Mutex<Option<Stream>> = Mutex::new(None);
unsafe extern "C" fn pose(this: P, h: u64, range: i32, bones: *const Bone, n: u32) -> i32 {
    let Some(&original) = PREV.get() else {
        return 1;
    };
    let pass = || original(this, h, range, bones, n);
    if range != 1 || n != 31 || bones.is_null() || !bones.is_aligned() {
        return pass();
    }
    SEEN.fetch_add(1, Relaxed);
    let id = (h >> 32) as u32;
    LAST_ID.store(id, Relaxed);
    if !(1..64).contains(&id) {
        return pass();
    }
    let Some(s) = IDS.iter().position(|x| x.load(Acquire) == id) else {
        return pass();
    };
    let Ok(lock) = POSE[s].try_lock() else {
        return pass();
    };
    let Some(src) = lock.as_ref().filter(|v| v.when.elapsed().as_millis() < 110) else {
        drop(lock);
        return pass();
    };
    let mut out = *bones.cast::<Hand>();
    for j in 0..5 {
        let enabled = match j {
            0 => src.mode & 8 != 0,
            1 | 2 => src.mode & 3 != 0,
            _ => src.mode & 4 != 0,
        };
        if enabled {
            let start = if j == 0 { 2 } else { 1 + 5 * j };
            let end = 6 + 5 * j;
            out[start..end].copy_from_slice(&src.bones[start..end]);
            out[26 + j] = src.bones[26 + j];
        }
    }
    drop(lock);
    let rc = original(this, h, range, out.as_ptr(), n);
    if rc == 0 {
        COUNT[s].fetch_add(1, Relaxed);
    }
    rc
}
// The verified SteamVR input table's data slot is the only writable location.
unsafe fn connect(api: &Input005, attach: bool) -> bool {
    let field = &api.update_skeleton;
    let slot = ptr::from_ref(field) as P;
    let saved = field.load(Acquire);
    let ours = pose as *const () as usize;
    let mut page = Page::default();
    let mut code = Page::default();
    let owner = GetModuleHandleW(ptr::null()) as usize;
    if VirtualQuery(slot, &mut page, std::mem::size_of::<Page>()) == 0
        || page.allocation != owner
        || page.access != 2
    {
        return false;
    }
    let next = if attach {
        if VirtualQuery(saved as P, &mut code, std::mem::size_of::<Page>()) == 0
            || code.allocation != owner
            || code.access != 32
        {
            return false;
        }
        if PREV
            .set(std::mem::transmute::<usize, Update>(saved))
            .is_err()
        {
            return false;
        }
        ours
    } else {
        if saved != ours {
            return false;
        }
        let Some(&f) = PREV.get() else { return false };
        f as usize
    };
    let mut old = 0;
    if VirtualProtect(slot, 8, 4, &mut old) == 0 {
        return false;
    }
    let ok = field.compare_exchange(saved, next, AcqRel, Acquire).is_ok();
    let mut unused = 0;
    if VirtualProtect(slot, 8, old, &mut unused) == 0 {
        if ok {
            let _ = field.compare_exchange(next, saved, AcqRel, Acquire);
        }
        VirtualProtect(slot, 8, old, &mut unused);
        return false;
    }
    ok
}
unsafe extern "C" fn init(_: P, ctx: P) -> i32 {
    VERIFIED.store(supported(), Release);
    if ctx.is_null() {
        report("missing-context");
        return 0;
    }
    let get = |name: &CStr| {
        let mut err = 0;
        let p = (table::<Context>(ctx).get)(ctx, name.as_ptr(), &mut err);
        if err == 0 {
            p
        } else {
            ptr::null_mut()
        }
    };
    let props = get(c"IVRProperties_001");
    let input = get(c"IVRDriverInput_005");
    if props.is_null() || input.is_null() {
        report("unsupported-api");
        return 0;
    }
    let Ok(socket) = UdpSocket::bind("127.0.0.1:0") else {
        report("socket-error");
        return 0;
    };
    if socket.set_nonblocking(true).is_err() {
        return 0;
    }
    let Ok(addr) = socket.local_addr() else {
        return 0;
    };
    let api = table::<Input005>(input);
    if !connect(api, true) {
        report("unsupported-layout");
        return 0;
    }
    API.store(ptr::from_ref(api) as usize, Release);
    PROPS.store(props as usize, Release);
    if let Ok(mut stream) = STREAM.lock() {
        *stream = Some(Stream {
            socket,
            last: Instant::now(),
            packets: 0,
            mode: 0,
            flags: 0,
        });
    }
    let _ = fs::write(dir().join("port.txt"), addr.port().to_string());
    report("ready");
    0
}
unsafe extern "C" fn frame(_: P) {
    let Ok(mut s) = STREAM.try_lock() else { return };
    let Some(s) = s.as_mut() else { return };
    let mut buf = [0u8; 1993];
    for _ in 0..16 {
        let Ok((n, addr)) = s.socket.recv_from(&mut buf) else {
            break;
        };
        if !addr.ip().is_loopback()
            || n != 1992
            || &buf[..4] != b"FC01"
            || buf[4] > 14
            || buf[4] & 3 == 3
            || buf[5] > 3
        {
            continue;
        }
        s.flags = buf[5];
        s.mode = buf[4];
        s.packets += 1;
        for (i, p) in POSE.iter().enumerate() {
            let Ok(mut lock) = p.try_lock() else { continue };
            let bones = buf
                .as_ptr()
                .add(8 + i * 992)
                .cast::<Hand>()
                .read_unaligned();
            *lock = if s.mode != 0 && s.flags & (1 << i) != 0 && valid(&bones) {
                Some(Source {
                    when: Instant::now(),
                    mode: s.mode,
                    bones,
                })
            } else {
                None
            };
        }
    }
    if s.last.elapsed().as_millis() < 750 {
        return;
    }
    s.last = Instant::now();
    let p = PROPS.load(Acquire) as P;
    if p.is_null() {
        return;
    }
    let mut ids = [64; 2];
    for i in 1..64 {
        let c = (table::<Props>(p).container)(p, i);
        if c == 0 || !name_matches(p, c, 7000, b"frame_controller\0") {
            continue;
        }
        if name_matches(p, c, 1001, b"Roy_Left\0") {
            ids[0] = i
        }
        if name_matches(p, c, 1001, b"Roy_Right\0") {
            ids[1] = i
        }
    }
    for j in 0..2 {
        IDS[j].store(ids[j], Release);
    }
    let active = POSE.each_ref().map(|x| {
        x.try_lock().ok().is_some_and(|p| {
            p.as_ref()
                .is_some_and(|t| t.when.elapsed().as_millis() < 110)
        })
    });
    report(&format!("ready devices={ids:?} active={active:?} packets={} mode={} hands={} seen={} id={} submitted={:?}",s.packets,s.mode,s.flags,SEEN.load(Relaxed),LAST_ID.load(Relaxed),COUNT.each_ref().map(|x|x.load(Relaxed))));
}
unsafe extern "C" fn cleanup(_: P) {
    PROPS.store(0, Release);
    for v in &IDS {
        v.store(64, Release);
    }
    let api = API.swap(0, AcqRel) as *const Input005;
    if !api.is_null() {
        let _ = connect(&*api, false);
    }
    if let Ok(mut s) = STREAM.lock() {
        *s = None;
    }
    let _ = fs::remove_file(dir().join("port.txt"));
    report("stopped");
}
extern "C" fn block(_: P) -> bool {
    false
}
extern "C" fn noop(_: P) {}
const PROVIDER: &CStr = c"IServerTrackedDeviceProvider_004";
static mut VERSIONS: [S; 3] = [
    c"ITrackedDeviceServerDriver_005".as_ptr(),
    PROVIDER.as_ptr(),
    ptr::null(),
];
extern "C" fn versions(_: P) -> *const S {
    ptr::addr_of!(VERSIONS).cast()
}
static VTABLE: Provider = Provider {
    init,
    cleanup,
    versions,
    frame,
    block,
    enter: noop,
    leave: noop,
};
static INSTANCE: &Provider = &VTABLE;
#[no_mangle]
pub unsafe extern "C" fn HmdDriverFactory(name: S, err: *mut i32) -> P {
    let yes = !name.is_null() && CStr::from_ptr(name) == PROVIDER;
    if !err.is_null() {
        *err = if yes { 0 } else { 105 }
    }
    if yes {
        ptr::addr_of!(INSTANCE) as P
    } else {
        ptr::null_mut()
    }
}

//! Steam Frame, validated on SteamVR 2.19.7. In-process OpenVR add-on, loaded by vrpathreg.
mod channels;
mod compat;
mod filter;
mod poses;
mod separation;
mod thumb;
static REF: OnceLock<[Hand; 4]> = OnceLock::new();
static MODE: AtomicU32 = AtomicU32::new(0);
static SESSION: AtomicU64 = AtomicU64::new(0);
static CLOCK: OnceLock<Instant> = OnceLock::new();
fn ms() -> u64 {
    CLOCK.get_or_init(Instant::now).elapsed().as_millis() as u64 + 1
}
#[cfg_attr(not(test), no_mangle)]
pub extern "C" fn framecurl_live(active: bool) {
    if active {
        SESSION.store(ms() + 650, Release);
    } else if SESSION.swap(0, AcqRel) != 0 {
        thumb::clear(0);
        thumb::clear(1);
        channels::reset();
    }
}
fn get_refs() -> Option<[Hand; 4]> {
    let b = fs::read(home().join("reference.bin")).ok()?;
    if b.len() != std::mem::size_of::<[Hand; 4]>() {
        return None;
    }
    let h = unsafe { b.as_ptr().cast::<[Hand; 4]>().read_unaligned() };
    (h.iter().all(valid) && (0..2).all(|s| filter::angle(h[s * 2][8], h[s * 2 + 1][8]) > 65.))
        .then_some(h)
}
use filter::{advance, valid, Bone, Hand};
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
const SERVER: &str = "/opt/steamvr/bin/linuxarm64/vrserver";
const CV: &str = "/opt/steamvr/drivers/cv/bin/linuxarm64/driver_cv.so";
extern "C" {
    fn SHA256(p: *const u8, n: usize, out: *mut u8) -> *mut u8;
    fn getpagesize() -> i32;
    fn mprotect(addr: P, len: usize, prot: i32) -> i32;
}
fn hash_file(path: &str) -> String {
    let Ok(bytes) = fs::read(path) else {
        return String::new();
    };
    let mut digest = [0u8; 32];
    if unsafe { SHA256(bytes.as_ptr(), bytes.len(), digest.as_mut_ptr()) }.is_null() {
        return String::new();
    }
    digest
        .iter()
        .map(|b| format!("{b:02x}"))
        .collect::<String>()
}
fn home() -> PathBuf {
    std::env::var_os("HOME")
        .map(PathBuf::from)
        .unwrap_or_default()
        .join(".local/share/frame-finger-release/state/settings-ui")
}
fn report(s: &str) {
    let p = home();
    if fs::write(
        p.join("curl-status.tmp"),
        format!("pid={} {s}\n", std::process::id()),
    )
    .is_ok()
    {
        let _ = fs::rename(p.join("curl-status.tmp"), p.join("curl-status.txt"));
    }
}
static ORIG: OnceLock<Update> = OnceLock::new();
static API: AtomicUsize = AtomicUsize::new(0);
static PROPS: AtomicUsize = AtomicUsize::new(0);
static LEFT: AtomicU32 = AtomicU32::new(64);
static RIGHT: AtomicU32 = AtomicU32::new(64);
static SPEED: AtomicU32 = AtomicU32::new(0);
static CALLS: AtomicU64 = AtomicU64::new(0);
// Only successful submissions for the matching live controller advance this counter.
#[cfg_attr(not(test), no_mangle)]
pub extern "C" fn framecurl_observations(id: u32) -> u64 {
    if id == 0 || id >= 64 || SESSION.load(Acquire) <= ms() {
        return 0;
    }
    if id == LEFT.load(Acquire) {
        COUNTS[0].load(Acquire)
    } else if id == RIGHT.load(Acquire) {
        COUNTS[1].load(Acquire)
    } else {
        0
    }
}
static COUNTS: [AtomicU64; 6] = [const { AtomicU64::new(0) }; 6];
static LARGEST: [AtomicU32; 4] = [const { AtomicU32::new(0) }; 4];
struct History {
    when: Instant,
    handle: u64,
    hand: Hand,
    raw: Hand,
}
static CACHE: [Mutex<Option<History>>; 2] = [const { Mutex::new(None) }; 2];
fn thumb_settings(txt: &str) -> Option<[(f32, f32); 2]> {
    let mut it = txt.split_whitespace();
    if it.next()? != "FRAME_THUMB_1" {
        return None;
    }
    let mut pair = [(0., 1.); 2];
    for v in &mut pair {
        let enabled = it.next()?.parse::<u32>().ok()?;
        let low = it.next()?.parse::<u32>().ok()?;
        let high = it.next()?.parse::<u32>().ok()?;
        if enabled > 1 || low > 900 || !(250..=1000).contains(&high) || high < low + 50 {
            return None;
        }
        if enabled == 1 {
            *v = (low as f32 / 1000., high as f32 / 1000.);
        }
    }
    it.next().is_none().then_some(pair)
}
#[cfg_attr(not(test), no_mangle)]
pub unsafe extern "C" fn framecurl_levels(out: *mut i32, len: u32) {
    if out.is_null() || len != 62 {
        return;
    }
    let dest = std::slice::from_raw_parts_mut(out, 62);
    if ms() >= LOAD_THUMB.load(Relaxed) {
        LOAD_THUMB.store(ms() + 80, Relaxed);
        apply_thumbs([LEFT.load(Acquire), RIGHT.load(Acquire)]);
    }
    dest.fill(-1);
    if SESSION.load(Acquire) <= ms() || REF.get().is_none() {
        return;
    }
    let mode = MODE.load(Acquire);
    for (side, id) in [LEFT.load(Acquire), RIGHT.load(Acquire)]
        .into_iter()
        .enumerate()
    {
        if id >= 64 {
            continue;
        }
        let level = channels::levels(id as usize, mode);
        for j in 0..2 {
            dest[44 + side * 2 + j] = level.before[j]
                .map(|v| (v * 1000.).round() as i32)
                .unwrap_or(-1);
        }
        dest[48 + side * 4..52 + side * 4].copy_from_slice(&level.windows);
        dest[56 + side] = level.policy;
        dest[58 + 2 * side..60 + 2 * side].copy_from_slice(&level.thresholds);
        dest[side * 16] = level.source as i32;
        for j in 0..3 {
            dest[32 + 4 * side + j] = (level.zones[j] * 1000.).round() as i32;
        }
        if level.target[0].is_some() {
            if let Some(p) = thumb::location(side, level.signal, level.contact, false) {
                dest[35 + side * 4] = 500 + (p.lateral * 10.).round() as i32;
                dest[40 + side] = 500 + (p.forward * 10.).round() as i32;
                dest[42 + side] = (p.contact * 1000.).round() as i32;
            }
        }
        for j in 0..5 {
            for (k, v) in [level.raw[j], level.mapped[j], level.target[j]]
                .into_iter()
                .enumerate()
            {
                dest[side * 16 + 1 + j * 3 + k] =
                    v.map(|x| (x * 1000.).round() as i32).unwrap_or(-1);
            }
        }
    }
}
#[cfg(test)]
mod calibration_tests {
    #[test]
    fn thumb_settings_roundtrip() {
        use super::thumb_settings;
        assert_eq!(
            thumb_settings("FRAME_THUMB_1 1 100 800 0 250 900"),
            Some([(0.1, 0.8), (0., 1.)])
        );
        for bad in [
            "",
            "FRAME_THUMB_1 1 400 430 0 0 1000",
            "FRAME_THUMB_1 1 0 1000 3 0 1000",
            "FRAME_THUMB_1 0 0 1000 1 0 900 junk",
        ] {
            assert!(thumb_settings(bad).is_none());
        }
    }
}
fn apply_thumbs(ids: [u32; 2]) {
    separation::update(ids);
    thumb::update(
        fs::read_to_string(home().join("thumb-space.txt"))
            .ok()
            .as_deref(),
    );
    let cfg = fs::read_to_string(home().join("thumb-calibration.txt"))
        .ok()
        .and_then(|v| thumb_settings(&v))
        .unwrap_or([(0., 1.); 2]);
    for (side, id) in ids.iter().enumerate() {
        channels::framecurl_window(*id, 0, cfg[side].0, cfg[side].1);
    }
}
static LOAD_THUMB: AtomicU64 = AtomicU64::new(0);
static NEXT: Mutex<Option<Instant>> = Mutex::new(None);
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
#[cfg_attr(not(test), no_mangle)]
pub unsafe extern "C" fn framecurl_frame() {
    let now = Instant::now();
    {
        let Ok(mut next) = NEXT.try_lock() else {
            return;
        };
        if next.is_some_and(|n| now < n) {
            return;
        }
        *next = Some(now + std::time::Duration::from_millis(500));
    }
    let p = PROPS.load(Acquire) as P;
    if p.is_null() {
        return;
    }
    let mut ids = [64; 2];
    for i in 1..64 {
        if ids.iter().all(|v| *v < 64) {
            break;
        }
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
    for (side, old) in [LEFT.load(Acquire), RIGHT.load(Acquire)]
        .into_iter()
        .enumerate()
    {
        if old != ids[side] {
            thumb::clear(side);
        }
    }
    apply_thumbs(ids);
    LEFT.store(ids[0], Release);
    RIGHT.store(ids[1], Release);
    let mode = fs::read_to_string(home().join("curl-mode.txt"))
        .unwrap_or_default()
        .trim()
        .parse::<u32>()
        .unwrap_or(0);
    let mode = if mode <= 14 && mode & 3 != 3 { mode } else { 0 };
    if REF.get().is_none() {
        if let Some(poses) = get_refs() {
            let _ = REF.set(poses);
        }
    }
    let speed = if mode == 0 || REF.get().is_none() {
        0
    } else {
        490
    };
    if mode & 8 == 0 {
        thumb::clear(0);
        thumb::clear(1);
    }
    MODE.store(mode, Release);
    SPEED.store(speed, Release);
    let cnt = COUNTS.each_ref().map(|v| v.load(Relaxed));
    let peak = LARGEST.each_ref().map(|v| v.load(Relaxed));
    let active = API.load(Acquire) as *const Input005;
    let linked = !active.is_null()
        && (*active).update_skeleton.load(Acquire) == smooth as *const () as usize;
    let live = SESSION.load(Acquire) > ms();
    let caps = ids.map(channels::status);
    let thumb = ids.map(|i| {
        if i < 64 {
            channels::levels(i as usize, 8).raw[0].unwrap_or(-1.)
        } else {
            -1.
        }
    });
    let to_pct = |v: f32| {
        if v < 0. {
            -1
        } else {
            (100. * v).round() as i32
        }
    };
    let ready = linked && live && REF.get().is_some();
    let s = home();
    let _ = fs::write(
        s.join("thumb.tmp"),
        format!(
            "{} {} {} {}\n",
            ready as i32,
            to_pct(thumb[0]),
            to_pct(thumb[1]),
            mode
        ),
    );
    let _ = fs::rename(s.join("thumb.tmp"), s.join("thumb.txt"));
    report(&format!("mode={mode} live={live} left_caps=[{}] right_caps=[{}] linked={linked} speed={speed} left={} right={} calls={} frames_L_R={} {} adjusted_LI_LM_RI_RM={} {} {} {} peak_tenths_raw_out_L_R={} {} {} {}",caps[0],caps[1],ids[0],ids[1],CALLS.load(Relaxed),cnt[0],cnt[1],cnt[2],cnt[3],cnt[4],cnt[5],peak[0],peak[1],peak[2],peak[3]));
}
unsafe extern "C" fn smooth(this: P, h: u64, range: i32, bones: *const Bone, n: u32) -> i32 {
    let Some(&orig) = ORIG.get() else { return 1 };
    CALLS.fetch_add(1, Relaxed);
    let pass = || orig(this, h, range, bones, n);
    let id = (h >> 32) as u32;
    let speed = SPEED.load(Acquire);
    if SESSION.load(Acquire) <= ms()
        || range != 1
        || n != 31
        || id == 0
        || id >= 64
        || speed == 0
        || bones.is_null()
        || !bones.is_aligned()
    {
        return pass();
    }
    let side = if id == LEFT.load(Acquire) {
        0
    } else if id == RIGHT.load(Acquire) {
        1
    } else {
        return pass();
    };
    let Ok(mut slot) = CACHE[side].try_lock() else {
        return pass();
    };
    let raw = &*bones.cast::<Hand>();
    if !valid(raw) {
        *slot = None;
        drop(slot);
        return pass();
    }
    let now = Instant::now();
    let mut output = *raw;
    let Some(reference) = REF.get() else {
        drop(slot);
        return pass();
    };
    let level = channels::levels(id as usize, MODE.load(Acquire));
    let target = level.target;
    if target[0].is_none()
        || !slot.as_ref().is_some_and(|s| {
            s.handle == h && now.saturating_duration_since(s.when).as_secs_f32() < 1.
        })
    {
        thumb::clear(side);
    }
    if target.iter().all(Option::is_none) {
        *slot = None;
        drop(slot);
        return pass();
    }
    poses::pose(
        &mut output,
        &reference[side * 2],
        &reference[side * 2 + 1],
        target,
    );
    if target[0].is_some() {
        if let Some(p) = thumb::location(side, level.signal, level.contact, true) {
            thumb::apply(&mut output, p);
        }
    }
    if let Some(old) = slot.as_ref().filter(|s| s.handle == h) {
        let dt = now.saturating_duration_since(old.when).as_secs_f32();
        let (filtered, _) = advance(&old.hand, &output, dt, speed as f32);
        output = filtered;
        for (j, base) in [6, 11].into_iter().enumerate() {
            if target[j + 1].is_none() {
                output[base..base + 5].copy_from_slice(&raw[base..base + 5]);
                output[27 + j] = raw[27 + j];
            }
        }
        if dt < 0.09 {
            for (finger, start, end) in [(0, 2, 6), (3, 16, 21), (4, 21, 26)] {
                if target[finger].is_some() {
                    let t = if finger == 0 && MODE.load(Acquire) & 8 != 0 {
                        thumb::follow(dt, level.contact)
                    } else {
                        1. - (-dt / 0.024).exp()
                    };
                    for i in (start..end).chain(std::iter::once(26 + finger)) {
                        output[i] = filter::blend(old.hand[i], output[i], t);
                    }
                }
            }
        }
        for j in 0..2 {
            if target[j + 1].is_some() {
                COUNTS[2 + side * 2 + j].fetch_add(1, Relaxed);
            }
        }
        if dt < 0.03 {
            for i in [7, 8, 9, 12, 13, 14] {
                LARGEST[side * 2]
                    .fetch_max((filter::angle(old.raw[i], raw[i]) * 10.) as u32, Relaxed);
                LARGEST[side * 2 + 1].fetch_max(
                    (filter::angle(old.hand[i], output[i]) * 10.) as u32,
                    Relaxed,
                );
            }
        }
    }
    *slot = Some(History {
        when: now,
        handle: h,
        hand: output,
        raw: *raw,
    });
    drop(slot);
    let rc = orig(this, h, range, output.as_ptr(), n);
    if rc == 0 {
        COUNTS[side].fetch_add(1, Relaxed);
    }
    rc
}
// Only the data entry for the SDK's UpdateSkeletonComponent in this verified build.
// Reject executable or shared data pages, other drivers' callbacks and changed owners.
fn owned(maps: &str, p: usize, perms: &str) -> bool {
    maps.lines().any(|l| {
        let mut parts = l.split_whitespace();
        let Some((a, b)) = parts.next().and_then(|s| s.split_once('-')) else {
            return false;
        };
        parts.next() == Some(perms)
            && parts.last() == Some(SERVER)
            && usize::from_str_radix(a, 16).is_ok_and(|v| p >= v)
            && usize::from_str_radix(b, 16).is_ok_and(|v| p < v)
    })
}
unsafe fn bind_skeleton(api: &Input005, install: bool) -> bool {
    let entry = &api.update_skeleton;
    let addr = ptr::from_ref(entry) as usize;
    let size = getpagesize() as usize;
    let Ok(maps) = fs::read_to_string("/proc/self/maps") else {
        return false;
    };
    if !size.is_power_of_two()
        || !owned(&maps, addr, "r--p")
        || !owned(&maps, api.create_skeleton, "r-xp")
    {
        return false;
    }
    let ours = smooth as *const () as usize;
    let current = entry.load(Acquire);
    let (expected, next) = if install {
        if !owned(&maps, current, "r-xp")
            || ORIG
                .set(std::mem::transmute::<usize, Update>(current))
                .is_err()
        {
            return false;
        }
        (current, ours)
    } else {
        let Some(&old) = ORIG.get() else { return false };
        (ours, old as usize)
    };
    let page = (addr & !(size - 1)) as P;
    if current != expected || mprotect(page, size, 3) != 0 {
        return false;
    }
    let changed = entry
        .compare_exchange(expected, next, AcqRel, Acquire)
        .is_ok();
    if mprotect(page, size, 1) != 0 {
        if changed {
            let _ = entry.compare_exchange(next, expected, AcqRel, Acquire);
        }
        let _ = mprotect(page, size, 1);
        return false;
    }
    changed
}
#[cfg_attr(not(test), no_mangle)]
pub unsafe extern "C" fn framecurl_init(ctx: P) -> i32 {
    if ctx.is_null()
        || fs::read_link("/proc/self/exe").ok().as_deref() != Some(std::path::Path::new(SERVER))
    {
        report("inactive unsupported-build");
        return 0;
    }
    let version = if compat::verified(&hash_file(SERVER), &hash_file(CV), true) {
        String::new()
    } else {
        compat::warning()
    };
    let _ = fs::write(home().join("version-warning.txt"), version);
    let get = |s: &CStr| {
        let mut e = 0;
        let p = (table::<Context>(ctx).get)(ctx, s.as_ptr(), &mut e);
        if e == 0 {
            p
        } else {
            ptr::null_mut()
        }
    };
    let p = get(c"IVRProperties_001");
    let driver = get(c"IVRDriverInput_005");
    if p.is_null() || driver.is_null() {
        report("inactive missing-api");
        return 0;
    }
    let api = table::<Input005>(driver);
    if !bind_skeleton(api, true) {
        report("inactive incompatible-interface");
        return 0;
    }
    API.store(ptr::from_ref(api) as usize, Release);
    PROPS.store(p as usize, Release);
    report("waiting for controllers");
    0
}
#[cfg_attr(not(test), no_mangle)]
pub unsafe extern "C" fn framecurl_cleanup() {
    SPEED.store(0, Release);
    PROPS.store(0, Release);
    let p = API.swap(0, AcqRel) as *const Input005;
    if !p.is_null() {
        let _ = bind_skeleton(&*p, false);
    }
    report("stopped");
}

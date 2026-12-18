use super::*;
const PATHS: [&[u8]; 15] = [
    b"/input/capsense/trigger",
    b"/input/capsense/grip",
    b"/input/capsense/ring",
    b"/input/capsense/pinky",
    b"/input/capsense/thumbrest",
    b"/input/capsense/thumbstick",
    b"/input/capsense/a",
    b"/input/capsense/b",
    b"/input/capsense/x",
    b"/input/capsense/y",
    b"/input/capsense/dpad",
    b"/input/capsense/menu",
    b"/input/capsense/system",
    b"/input/trigger/value",
    b"/input/grip/value",
];
pub const N: usize = PATHS.len();
struct Channel {
    handle: AtomicU64,
    value: AtomicU32,
    levels: AtomicU64,
}
impl Channel {
    const fn fresh() -> Self {
        Self {
            handle: AtomicU64::new(0),
            value: AtomicU32::new(u32::MAX),
            levels: AtomicU64::new(0),
        }
    }
}
static BANK: [[Channel; N]; 64] = [const { [const { Channel::fresh() }; N] }; 64];
#[cfg_attr(not(test), no_mangle)]
pub unsafe extern "C" fn framecurl_register(id: u32, h: u64, path: S) {
    if id == 0 || id >= 64 || (h >> 32) != id as u64 || path.is_null() {
        return;
    }
    let name = CStr::from_ptr(path).to_bytes();
    if let Some(k) = PATHS.iter().position(|v| *v == name) {
        let ch = &BANK[id as usize][k];
        if ch.handle.load(Acquire) != h {
            ch.value.store(u32::MAX, Relaxed);
            ch.levels.store(0, Relaxed);
            ch.handle.store(h, Release);
        }
    }
}
#[cfg_attr(not(test), no_mangle)]
pub extern "C" fn framecurl_sample(h: u64, v: f32) {
    let id = (h >> 32) as usize;
    if h != 0 && id > 0 && id < 64 && (0.0..=1.0).contains(&v) {
        if let Some(ch) = BANK[id].iter().find(|ch| ch.handle.load(Acquire) == h) {
            ch.value.store(v.to_bits(), Release);
            ch.levels
                .fetch_or(1u64 << ((v * 63.).round() as u32).min(63), Relaxed);
        }
    }
}
pub fn clear_device(id: u32) {
    let Some(bank) = BANK.get(id as usize) else {
        return;
    };
    for ch in bank {
        ch.handle.store(0, Release);
        ch.value.store(u32::MAX, Relaxed);
        ch.levels.store(0, Relaxed);
    }
    for v in &WINDOWS[id as usize] {
        v.store(0, Release);
    }
}
pub fn reset() {
    framecurl_compensation(false);
    for id in 0..64 {
        clear_device(id);
    }
}
pub fn read(id: usize) -> [Option<f32>; N] {
    std::array::from_fn(|i| {
        let v = f32::from_bits(BANK[id][i].value.load(Acquire));
        v.is_finite().then_some(v)
    })
}
pub fn status(id: u32) -> String {
    if id >= 64 {
        return "waiting".into();
    }
    let a = read(id as usize);
    (0..N)
        .filter(|&i| BANK[id as usize][i].handle.load(Acquire) != 0)
        .map(|i| {
            format!(
                "{}={:.3}/{}",
                std::str::from_utf8(PATHS[i])
                    .unwrap_or("")
                    .trim_start_matches("/input/")
                    .trim_start_matches("capsense/"),
                a[i].unwrap_or(-1.),
                BANK[id as usize][i].levels.load(Relaxed).count_ones()
            )
        })
        .collect::<Vec<_>>()
        .join(" ")
}
static WINDOWS: [[AtomicU64; 5]; 64] = [const { [const { AtomicU64::new(0) }; 5] }; 64];
static COMPENSATE: std::sync::atomic::AtomicBool = std::sync::atomic::AtomicBool::new(false);
#[cfg_attr(not(test), no_mangle)]
pub extern "C" fn framecurl_compensation(on: bool) {
    COMPENSATE.store(on, Release)
}
#[cfg_attr(not(test), no_mangle)]
pub extern "C" fn framecurl_window(id: u32, finger: u32, low: f32, high: f32) {
    if id == 0 || id >= 64 || finger >= 5 {
        return;
    }
    let bits = if low >= 0. && high <= 1. && high - low >= 0.04999 {
        ((low.to_bits() as u64) << 32) | high.to_bits() as u64
    } else {
        0
    };
    WINDOWS[id as usize][finger as usize].store(bits, Release)
}
fn calibrated(p: u64, c: f32) -> f32 {
    if p == 0 {
        return c;
    }
    let lo = f32::from_bits((p >> 32) as u32);
    let hi = f32::from_bits(p as u32);
    ((c - lo) / (hi - lo)).clamp(0., 1.)
}
pub struct Levels {
    pub before: [Option<f32>; 2],
    pub windows: [i32; 4],
    pub policy: i32,
    pub thresholds: [i32; 2],
    pub raw: [Option<f32>; 5],
    pub input: [Option<f32>; 5],
    pub mapped: [Option<f32>; 5],
    pub target: [Option<f32>; 5],
    pub source: usize,
    pub zones: [f32; 3],
    pub contact: f32,
    pub signal: [f32; 3],
}
pub fn levels(id: usize, mode: u32) -> Levels {
    from_input(id, mode, None)
}
pub fn from_input(id: usize, mode: u32, native: Option<[Option<f32>; 4]>) -> Levels {
    let a = read(id);
    let mode = native::effective(mode);
    let source = (4..=10)
        .filter(|&i| a[i].is_some())
        .max_by(|&x, &y| a[x].partial_cmp(&a[y]).unwrap_or(std::cmp::Ordering::Equal))
        .unwrap_or(0);
    let raw = [
        if source == 0 { None } else { a[source] },
        a[0],
        a[1],
        a[2],
        a[3],
    ];
    let mut input = raw;
    if let Some(values) = native {
        input[1..].copy_from_slice(&values);
    }
    let enabled = COMPENSATE.load(Acquire);
    let ranges = WINDOWS[id]
        .each_ref()
        .map(|v| if enabled { v.load(Acquire) } else { 0 });
    let mut mapped = std::array::from_fn(|j| input[j].map(|x| calibrated(ranges[j], x)));
    let before = [mapped[3], mapped[4]];
    let windows = std::array::from_fn(|j| {
        let v = ranges[3 + j / 2];
        if v == 0 {
            return -1;
        }
        let bits = if j % 2 == 0 {
            (v >> 32) as u32
        } else {
            v as u32
        };
        (f32::from_bits(bits) * 1000.).round() as i32
    });
    let (pair, policy, thresholds) =
        separation::apply(id, before, windows, mode & 4 != 0 && enabled);
    mapped[3..5].copy_from_slice(&pair);
    let mut target = [None; 5];
    if mode & 3 != 0 {
        for j in 0..2 {
            target[j + 1] =
                mapped[j + 1].map(|c| poses::value(c, a[j + 13].unwrap_or(0.), mode & 3 == 2));
        }
    }
    if mode & 4 != 0 {
        target[3] = mapped[3];
        target[4] = mapped[4];
    }
    let contact = mapped[0].unwrap_or(0.);
    if mode & 8 != 0 {
        // Use the calibrated thumb range exactly once, including light touch.
        target[0] = mapped[0];
    }
    Levels {
        contact,
        before,
        windows,
        policy,
        thresholds,
        raw,
        input,
        mapped,
        target,
        source,
        zones: crate::thumb::zones(&a),
        signal: crate::thumb::zones(&a).map(|x| calibrated(ranges[0], x)),
    }
}
#[cfg(test)]
pub fn targets(id: usize, mode: u32) -> [Option<f32>; 5] {
    levels(id, mode).target
}

#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn sides_and_modes() {
        let id = 32;
        let h = 32u64 << 32;
        for (i, (key, v)) in [
            (c"/input/capsense/trigger", 0.5),
            (c"/input/capsense/grip", 0.64),
            (c"/input/capsense/thumbrest", 0.38),
            (c"/input/capsense/thumbstick", 0.73),
            (c"/input/trigger/value", 1.),
            (c"/input/capsense/ring", 0.42),
        ]
        .into_iter()
        .enumerate()
        {
            unsafe {
                framecurl_register(id, h + i as u64 + 1, key.as_ptr());
            }
            framecurl_sample(h + i as u64 + 1, v);
        }
        assert_eq!(
            targets(32, 9),
            [Some(0.73), Some(0.5), Some(0.64), None, None]
        );
        assert_eq!(targets(32, 1)[0], None);
        assert_eq!(targets(32, 13)[3], Some(0.42));
        assert_eq!(targets(32, 0), [None; 5]);
        assert_eq!(targets(33, 9), [None; 5]);
        assert!((targets(32, 2)[1].unwrap() - 0.7).abs() < 0.0001);
        framecurl_sample(h + 1, f32::NAN);
        assert_eq!(targets(32, 9)[1], Some(0.5));
        framecurl_window(32, 0, 0.2, 0.9);
        framecurl_window(32, 1, 0.1, 1.0);
        framecurl_window(32, 2, 0.24, 0.74);
        framecurl_compensation(true);
        let x = levels(32, 13);
        let alt = from_input(
            32,
            14 | native::NATIVE,
            Some([Some(0.82), Some(0.4), Some(0.2), None]),
        );
        assert_eq!(alt.raw, x.raw);
        assert_eq!(alt.input[1], Some(0.82));
        assert!((alt.target[1].unwrap() - 0.8).abs() < 1e-5);
        assert_eq!(alt.target[4], None);
        assert_eq!(alt.target[0], x.target[0]);
        assert_eq!(alt.zones, x.zones);
        assert_eq!(alt.signal, x.signal);
        assert_eq!(alt.contact, x.contact);
        assert_eq!(alt.source, x.source);
        assert_eq!(x.source, 5);
        assert!((x.signal[1] - x.contact).abs() < 1e-6);
        assert_eq!(x.raw[0], Some(0.73));
        assert_eq!(x.mapped[0], x.target[0]);
        assert!((x.target[0].unwrap() - (0.73 - 0.2) / 0.7).abs() < 1e-6);
        assert!((x.target[1].unwrap() - 0.4 / 0.9).abs() < 1e-6);
        assert!((x.target[2].unwrap() - 0.8).abs() < 1e-6);
        assert!((targets(32, 2)[1].unwrap() - (0.6 * 0.4 / 0.9 + 0.4)).abs() < 1e-6);
        // Cover all three pads and both ends of a custom calibration window.
        for (key, path) in [
            (3, c"/input/capsense/thumbrest"),
            (4, c"/input/capsense/thumbstick"),
            (9, c"/input/capsense/a"),
        ] {
            unsafe {
                framecurl_register(id, h + key, path.as_ptr());
            }
            for k in [3, 4, 9] {
                framecurl_sample(h + k, 0.);
            }
            for n in 0..=1000 {
                let c = n as f32 / 1000.;
                framecurl_sample(h + key, c);
                let level = levels(32, 13);
                let expected = ((c - 0.2) / 0.7).clamp(0., 1.);
                assert!((level.target[0].unwrap() - expected).abs() < 1e-6);
                assert_eq!(level.target[0], level.mapped[0]);
                assert_eq!(level.contact, level.target[0].unwrap());
            }
        }
        framecurl_sample(h + 9, 0.);
        framecurl_sample(h + 4, 0.73);
        framecurl_window(32, 0, 0.8, 1.0);
        assert_eq!(targets(32, 9)[0], Some(0.));
        framecurl_window(32, 0, 0.05, 0.65);
        assert_eq!(targets(32, 9)[0], Some(1.));
        framecurl_window(32, 0, 0.3, 0.3);
        assert_eq!(targets(32, 9)[0], Some(0.73));
        framecurl_compensation(false);
        assert_eq!(targets(32, 1)[1], Some(0.5));
        unsafe {
            framecurl_register(id, h + 7, c"/input/capsense/pinky".as_ptr());
        }
        framecurl_window(id, 3, 0.1, 0.9);
        framecurl_window(id, 4, 0.1, 0.9);
        framecurl_sample(h + 6, 0.9);
        framecurl_sample(h + 7, 0.3);
        framecurl_compensation(true);
        let v = levels(32, 13);
        assert!((v.before[1].unwrap() - 0.25).abs() < 1e-6);
        assert_eq!(v.target[4], v.before[1]);
        for (lo, hi) in [(0., 1.), (0.25, 1.), (0.20, 0.80), (0.26, 0.94)] {
            for finger in 3..=4 {
                framecurl_window(id, finger, lo, hi);
                for n in 0..=100 {
                    let raw = n as f32 / 100.;
                    framecurl_sample(h + finger as u64 + 3, raw);
                    let level = levels(32, 13);
                    assert_eq!(level.raw[finger as usize], Some(raw));
                    assert!(
                        (level.target[finger as usize].unwrap()
                            - ((raw - lo) / (hi - lo)).clamp(0., 1.))
                        .abs()
                            < 1e-6
                    );
                    assert_eq!(level.thresholds, [-1, -1]);
                }
            }
        }
        framecurl_sample(h + 7, 0.3);
        assert_eq!(v.policy, 1);
        assert_eq!(v.target[3..], v.mapped[3..]);
        assert_eq!(levels(32, 9).policy, 0);
        framecurl_compensation(false);
        assert_eq!(targets(32, 13)[4], Some(0.3));
        reset();
        assert_eq!(targets(32, 9), [None; 5]);
    }
}

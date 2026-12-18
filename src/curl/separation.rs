//! Post-calibration correction for ring and pinky. No I/O in the skeleton callback.
use super::*;
const SIMPLE: u64 = 1;
static POLICY: [AtomicU64; 64] = [const { AtomicU64::new(SIMPLE) }; 64];
fn pack(v: &[i32]) -> u64 {
    v.iter().fold(0, |acc, &x| (acc << 10) | x as u64)
}
fn parse(text: &str) -> Option<[u64; 2]> {
    let mut words = text.split_whitespace();
    if !matches!(words.next()?, "FRAME_SEPARATION_1" | "FRAME_SEPARATION_2") {
        return None;
    }
    let mut out = [0; 2];
    for slot in &mut out {
        let saved = words.next()?;
        let mut v = [0i32; 7];
        for x in &mut v {
            *x = words.next()?.parse().ok()?;
        }
        let [kind, r, p, lo, hi, lo2, hi2] = v;
        if !matches!(saved, "0" | "1")
            || (kind == 2 && saved != "1")
            || !(0..=2).contains(&kind)
            || ![r, p].iter().all(|x| (0..=600).contains(x))
            || ![(lo, hi), (lo2, hi2)].iter().all(|&(a, b)| {
                a >= 0
                    && b <= 1000
                    && b >= 50
                    && a <= b - 50
                    && b - a >= if kind == 2 { 200 } else { 50 }
            })
        {
            return None;
        }
        *slot = pack(&v[1..]) << 2 | kind as u64;
    }
    words.next().is_none().then_some(out)
}
pub fn update(ids: [u32; 2]) {
    let policies = match fs::read_to_string(home().join("finger-separation.txt")) {
        Ok(s) => parse(&s).unwrap_or([0; 2]),
        Err(e) if e.kind() == std::io::ErrorKind::NotFound => [SIMPLE; 2],
        Err(_) => [0; 2],
    };
    for (id, policy) in ids.into_iter().zip(policies) {
        if let Some(slot) = POLICY.get(id as usize) {
            slot.store(policy, Release);
        }
    }
}
// Project the weaker signal onto the interval between the learned leakage
// floor and the stronger finger. Equal bends and the dominant finger are stable.
fn ratio(policy: u64, j: usize) -> f32 {
    ((policy >> (42 + 10 * j)) & 1023) as f32 / 1000.
}
// Back-project the current activation point into the raw scale of the meter.
// The base window stays unchanged, including while a neighbour is moving.
fn thresholds(pair: [f32; 2], policy: u64, kind: i32, w: [i32; 4]) -> [i32; 2] {
    std::array::from_fn(|j| {
        let lo = w[2 * j];
        let hi = w[2 * j + 1];
        let fraction = match kind {
            2 => ratio(policy, j) * pair[1 - j],
            _ => return -1,
        };
        lo + ((hi - lo) as f32 * fraction).round() as i32
    })
}
fn correct(pair: [f32; 2], policy: u64, windows: [i32; 4]) -> ([f32; 2], i32) {
    let kind = policy & 3;
    if kind == 0 {
        return (pair, 0);
    }
    if kind == 1 || policy >> 2 & ((1 << 40) - 1) != pack(&windows) {
        // The simple preset is an editable calibration window, already
        // applied by channels. Stale measurements must not add another floor.
        return (pair, if kind == 1 { 1 } else { 3 });
    }
    if pair[0] == pair[1] {
        return (pair, 2);
    }
    let mut result = pair;
    let j = usize::from(pair[0] >= pair[1]);
    let ratio = ratio(policy, j);
    result[j] = ((pair[j] - ratio * pair[1 - j]) / (1. - ratio)).clamp(0., pair[j]);
    (result, 2)
}
pub fn apply(
    id: usize,
    pair: [Option<f32>; 2],
    windows: [i32; 4],
    active: bool,
) -> ([Option<f32>; 2], i32, [i32; 2]) {
    if active && windows.iter().all(|&x| x >= 0) {
        if let [Some(r), Some(p)] = pair {
            let cfg = POLICY[id].load(Acquire);
            let (v, k) = correct([r, p], cfg, windows);
            return (v.map(Some), k, thresholds([r, p], cfg, k, windows));
        }
    }
    (pair, 0, [-1; 2])
}
#[cfg(test)]
mod tests {
    use super::*;
    const W: [i32; 4] = [20, 900, 50, 850];
    fn policies() -> [u64; 2] {
        parse("FRAME_SEPARATION_1 1 2 300 180 20 900 50 850 0 1 0 0 0 1000 0 1000").unwrap()
    }
    #[test]
    fn directions_and_defaults() {
        let [p, q] = policies();
        assert_eq!(correct([1., 0.30], p, W), ([1., 0.], 2));
        assert_eq!(correct([0.18, 1.], p, W), ([0., 1.], 2));
        assert_eq!(correct([0.625, 0.25], q, W), ([0.625, 0.25], 1));
        assert_eq!(correct([0.25, 1.], p, [0, 900, 50, 850]), ([0.25, 1.], 3));
        assert_eq!(correct([0.25, 1.], 0, W), ([0.25, 1.], 0));
        assert_eq!(
            apply(47, [Some(0.2), Some(1.)], W, false).0,
            [Some(0.2), Some(1.)]
        );
        assert_eq!(apply(47, [Some(0.2), None], W, true).0, [Some(0.2), None]);
    }
    #[test]
    fn effective_meter_matches_output() {
        let [p, q] = policies();
        assert_eq!(thresholds([1., 0.], p, 2, W), [20, 290]);
        assert_eq!(thresholds([0., 1.], p, 2, W), [178, 50]);
        assert_eq!(thresholds([0., 0.], q, 1, W), [-1, -1]);
        assert_eq!(thresholds([1., 1.], p, 3, W), [-1, -1]);
        assert_eq!(thresholds([1., 1.], 0, 0, W), [-1, -1]);
        for n in 1..=1000 {
            let x = n as f32 / 1000.;
            let floor = thresholds([x, 0.], p, 2, W)[1];
            let normalized = (floor - 50) as f32 / 800.;
            assert!(correct([x, (normalized - 0.002).max(0.)], p, W).0[1] < 1e-5);
            assert!(correct([x, normalized + 0.002], p, W).0[1] > 0.);
        }
    }
    #[test]
    fn continuous_both_and_solo() {
        let p = policies()[0];
        for i in 0..=1000 {
            let x = i as f32 / 1000.;
            assert_eq!(correct([x, x], p, W).0, [x, x]);
            assert!(correct([x, 0.3 * x], p, W).0[1] < 1e-6);
            let mut prev = 0.;
            for j in 0..=1000 {
                let y = j as f32 / 1000.;
                let v = correct([x, y], p, W).0[1];
                assert!(v >= prev && v <= y && v - prev < 0.0015);
                prev = v;
            }
        }
    }
    #[test]
    fn reject_bad_profile() {
        for bad in [
            "",
            "FRAME_SEPARATION_1 1 2 690 180 20 900 50 850 0 1 0 0 0 1000 0 1000",
            "FRAME_SEPARATION_1 1 2 300 180 800 900 50 850 0 1 0 0 0 1000 0 1000",
            "FRAME_SEPARATION_1 1 2 300 180 20 900 50 850 0 1 0 0 0 1000 0 1000 junk",
        ] {
            assert!(parse(bad).is_none());
        }
    }
}

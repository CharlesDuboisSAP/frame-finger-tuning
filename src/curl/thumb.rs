//! Three-zone capacitive thumb estimator. Both wrists use +Y towards the thumb and +Z towards the fingertips.
// Reflecting a skeleton across wrist X leaves a rotation about that axis unchanged.
use super::filter::Hand;
use std::sync::atomic::{
    AtomicU32,
    Ordering::{AcqRel, Acquire, Release},
};
// Last valid X per hand. Never hold flexion, pitch or a whole packet.
static LAST_X: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
pub fn clear(side: usize) {
    LAST_X[side].store(0, Release);
}
static CENTRES: [AtomicU32; 2] = [const { AtomicU32::new(0) }; 2];
pub fn parse(s: &str) -> Option<[[i32; 4]; 2]> {
    let mut parts = s.split_whitespace();
    let legacy = match parts.next()? {
        "FRAME_THUMB_SPACE_1" => true,
        "FRAME_THUMB_SPACE_2" => false,
        _ => return None,
    };
    let mut cfg = [[0; 4]; 2];
    for row in &mut cfg {
        for v in row.iter_mut() {
            *v = parts.next()?.parse().ok()?;
        }
        if legacy && row[2] == -10 {
            row[2] = -2;
        }
        if !(0..=1).contains(&row[0]) || row[1..].iter().any(|x| !(-25..=25).contains(x)) {
            return None;
        }
    }
    if parts.next().is_some() {
        None
    } else {
        Some(cfg)
    }
}
pub fn update(settings: Option<&str>) {
    let rows = settings.and_then(parse).unwrap_or([[1, -16, -2, 25]; 2]);
    for (i, r) in rows.iter().enumerate() {
        let v = u32::from_le_bytes([r[0] as u8, r[1] as u8, r[2] as u8, r[3] as u8]);
        if CENTRES[i].swap(v, AcqRel) != v {
            clear(i);
        }
    }
}
pub fn zones(a: &[Option<f32>]) -> [f32; 3] {
    [
        a[4].unwrap_or(0.),
        a[5].unwrap_or(0.),
        a[6..=10].iter().flatten().copied().fold(0., f32::max),
    ]
}

type V = [f32; 3];
type Q = [f32; 4];
fn add(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] + b[i])
}
fn sub(a: V, b: V) -> V {
    std::array::from_fn(|i| a[i] - b[i])
}
fn dot(a: V, b: V) -> f32 {
    a[0] * b[0] + a[1] * b[1] + a[2] * b[2]
}
fn mul(q: [f32; 4], b: [f32; 4]) -> [f32; 4] {
    let [w, x, y, z] = q;
    let [a, i, j, k] = b;
    [
        w * a - x * i - y * j - z * k,
        w * i + x * a + y * k - z * j,
        w * j + y * a + z * i - x * k,
        w * k + z * a + x * j - y * i,
    ]
}
fn inv(q: [f32; 4]) -> [f32; 4] {
    [q[0], -q[1], -q[2], -q[3]]
}
fn rotate(q: [f32; 4], p: [f32; 3]) -> [f32; 3] {
    let v = mul(mul(q, [0., p[0], p[1], p[2]]), inv(q));
    [v[1], v[2], v[3]]
}

// x/y are fingertip offsets in millimetres in a local virtual contact patch;
// contact is the calibrated proximity used directly for curl. No absolute distance is observed.
#[derive(Clone, Copy, Default, Debug)]
pub struct Point {
    pub lateral: f32,
    pub forward: f32,
    pub contact: f32,
}
fn estimate(signal: V, contact: f32, centres: [i8; 3]) -> Point {
    // Subtract weak neighbour coupling relative to the strongest pad. The 18%
    // margin only affects spatial weights. It is never a deadzone for flexion.
    let noise = 0.018 + 0.18 * signal.into_iter().fold(0f32, f32::max);
    let mut w = signal.map(|v| {
        let x = (v - noise).max(0.);
        x * x
    });
    let sum = w.iter().sum::<f32>();
    if sum < 1e-6 || contact < 0.001 {
        return Point::default();
    }
    for x in &mut w {
        *x /= sum;
    }

    // Three non-collinear pad centres. The stick is raised and the rest nearer the wrist.
    Point {
        lateral: dot(w, centres.map(|n| n as f32)),
        forward: dot(w, [-8., 6., 1.]) * (contact / 0.30).min(1.),
        contact,
    }
}
pub fn follow(dt: f32, contact: f32) -> f32 {
    // Ease the joints open on lift. Lateral position is retained independently.
    let u = ((contact - 0.04) / 0.22).clamp(0., 1.);
    let tau = 0.043 - 0.023 * u * u * (3. - 2. * u);
    1. - (-dt / tau).exp()
}
pub fn location(side: usize, signal: V, contact: f32, record: bool) -> Option<Point> {
    let a = CENTRES[side].load(Acquire).to_le_bytes();
    if a[0] != 1 {
        return None;
    }
    let mut p = estimate(signal, contact, [a[1] as i8, a[2] as i8, a[3] as i8]);
    if p.contact > 0. {
        if record {
            LAST_X[side].store(p.lateral.to_bits(), Release);
        }
    } else {
        p.lateral = f32::from_bits(LAST_X[side].load(Acquire));
    }
    Some(p)
}
fn pos(h: &Hand, i: usize) -> V {
    std::array::from_fn(|j| h[i].pos[j])
}
fn relative(h: &Hand) -> (V, V, Q) {
    let q = h[2].q;
    let q3 = mul(q, h[3].q);
    let q4 = mul(q3, h[4].q);
    let joint = add(rotate(q, pos(h, 3)), rotate(q3, pos(h, 4)));
    (add(joint, rotate(q4, pos(h, 5))), joint, q4)
}
#[cfg(test)]
pub fn tip(h: &Hand) -> V {
    add(pos(h, 2), relative(h).0)
}
// Sideways displacement must rotate about the thumb metacarpal's LOCAL Y.
// The left and right reference frames already mirror the bone translations.
// A world-space displacement along wrist Y mostly produces local Z (curl).
fn pad_delta(point: Point) -> Q {
    // Virtual pad travel in mm. Reference lever arms give about 18 and 25
    // degrees of spread at the default outer centres. Forward travel is smaller.
    let spread = (-point.lateral).atan2(48.).clamp(-0.43633232, 0.43633232);
    let pitch = (point.forward).atan2(95.).clamp(-0.10, 0.10);
    let (sy, cy) = (spread * 0.5).sin_cos();
    let (sz, cz) = (pitch * 0.5).sin_cos();
    mul([cy, 0., sy, 0.], [cz, 0., 0., sz])
}
pub fn apply(h: &mut Hand, point: Point) {
    if !point.lateral.is_finite() || !point.forward.is_finite() {
        return;
    }
    let (_, old_joint, old_q) = relative(h);
    // Preserve calibrated flexion at both downstream thumb joints.
    h[2].q = mul(h[2].q, pad_delta(point));
    let (_, joint, q) = relative(h);
    let delta = mul(mul(h[1].q, mul(q, inv(old_q))), inv(h[1].q));
    let shift = rotate(h[1].q, sub(joint, old_joint));
    for i in 0..3 {
        h[26].pos[i] += shift[i]
    }
    h[26].q = mul(delta, h[26].q);
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn light_touch_retains_spatial_response() {
        for j in 0..3 {
            for n in [50, 100, 149, 150, 151, 300, 1000] {
                let x = n as f32 / 1000.;
                let mut signal = [0.; 3];
                signal[j] = x;
                let p = estimate(signal, x, [-16, -2, 25]);
                assert_eq!(p.lateral, [-16., -2., 25.][j]);
                assert_eq!(p.contact, x);
                assert!((p.forward - [-8., 6., 1.][j] * (x / 0.30).min(1.)).abs() < 1e-6);
            }
        }
    }
    #[test]
    fn lift_holds_only_x_until_next_pad_or_reset() {
        update(None);
        assert_eq!(location(0, [0.; 3], 0., true).unwrap().lateral, 0.);
        for (side, s, x) in [(0, [0., 0., 1.], 25.), (1, [1., 0., 0.], -16.)] {
            for n in (0..=100).rev() {
                let c = n as f32 / 100.;
                let p = location(side, s.map(|v| v * c), c, true).unwrap();
                assert_eq!(p.lateral, x);
            }
        }
        for _ in 0..400 {
            let p = location(0, [0.; 3], 0., true).unwrap();
            assert_eq!([p.lateral, p.forward, p.contact], [25., 0., 0.]);
        }
        assert_eq!(
            location(0, [0., 0.08, 0.], 0.08, true).unwrap().lateral,
            -2.
        );
        assert_eq!(location(1, [0.; 3], 0., false).unwrap().lateral, -16.);
        clear(1);
        assert_eq!(location(1, [0.; 3], 0., true).unwrap().lateral, 0.);
        update(Some("FRAME_THUMB_SPACE_1 0 -16 -10 25 1 -16 -10 25"));
        assert!(location(0, [0.; 3], 0., true).is_none());
        update(None);
        assert_eq!(location(0, [0.; 3], 0., true).unwrap().lateral, 0.);
    }
    #[test]
    fn triangle() {
        let d = [-16, -2, 25];
        let a = estimate([1., 0., 0.], 1., d);
        let b = estimate([0., 1., 0.], 1., d);
        let c = estimate([0., 0., 1.], 1., d);
        assert!(a.lateral < -15.99 && (b.lateral + 2.).abs() < 1e-4 && c.lateral > 24.99);
        assert!(a.forward < c.forward && c.forward < b.forward);
        let mid = estimate([0.8, 0.8, 0.], 0.7, d);
        assert!((mid.lateral + 9.).abs() < 0.01);
        let mut prev = -16.;
        for i in 0..=100 {
            let t = i as f32 / 100.;
            let p = estimate([1. - t, t, 0.], 1., d);
            assert!(p.lateral >= prev - 0.001 && (p.lateral - prev).abs() < 1.);
            prev = p.lateral;
        }
        assert_eq!(estimate([0., 0., 0.], 0., d).lateral, 0.);
    }
    #[test]
    fn neighbour_and_gap() {
        let d = [-16, -2, 25];
        let p = estimate([0.172, 1., 0.], 1., d);
        assert!((p.lateral + 2.).abs() < 0.01);
        let f = follow(0.01, 0.);
        assert!(f > 0.0 && f < follow(0.01, 1.));
        assert!((1. - f).powi(20) < 0.011);
    }
    #[test]
    fn settings() {
        assert_eq!(
            parse("FRAME_THUMB_SPACE_1 1 -16 -10 25 0 -12 4 17"),
            Some([[1, -16, -2, 25], [0, -12, 4, 17]])
        );
        assert_eq!(
            parse("FRAME_THUMB_SPACE_2 1 -16 -10 25 1 -16 -2 25").unwrap()[0][2],
            -10
        );
        assert!(parse("FRAME_THUMB_SPACE_1 1 -15 0 15 0 12 23 -5").is_some());
        assert!(parse("FRAME_THUMB_SPACE_1 1 26 0 5 1 0 0 25").is_none());
    }
    #[test]
    fn sideways_local_y_preserves_curl() {
        use super::super::filter::{valid, Bone};
        let mut hands = [[Bone {
            pos: [0., 0., 0., 1.],
            q: [1., 0., 0., 0.],
        }; 31]; 2];
        // Synthetic mirrored parent frames. Right thumb's local X points backward.
        hands[1][2].q = [0., -1., 0., 0.];
        for (side, h) in hands.iter_mut().enumerate() {
            for b in &mut h[3..6] {
                b.pos[0] = if side == 0 { 0.03 } else { -0.03 };
            }
            h[3].q = [0.9659258, 0., 0., 0.25881904];
        }
        for x in [-16., -2., 25.] {
            let mut tips = [[0.; 3]; 2];
            for (side, base) in hands.iter().enumerate() {
                let mut h = *base;
                apply(
                    &mut h,
                    Point {
                        contact: 0.8,
                        lateral: x,
                        forward: 0.,
                    },
                );
                assert!(valid(&h));
                let delta = mul(inv(base[2].q), h[2].q);
                assert!(delta[1].abs() < 1e-6 && delta[3].abs() < 1e-6);
                assert!(
                    (2. * delta[2].atan2(delta[0])
                        - (-x)
                            .atan2(48.)
                            .clamp(-25f32.to_radians(), 25f32.to_radians()))
                    .abs()
                        < 1e-5
                );
                for j in 0..31 {
                    if j != 2 && j != 26 {
                        assert_eq!(h[j], base[j])
                    }
                }
                tips[side] = tip(&h);
            }
            assert!((tips[0][0] + tips[1][0]).abs() < 1e-6);
            assert!(
                (tips[0][1] - tips[1][1]).abs() < 1e-6 && (tips[0][2] - tips[1][2]).abs() < 1e-6
            );
        }
    }
    #[test]
    fn resting_to_button_spans_both_sides() {
        let a = pad_delta(estimate([1., 0., 0.], 1., [-16, -2, 25]));
        let b = pad_delta(estimate([0., 0., 1.], 1., [-16, -2, 25]));
        let d = mul(inv(a), b);
        assert!(d[2].abs() > 0.30 && d[3].abs() < 0.06);
    }
}

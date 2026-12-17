// OpenVR parent-space transforms. Only the two finger chains and their auxiliary bones change.
#[repr(C)]
#[derive(Clone, Copy, Debug, PartialEq)]
pub struct Bone {
    pub pos: [f32; 4],
    pub q: [f32; 4],
}
pub type Hand = [Bone; 31];
pub fn valid(h: &Hand) -> bool {
    h.iter().all(|b| {
        b.pos.iter().all(|v| v.is_finite() && v.abs() < 2.) && (0.96..1.04).contains(&dot(b.q, b.q))
    })
}
fn dot(a: [f32; 4], b: [f32; 4]) -> f32 {
    a.iter().zip(b).map(|(v, w)| v * w).sum()
}
pub fn angle(a: Bone, b: Bone) -> f32 {
    let v = dot(a.q, b.q).abs() / (dot(a.q, a.q) * dot(b.q, b.q)).sqrt();
    2. * v.min(1.).acos().to_degrees()
}
pub fn blend(a: Bone, b: Bone, t: f32) -> Bone {
    if t >= 1. {
        return b;
    }
    let flip = if dot(a.q, b.q) < 0. { -1. } else { 1. };
    let q = std::array::from_fn(|i| a.q[i] * (1. - t) + b.q[i] * flip * t);
    let norm = dot(q, q).sqrt();
    Bone {
        pos: std::array::from_fn(|i| a.pos[i] + t * (b.pos[i] - a.pos[i])),
        q: q.map(|x| x / norm),
    }
}
#[allow(dead_code)]
/// Legacy replay only. Speed limit in degrees/second. Increase it for deliberate full-grip movement.
pub fn advance(old: &Hand, goal: &Hand, dt: f32, dps: f32) -> (Hand, [bool; 2]) {
    let mut out = *goal;
    let mut changed = [false; 2];
    if !(0.0..0.09).contains(&dt) || !valid(old) || !valid(goal) {
        return (out, changed);
    }
    for (f, base) in [6, 11].into_iter().enumerate() {
        let excursion = (base + 1..=base + 3)
            .map(|i| angle(old[i], goal[i]))
            .fold(0f32, f32::max);
        let speed = dps * (1. + ((excursion - 52.) / 40.).clamp(0., 1.) * 1.65);
        let step = speed * dt.min(0.020);
        if excursion <= step.max(0.06) {
            continue;
        }
        let k = step / excursion;
        for i in [base, base + 1, base + 2, base + 3, base + 4, 27 + f] {
            out[i] = blend(old[i], goal[i], k)
        }
        changed[f] = true;
    }
    (out, changed)
}
#[cfg(test)]
mod tests {
    use super::*;
    fn neutral() -> Hand {
        [Bone {
            pos: [0., 0., 0., 1.],
            q: [1., 0., 0., 0.],
        }; 31]
    }
    fn rot(deg: f32) -> [f32; 4] {
        let a = deg.to_radians() / 2.;
        [a.cos(), 0., a.sin(), 0.]
    }
    #[test]
    fn limits_and_settles() {
        for hz in [60., 90., 120., 150., 200.] {
            let mut old = neutral();
            let mut goal = old;
            goal[8].q = rot(46.);
            goal[13].q = rot(34.);
            goal[2].q = rot(70.);
            goal[18].q = rot(60.);
            goal[27].pos[0] = 0.08;
            for _ in 0..(hz * 0.25) as usize {
                let (x, _) = advance(&old, &goal, 1. / hz, 260.);
                assert!(angle(old[8], x[8]) < 260. / hz + 0.05);
                assert!(valid(&x));
                for i in (0..6).chain(16..27).chain(29..31) {
                    assert_eq!(x[i], goal[i])
                }
                old = x
            }
            assert_eq!(old, goal);
        }
    }
    #[test]
    fn passthrough() {
        let h = neutral();
        let mut g = h;
        g[8].q = rot(1.);
        assert_eq!(advance(&h, &g, 0.01, 260.).0, g);
        g[8].q = rot(45.);
        assert_eq!(advance(&h, &g, 0.2, 260.).0, g);
        g[8].q = [-1., 0., 0., 0.];
        assert_eq!(advance(&h, &g, 0.01, 260.).0, g);
        g[7].q[1] = f32::NAN;
        assert!(!valid(&g));
    }
    #[test]
    fn no_drift() {
        let mut h = neutral();
        let mut g = h;
        g[8].q = rot(40.);
        for n in 0..5000 {
            g[13].q = rot(if n % 2 == 0 { 5. } else { 60. });
            h = advance(&h, &g, 0.006, 260.).0;
            assert!(valid(&h));
        }
        assert_eq!(h[8], g[8])
    }
}

//! Output one parent-space skeleton every 10ms. Interpolate only a valid continuous tracking segment.
use std::{
    collections::VecDeque,
    io,
    net::UdpSocket,
    path::Path,
    sync::mpsc::{Receiver, TryRecvError},
    thread,
    time::{Duration, Instant},
};
pub type Packet = [u8; 1992];
pub const PERIOD: Duration = Duration::from_millis(10);
const DELAY: Duration = Duration::from_millis(12);
const STALE: Duration = Duration::from_millis(75);
#[link(name = "winmm")]
extern "system" {
    fn timeBeginPeriod(ms: u32) -> u32;
    fn timeEndPeriod(ms: u32) -> u32;
}
struct Timer(bool);
impl Drop for Timer {
    fn drop(&mut self) {
        if self.0 {
            unsafe {
                timeEndPeriod(1);
            }
        }
    }
}
fn f(p: &Packet, k: usize) -> f32 {
    f32::from_le_bytes(p[k..k + 4].try_into().unwrap())
}
fn put(p: &mut Packet, k: usize, v: f32) {
    p[k..k + 4].copy_from_slice(&v.to_le_bytes())
}
fn blend(a: &Packet, b: &Packet, t: f32) -> Packet {
    let mut out = *b;
    if a[..6] != b[..6] || b[5] == 0 || b[4] == 0 {
        return out;
    }
    let t = t.clamp(0., 1.);
    for hand in 0..2 {
        if b[5] & (1 << hand) == 0 {
            continue;
        }
        for bone in 0..31 {
            let pos = 8 + 992 * hand + bone * 32;
            for k in (pos..pos + 16).step_by(4) {
                put(&mut out, k, f(a, k) * (1. - t) + f(b, k) * t);
            }
            let start = pos + 16;
            let dot = (0..4)
                .map(|i| f(a, start + i * 4) * f(b, start + i * 4))
                .sum::<f32>();
            let sign = if dot < 0. { -1. } else { 1. };
            let mut q = [0f32; 4];
            for (i, v) in q.iter_mut().enumerate() {
                let k = start + i * 4;
                *v = f(a, k) * (1. - t) + sign * f(b, k) * t;
            }
            let norm = q.iter().map(|n| n * n).sum::<f32>().sqrt();
            if !norm.is_finite() || norm < 0.001 {
                return *b;
            }
            for (i, v) in q.iter().enumerate() {
                put(&mut out, start + i * 4, *v / norm);
            }
        }
    }
    out
}
#[derive(Default)]
struct Queue {
    frames: VecDeque<(Instant, Packet)>,
}
impl Queue {
    fn push(&mut self, when: Instant, p: Packet) {
        if self
            .frames
            .back()
            .is_some_and(|(at, x)| x[..6] != p[..6] || when.saturating_duration_since(*at) > STALE)
        {
            self.frames.clear()
        }
        self.frames.push_back((when, p));
        if self.frames.len() > 12 {
            self.frames.pop_front();
        }
    }
    fn sample(&mut self, now: Instant) -> Option<(Packet, bool)> {
        let (last, b) = self.frames.back()?;
        if now.saturating_duration_since(*last) > STALE {
            return None;
        }
        let when = now.checked_sub(DELAY)?;
        if b[5] == 0 || b[4] == 0 || when >= *last {
            return Some((*b, false));
        }
        while self.frames.len() > 2 && self.frames[1].0 <= when {
            self.frames.pop_front();
        }
        let (a, p) = self.frames.front()?;
        if self.frames.len() < 2 || *a >= when {
            return Some((*p, false));
        }
        let (b, q) = &self.frames[1];
        let span = b.saturating_duration_since(*a).as_secs_f32();
        if span < 0.00001 {
            return Some((*q, false));
        }
        Some((
            blend(
                p,
                q,
                when.saturating_duration_since(*a).as_secs_f32() / span,
            ),
            true,
        ))
    }
}
pub fn pump(rx: Receiver<(Instant, Packet)>, dst: UdpSocket, root: &Path) -> io::Result<()> {
    let mut q = Queue::default();
    let mut timer = Timer(false);
    let mut next = Instant::now();
    let mut mark = next;
    let (mut reads, mut sent, mut mixed, mut skipped, mut valid) = (0u32, 0u32, 0u32, 0u32, 0u32);
    let mut last_flags = 0;
    loop {
        let now = Instant::now();
        if now < next {
            thread::sleep(next - now);
        }
        let mut done = false;
        loop {
            match rx.try_recv() {
                Ok((ts, packet)) => {
                    q.push(ts, packet);
                    reads += 1;
                }
                Err(TryRecvError::Empty) => break,
                Err(TryRecvError::Disconnected) => {
                    done = true;
                    break;
                }
            }
        }
        let now = Instant::now();
        let output = if done { None } else { q.sample(now) };
        let flags = output.as_ref().map_or(0, |(p, _)| p[5]);
        if flags != 0 && !timer.0 {
            timer = Timer(unsafe { timeBeginPeriod(1) == 0 })
        }
        if flags == 0 && timer.0 {
            timer = Timer(false)
        }
        if let Some((packet, lerped)) =
            output.filter(|(p, _)| p[5] != 0 || reads > 0 && last_flags != 0)
        {
            dst.send(&packet)?;
            sent += 1;
            mixed += lerped as u32;
            valid += (packet[5] != 0) as u32;
        } else if last_flags != 0 {
            let mut empty = [0u8; 1992];
            empty[..4].copy_from_slice(b"FC01");
            let _ = dst.send(&empty);
        }
        last_flags = flags;
        if done {
            break;
        }
        next += PERIOD;
        if next <= now {
            let missed = now.duration_since(next).as_nanos() / PERIOD.as_nanos() + 1;
            skipped += missed.min(u32::MAX as u128) as u32;
            next = now + PERIOD;
        }
        if now.duration_since(mark) >= Duration::from_secs(3) {
            let secs = now.duration_since(mark).as_secs_f32();
            let status=format!("target_hz=100 input_hz={:.2} output_hz={:.2} valid_hz={:.2} interpolated={} missed={} hands={} buffer_ms=12\n",reads as f32/secs,sent as f32/secs,valid as f32/secs,mixed,skipped,flags);
            let _ = std::fs::write(root.join("rates.txt"), status);
            mark = now;
            reads = 0;
            sent = 0;
            valid = 0;
            skipped = 0;
            mixed = 0;
        }
    }
    Ok(())
}
#[cfg(test)]
mod tests {
    use super::*;
    fn hand(v: f32) -> Packet {
        let mut p = [0u8; 1992];
        p[..6].copy_from_slice(b"FC01\x09\x03");
        for i in 0..62 {
            let k = 8 + 32 * i;
            put(&mut p, k, v);
            put(&mut p, k + 16, 1.);
        }
        p
    }
    #[test]
    fn opposite_signs() {
        let a = hand(0.);
        let mut b = hand(1.);
        put(&mut b, 24, -1.);
        let c = blend(&a, &b, 0.5);
        assert_eq!(f(&c, 8), 0.5);
        assert_eq!(f(&c, 24), 1.);
    }
    #[test]
    fn rotation() {
        let a = hand(0.);
        let mut b = hand(1.);
        put(&mut b, 24, 0.);
        put(&mut b, 28, 1.);
        let c = blend(&a, &b, 0.5);
        assert!((f(&c, 24) - 0.70710677).abs() < 0.0001);
        assert_eq!(f(&c, 24), f(&c, 28));
    }
    #[test]
    fn gap_and_disconnect() {
        let mut q = Queue::default();
        let s = Instant::now();
        let t = |ms| s + Duration::from_millis(ms);
        q.push(s, hand(0.));
        q.push(t(20), hand(1.));
        let (v, m) = q.sample(t(22)).unwrap();
        assert!(m);
        assert!((f(&v, 8) - 0.5).abs() < 0.00001);
        assert!(q.sample(t(97)).is_none());
        q.push(t(100), hand(1.));
        let mut stop = hand(0.);
        stop[5] = 0;
        q.push(t(101), stop);
        assert_eq!(q.sample(t(102)).unwrap().0[5], 0);
    }
    #[test]
    fn resample_60_to_100() {
        let mut q = Queue::default();
        let t = Instant::now();
        let mut next = 0;
        let mut samples = 0;
        let mut mixed = 0;
        for ms in (0..1000).step_by(10) {
            while next * 1000 <= ms * 60 {
                q.push(
                    t + Duration::from_micros(next * 1_000_000 / 60),
                    hand(next as f32 / 60.),
                );
                next += 1
            }
            if let Some((_, m)) = q.sample(t + Duration::from_millis(ms)) {
                samples += 1;
                mixed += usize::from(m)
            }
        }
        assert_eq!(samples, 100);
        assert!(mixed > 50);
    }
}

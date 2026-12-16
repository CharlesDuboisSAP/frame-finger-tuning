mod filter;
mod poses;
use filter::*;
fn main() {
    let path = std::env::args().nth(1).unwrap();
    let data = std::fs::read_to_string(path).unwrap();
    let mut last = [(
        0.,
        [Bone {
            pos: [0., 0., 0., 1.],
            q: [1., 0., 0., 0.],
        }; 31],
        0.0f32,
    ); 2];
    let mut peaks = [[0f32; 2]; 2];
    let mut count = [0; 2];
    for line in data.lines().skip(1) {
        let row: Vec<_> = line.split(',').collect();
        if row[2] != "左" || row[8].is_empty() {
            continue;
        }
        let f = usize::from(row[3] == "中指");
        let t = row[1].parse::<f32>().unwrap();
        let mut h = last[f].1;
        let deg = row[9].parse::<f32>().unwrap();
        let a = deg.to_radians() * 0.5;
        let idx = 8 + 5 * f;
        h[idx].q = [a.cos(), a.sin(), 0., 0.];
        let (prev, old, old_deg) = last[f];
        if count[f] > 0 {
            let (out, _) = advance(&old, &h, t - prev, 490.);
            peaks[f][0] = peaks[f][0].max((deg - old_deg).abs());
            peaks[f][1] = peaks[f][1].max(angle(old[idx], out[idx]));
            h = out;
        }
        last[f] = (t, h, deg);
        count[f] += 1;
    }
    println!(
        "Estimated single-axis PIP replay samples {:?}, max step degrees before/after {:?}",
        count, peaks
    );
    assert!(count.iter().all(|n| *n > 9000) && peaks.iter().all(|p| p[1] < p[0] * 0.3));
}

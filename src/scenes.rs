//! Match short bursts with local movement without treating time alone as evidence.
use crate::{
    library::{Options, Photo},
    rank::Analysis,
    vision::Features,
};
use std::collections::HashMap;

// A partly moving subject should not dominate the comparison. Bound the
// effect of outlier cells and compare structure independently of brightness.
// One grid cell of registration covers small handheld framing shifts.
fn alignment(a: &[u8], b: &[u8], dx: i32, dy: i32) -> (f32, f32) {
    let mut n = 0.;
    let (mut sx, mut sy, mut xx, mut yy, mut xy) = (0., 0., 0., 0., 0.);
    for y in 0.max(-dy)..12.min(12 - dy) {
        for x in 0.max(-dx)..16.min(16 - dx) {
            let i = (16 * y + x) as usize;
            let u = a[i] as f32;
            let v = b[(16 * (y + dy) + x + dx) as usize] as f32;
            sx += u;
            sy += v;
            xx += u * u;
            yy += v * v;
            xy += u * v;
            n += 1.;
        }
    }
    let offset = (sx - sy) / n;
    let norm = ((xx - sx * sx / n).max(0.) * (yy - sy * sy / n).max(0.)).sqrt();
    let corr = ((xy - sx * sy / n) / norm.max(1.)).clamp(-1., 1.);
    let mut residual = 0.;
    for y in 0.max(-dy)..12.min(12 - dy) {
        for x in 0.max(-dx)..16.min(16 - dx) {
            let u = a[(16 * y + x) as usize] as f32;
            let v = b[(16 * (y + dy) + x + dx) as usize] as f32;
            residual += (u - v - offset).abs().min(30.);
        }
    }
    (corr, residual / n)
}

fn comparable(a: &Features, b: &Features) -> bool {
    (a.aspect / b.aspect - 1.).abs() <= 0.075
        && !a.capture.small
        && !b.capture.small
        && a.spread.min(b.spread) >= 6.
        && a.signature.len() == 216
        && b.signature.len() == 216
}

fn color_distance(a: &Features, b: &Features) -> f32 {
    a.signature[192..]
        .iter()
        .zip(&b.signature[192..])
        .map(|(x, y)| x.abs_diff(*y) as f32)
        .sum::<f32>()
        / 24.
}

fn cost(a: &Features, b: &Features, seconds: i64, sensitivity: f32) -> f32 {
    let no = f32::INFINITY;
    if !comparable(a, b) {
        return no;
    }
    let bits = (a.hash ^ b.hash).count_ones();
    let classic = a.distance(b);
    if seconds > 45 {
        let scale = if seconds <= 180 { 0.72 } else { 0.38 };
        return if bits <= 16 {
            classic / ((13. + sensitivity * 5.) * scale)
        } else {
            no
        };
    }
    let burst = seconds <= 3;
    let nearby = seconds <= 12;
    if bits
        > if burst {
            31
        } else if nearby {
            24
        } else {
            18
        }
    {
        return no;
    }
    let color = color_distance(a, b);
    if color > 10. + sensitivity * 3. {
        return no;
    }
    let bound = if burst {
        19.5
    } else if nearby {
        15.
    } else {
        11.
    };
    let threshold = bound * (1. + sensitivity * 0.25);
    let measure = |dx: i32, dy: i32| {
        let (corr, residual) = alignment(&a.signature, &b.signature, dx, dy);
        let shift = (dx.abs() + dy.abs()) as f32;
        // Flat or contradictory luminance arrangements are weak evidence,
        // even if the palette and capture times happen to match.
        if corr < 0.58 - sensitivity * 0.11 && (residual > 6. || bits > 10) {
            return no;
        }
        let score = residual * 0.63
            + (1. - corr) * 23.
            + bits as f32 * 0.25
            + color * 0.83
            + (a.mean - b.mean).abs().min(60.) * 0.055
            + shift * 2.7;
        score / threshold
    };
    let mut d = measure(0, 0);
    if nearby && d > 0.75 && bits <= 26 && color < 6. {
        for (x, y) in [
            (0, 1),
            (0, -1),
            (-1, 0),
            (1, 0),
            (-1, -1),
            (1, 1),
            (1, -1),
            (-1, 1),
        ] {
            d = d.min(measure(x, y))
        }
    }
    d.min(classic / ((13. + sensitivity * 5.) * if nearby { 1. } else { 0.72 }))
}

pub fn group(
    photos: &[Photo],
    data: &[Analysis],
    o: &Options,
    check: &mut impl FnMut(usize) -> Result<(), String>,
) -> Result<Vec<Vec<usize>>, String> {
    let mut order: Vec<_> = (0..photos.len())
        .filter(|&i| !photos[i].blocked && data[i].features.is_some() && data[i].issue.is_none())
        .collect();
    let feat = |i: usize| data[i].features.as_ref().unwrap();
    let time = |i: usize| feat(i).capture.time.unwrap_or_else(|| photos[i].time());
    order.sort_by_key(|&i| time(i));
    let mut exact = HashMap::<&str, usize>::new();
    let mut groups = Vec::<Vec<usize>>::new();
    let mut buckets = HashMap::<(u8, u16), Vec<usize>>::new();
    let sensitivity = (o.similarity as f32 - 50.) / 50. + o.mode as f32 * 0.35;
    let mut visited = vec![usize::MAX; order.len()];
    for (n, &i) in order.iter().enumerate() {
        if n % 64 == 0 {
            check(n)?
        }
        let f = feat(i);
        let digest = data[i].digest.as_deref().filter(|_| o.on("Duplicates"));
        let same = digest.and_then(|k| exact.get(k).copied());
        let keys = (0..4).map(|k| (k, (f.hash >> (16 * k)) as u16));
        let mut nearest = None;
        if same.is_none() && o.on("Redundant") {
            let mut distance = 1.;
            let recent = (0..groups.len()).rev().take(32);
            let indexed = keys
                .clone()
                .filter_map(|k| buckets.get(&k))
                .flat_map(|ids| ids.iter().rev().take(8).copied());
            for id in recent.chain(indexed) {
                if visited[id] == n {
                    continue;
                }
                visited[id] = n;
                let anchor = groups[id][0];
                // Avoid treating an edited export in another folder as a new take.
                if photos[i].primary().path.parent() != photos[anchor].primary().path.parent() {
                    continue;
                }
                let last = *groups[id].last().unwrap();
                let elapsed = (time(i) - time(anchor)).abs();
                let mut d = cost(f, feat(anchor), elapsed, sensitivity);
                // Allow gradual expression changes, but require agreement with
                // the first frame as well to bound drift across pans.
                if last != anchor && elapsed <= 24 && d < 1.38 && time(i) - time(last) <= 3 {
                    let local = cost(f, feat(last), time(i) - time(last), sensitivity);
                    d = d.min(0.65 * local + 0.35 * d);
                }
                if d < distance {
                    nearest = Some(id);
                    distance = d
                }
            }
        }
        let id = same.or(nearest).unwrap_or_else(|| {
            let id = groups.len();
            for key in keys {
                buckets.entry(key).or_default().push(id)
            }
            groups.push(vec![]);
            id
        });
        groups[id].push(i);
        if let Some(key) = digest {
            exact.insert(key, id);
        }
    }
    Ok(groups)
}

// Compare the layout after a small camera shift. Correlation tolerates a
// change in exposure, while residuals, color and edge directions limit
// matches between different subjects against similar backgrounds.
fn review_distance(a: &Features, b: &Features, wide: bool) -> f32 {
    if !comparable(a, b) {
        return f32::INFINITY;
    }
    let bits = (a.hash ^ b.hash).count_ones();
    let color = color_distance(a, b);
    if bits > 34 || color > 10. {
        return f32::INFINITY;
    }
    let penalty = bits as f32 * 0.19 + color * 0.85;
    let radius: i32 = if wide { 2 } else { 1 };
    let mut best = f32::INFINITY;
    for dy in -radius..=radius {
        for dx in -radius..=radius {
            let (corr, residual) = alignment(&a.signature, &b.signature, dx, dy);
            if corr < 0.45 {
                continue;
            }
            let shift = (dx.abs() + dy.abs()) as f32;
            let score = (1. - corr) * 28. + residual * 0.55 + penalty + shift * 1.8;
            best = best.min(score);
        }
    }
    best
}

// Only combine complete sets after the stricter file decisions have been made.
// The first and last takes keep a series of small steps from joining a long pan.
pub fn review_groups(
    groups: Vec<Vec<usize>>,
    photos: &[Photo],
    data: &[Analysis],
    o: &Options,
    check: &mut impl FnMut(usize) -> Result<(), String>,
) -> Result<Vec<Vec<usize>>, String> {
    if o.grouping == 0 || !o.on("Redundant") {
        return Ok(groups);
    }
    let wide = o.grouping == 2;
    let max_gap = if wide { 30 } else { 12 };
    let max_span = if wide { 60 } else { 30 };
    let limit = if wide { 30. } else { 25. } + (o.similarity as f32 - 50.) * 0.08;
    let feat = |i: usize| data[i].features.as_ref().unwrap();
    let time = |i: usize| feat(i).capture.time.unwrap_or_else(|| photos[i].time());
    let folder = |i: usize| photos[i].primary().path.parent();
    let distance = |i, j| review_distance(feat(i), feat(j), wide);
    let mut sets: Vec<Vec<usize>> = Vec::new();
    let mut recent = Vec::<usize>::new();
    for (n, batch) in groups.into_iter().enumerate() {
        if n % 32 == 0 {
            check(photos.len() + n)?;
        }
        let first = batch[0];
        let end = *batch.last().unwrap();
        // Exact duplicates can span folders and long intervals. Do not use
        // those sets as bridges for otherwise unrelated shots.
        if time(end) - time(first) > max_span || batch.iter().any(|&i| folder(i) != folder(first)) {
            sets.push(batch);
            continue;
        }
        let mut nearest = None;
        let mut best = f32::INFINITY;
        for &id in recent.iter().rev() {
            let set = &sets[id];
            let anchor = set[0];
            let last = *set.last().unwrap();
            let gap = (time(first) - time(last)).abs();
            if gap > max_gap
                || time(end) - time(anchor) > max_span
                || folder(first) != folder(anchor)
            {
                continue;
            }
            let mut cutoff = limit
                - if gap <= 3 {
                    0.
                } else if gap <= 12 {
                    4.
                } else {
                    8.
                };
            if feat(first).capture.time.is_none() || feat(last).capture.time.is_none() {
                cutoff -= 4.;
            }
            let local = distance(last, first);
            if local >= cutoff || local >= best {
                continue;
            }
            if (anchor != last || first != end) && distance(anchor, end) >= limit + 4. {
                continue;
            }
            nearest = Some(id);
            best = local;
        }
        let id = if let Some(id) = nearest {
            // Tight groups can overlap in time. Keep the latest take at the tail.
            let set = &mut sets[id];
            let tail = set.len() - 1;
            set.extend(batch);
            let last = set.len() - 1;
            if time(set[tail]) > time(set[last]) {
                set.swap(tail, last);
            }
            recent.retain(|&other| other != id);
            id
        } else {
            sets.push(batch);
            sets.len() - 1
        };
        recent.push(id);
        if recent.len() > 6 {
            recent.remove(0);
        }
    }
    Ok(sets)
}

use crate::media::{Capture, Frame};
use image::imageops::{FilterType, resize};
use serde::{Deserialize, Serialize};

#[derive(Clone, Serialize, Deserialize, Default, Debug)]
pub struct Features {
    #[serde(default)]
    pub subject: Option<crate::subjects::Findings>,
    pub capture: Capture,
    pub focus: f32,
    pub background: f32,
    pub direction: f32,
    pub noise: f32,
    pub blacks: f32,
    pub whites: f32,
    pub mean: f32,
    pub spread: f32,
    pub contrast: f32,
    pub zone: usize,
    pub patches: Vec<u8>,
    pub signature: Vec<u8>,
    pub hash: u64,
    pub aspect: f32,
}
#[derive(Default, Clone)]
struct Tile {
    count: u32,
    detail: f32,
    wide: f32,
    dx: f32,
    dy: f32,
    noise: [u32; 32],
    smooth: u32,
}
fn percentile(hist: &[u32], n: u32) -> f32 {
    let mut total = 0;
    for (i, c) in hist.iter().enumerate() {
        total += c;
        if total > n {
            return i as f32;
        }
    }
    0.
}
pub fn extract(frame: Frame) -> Features {
    let img = frame.rgb;
    let (w, h) = (img.width() as usize, img.height() as usize);
    let mut hist = [0u32; 256];
    let luma: Vec<f32> = img
        .pixels()
        .map(|p| {
            let v = (p[0] as u32 * 77 + p[1] as u32 * 150 + p[2] as u32 * 29 + 128) / 256;
            hist[v as usize] += 1;
            v as f32
        })
        .collect();
    let count = (w * h) as f32;
    let mean = luma.iter().sum::<f32>() / count;
    let spread = (luma.iter().map(|v| (v - mean).powi(2)).sum::<f32>() / count).sqrt();
    let mut tiles = vec![Tile::default(); 64];
    // Compare one-pixel and six-pixel gradients locally. A sharp edge retains
    // much of its contrast at the shorter baseline, even against smooth bokeh.
    for y in 3..h.saturating_sub(3) {
        for x in 3..w.saturating_sub(3) {
            let t = &mut tiles[(y * 8 / h) * 8 + x * 8 / w];
            let i = y * w + x;
            let dx = (luma[i - 1] - luma[i + 1]).abs();
            let dy = (luma[i - w] - luma[i + w]).abs();
            let broad = (luma[i - 3] - luma[i + 3])
                .abs()
                .max((luma[i - w * 3] - luma[i + w * 3]).abs());
            let fine = dx.max(dy);
            if broad > 18. && fine > broad * 0.25 {
                t.count += 1;
                t.detail += fine.min(broad);
                t.wide += broad;
                t.dx += dx;
                t.dy += dy;
            }
            if broad < 14. && luma[i] > 10. && luma[i] < 245. {
                let residual = (luma[i]
                    - (luma[i - 1] + luma[i + 1] + luma[i - w] + luma[i + w]) * 0.25)
                    .abs();
                t.noise[(residual as usize).min(31)] += 1;
                t.smooth += 1;
            }
        }
    }
    let mut sharp = vec![];
    let mut noises = vec![];
    let mut patches = vec![];
    let mut zone = 0;
    let mut high = 0.;
    let mut dx = 0.;
    let mut dy = 0.;
    for (i, t) in tiles.iter().enumerate() {
        let x = (i % 8) as f32 / 8. + 0.0625;
        let y = (i / 8) as f32 / 8. + 0.0625;
        let (cx, cy) = frame.meta.target.unwrap_or((0.5, 0.5));
        let distance = (x - cx).hypot(y - cy);
        let bias = if frame.meta.target.is_some() && distance < 0.2 {
            1.12
        } else {
            1. - 0.08 * distance
        };
        if t.smooth > 24 {
            noises.push(percentile(&t.noise, t.smooth / 2) * 1.32)
        }
        let strength = if t.count > (count / 16000.).max(8.) as u32 {
            dx += t.dx;
            dy += t.dy;
            let value = t.detail / t.wide;
            sharp.push(value);
            if value * bias > high {
                high = value * bias;
                zone = i
            }
            value
        } else {
            0.
        };
        patches.push((strength * 255.) as u8)
    }
    sharp.sort_by(f32::total_cmp);
    noises.sort_by(f32::total_cmp);
    let noise = noises.get(noises.len() / 3).copied().unwrap_or_default();
    let background = sharp.get(sharp.len() / 2).copied().unwrap_or_default();
    let focus = high * 0.55 + sharp.get(sharp.len() * 9 / 10).copied().unwrap_or_default() * 0.45;
    let small = resize(&img, 16, 12, FilterType::Triangle);
    let mut signature = Vec::with_capacity(192 + 24);
    for p in small.pixels() {
        signature.push(((p[0] as u32 + 2 * p[1] as u32 + p[2] as u32) / 4) as u8)
    }
    for p in resize(&small, 4, 3, FilterType::Triangle).pixels() {
        signature.push(((p[0] as i32 - p[1] as i32 + 256) / 2) as u8);
        signature.push(((p[2] as i32 - p[1] as i32 + 256) / 2) as u8)
    }
    let mut hash = 0;
    for row in resize(&small, 9, 8, FilterType::Triangle).rows() {
        let values: Vec<_> = row
            .map(|p| p[0] as u16 + 2 * p[1] as u16 + p[2] as u16)
            .collect();
        for pair in values.windows(2) {
            hash = (hash << 1) | u64::from(pair[0] > pair[1])
        }
    }
    Features {
        subject: None,
        capture: frame.meta,
        focus,
        background,
        noise,
        zone,
        patches,
        signature,
        hash,
        aspect: w as f32 / h as f32,
        direction: (dx - dy).abs() / (dx + dy + 1.),
        mean,
        spread,
        contrast: percentile(&hist, (count * 0.998) as u32)
            - percentile(&hist, (count * 0.002) as u32),
        blacks: hist[..6].iter().sum::<u32>() as f32 / count,
        whites: hist[250..].iter().sum::<u32>() as f32 / count,
    }
}

impl Features {
    // Measure the same subject region across the burst. A high-contrast
    // fence at the edge should not decide between two similar portraits.
    fn subject_detail(&self) -> f32 {
        let (cx, cy) = self.capture.target.unwrap_or((0.5, 0.5));
        let mut detail = 0.;
        let mut weight = 0.;
        for (i, &sample) in self.patches.iter().enumerate() {
            let x = (i % 8) as f32 / 8. + 0.0625;
            let y = (i / 8) as f32 / 8. + 0.0625;
            let w = (1. - (x - cx).hypot(y - cy) * 1.95).max(0.).powi(2);
            if sample > 0 {
                detail += w * sample as f32 / 255.;
                weight += w;
            }
        }
        if weight > 0.5 {
            detail / weight
        } else {
            self.focus
        }
    }
    fn detail(&self) -> f32 {
        125. * self.focus + 40. * self.background
    }
    fn motion_penalty(&self) -> f32 {
        if self.direction > 0.72 && self.focus < 0.47 {
            4.
        } else {
            0.
        }
    }
    pub fn score(&self) -> f32 {
        self.detail() - 1.8 * self.noise - 14. * (self.blacks + self.whites) - self.motion_penalty()
    }
    // Keep the contributions used for ranking available for pairwise explanations.
    pub fn pick_factors(&self) -> [f32; 5] {
        [
            self.detail() * 0.55 + self.subject_detail() * 73.,
            -1.8 * self.noise * 0.55,
            -(14. * 0.55 + 12.) * (self.blacks + self.whites),
            -self.motion_penalty() * 0.55,
            -(self.capture.iso / 400.).max(1.).log2().min(6.),
        ]
    }
    pub fn distance(&self, other: &Self) -> f32 {
        if (self.aspect / other.aspect - 1.).abs() > 0.09 {
            return f32::INFINITY;
        }
        let (mut sum, mut color) = (0., 0.);
        let shift = (self.mean - other.mean).clamp(-40., 40.);
        for (i, (&a, &b)) in self.signature.iter().zip(&other.signature).enumerate() {
            let diff = a as f32 - b as f32;
            if i < 192 {
                sum += (diff - shift).abs()
            } else {
                color += diff.abs()
            }
        }
        sum / 192. + color / 48. + (self.hash ^ other.hash).count_ones() as f32 * 0.32
    }
    pub fn intentional(&self, other: &Self) -> bool {
        let (a, b) = (&self.capture, &other.capture);
        let different = |x: f32, y: f32| x > 0. && y > 0. && (x / y).log2().abs() > 0.25;
        let mut left = false;
        let mut right = false;
        for (x, y) in self.patches.iter().zip(&other.patches) {
            left |= *x > 125 && *x as i32 - *y as i32 > 35;
            right |= *y > 125 && *y as i32 - *x as i32 > 35;
        }
        (self.mean - other.mean).abs() > 10.
            || (a.bias - b.bias).abs() > 0.15
            || different(a.shutter, b.shutter)
            || different(a.aperture, b.aperture)
            || different(a.iso, b.iso)
            || different(a.focal, b.focal)
            || a.shutter >= 0.5
            || b.shutter >= 0.5
            || left && right
    }
}

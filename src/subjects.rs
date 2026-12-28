//! Local subject analysis. Only coarse findings survive the current frame.
mod native;
use image::RgbImage;
use serde::{Deserialize, Serialize};
use std::{path::Path, sync::Mutex};
type Point = (f32, f32);
#[derive(Debug)]
struct Face {
    eyes: [[Point; 2]; 2],
    blink: [f32; 2],
    smile: f32,
    jaw: f32,
    brow: f32,
}
#[derive(Debug)]
struct Object {
    name: String,
    score: f32,
    rect: [f32; 4],
}
#[derive(Default, Debug)]
struct Scene {
    faces: Vec<Face>,
    objects: Vec<Object>,
}

pub struct Analyzer(Mutex<native::Engine>);
impl Analyzer {
    pub fn new(store: &Path) -> Result<Self, String> {
        native::Engine::new(store).map(|engine| Self(Mutex::new(engine)))
    }
    pub fn inspect(&self, img: &RgbImage) -> Result<Findings, String> {
        let scene = self.0.lock().map_err(|_| "Local AI stopped")?.detect(img)?;
        Ok(measure(img, scene))
    }
}
#[derive(Default, Debug, Clone, Serialize, Deserialize)]
pub struct Findings {
    pub subject: String,
    pub faces: usize,
    pub blinks: usize,
    pub partial: usize,
    pub expression: String,
    pub eye_focus: Option<f32>,
    pub subject_focus: Option<f32>,
    pub smile: bool,
}
fn distance([a, b]: [Point; 2]) -> f32 {
    (a.0 - b.0).hypot(a.1 - b.1)
}
fn focus(img: &RgbImage, [left, top, right, bottom]: [f32; 4]) -> Option<f32> {
    let x0 = (left as u32).max(3);
    let y0 = (top as u32).max(3);
    let x1 = (right as u32).min(img.width().saturating_sub(3));
    let y1 = (bottom as u32).min(img.height().saturating_sub(3));
    let light = |x, y| {
        let [r, g, b] = img.get_pixel(x, y).0;
        (r as f32 + 2. * g as f32 + b as f32) * 0.25
    };
    let (mut fine, mut broad, mut count) = (0f32, 0f32, 0);
    for y in y0..y1 {
        for x in x0..x1 {
            let grad = |d| {
                (light(x + d, y) - light(x - d, y))
                    .abs()
                    .max((light(x, y + d) - light(x, y - d)).abs())
            };
            let a = grad(1);
            let b = grad(3);
            if b > 24. && a > b * 0.25 {
                fine += a.min(b);
                broad += b;
                count += 1;
            }
        }
    }
    (count >= 24).then(|| fine / broad)
}
fn eye(img: &RgbImage, points: [Point; 2]) -> Option<f32> {
    let width = distance(points);
    if width < 14. {
        return None;
    }
    let [(x, y), (u, v)] = points;
    let (cx, cy) = ((x + u) * 0.5, (y + v) * 0.5);
    let (rx, ry) = (width * 0.58, width * 0.31 + (y - v).abs() * 0.5);
    focus(img, [cx - rx, cy - ry, cx + rx, cy + ry])
}
fn measure(img: &RgbImage, mut scene: Scene) -> Findings {
    let mut result = Findings {
        faces: scene.faces.len(),
        ..Default::default()
    };
    let area = |o: &Object| {
        let [x, y, u, v] = o.rect;
        (u - x) * (v - y) * o.score
    };
    if let Some(obj) = scene
        .objects
        .iter()
        .max_by(|a, b| area(a).total_cmp(&area(b)))
    {
        result.subject = obj.name.clone();
        let [x, y, u, v] = obj.rect;
        let (dx, dy) = ((u - x) * 0.2, (v - y) * 0.2);
        result.subject_focus = focus(img, [x + dx, y + dy, u - dx, v - dy]);
    }
    let size = |f: &Face| distance([f.eyes[0][0], f.eyes[1][1]]);
    scene.faces.sort_by(|a, b| size(b).total_cmp(&size(a)));
    for face in &scene.faces {
        let [a, b] = face.blink;
        if size(face) < 48. {
            continue;
        }
        if a.min(b) > 0.62 {
            result.blinks += 1
        } else if a.max(b) > 0.65 || a.min(b) > 0.42 {
            result.partial += 1
        }
    }
    if let Some(f) = scene.faces.first() {
        result.subject = "person".into();
        result.eye_focus = f
            .eyes
            .iter()
            .filter_map(|&p| eye(img, p))
            .max_by(f32::total_cmp);
        let [(x, y), (u, v)] = [f.eyes[0][0], f.eyes[1][1]];
        let (cx, cy, w) = ((x + u) * 0.5, (y + v) * 0.5, size(f));
        result.subject_focus = focus(
            img,
            [cx - w * 0.55, cy - w * 0.3, cx + w * 0.55, cy + w * 0.86],
        );
        result.smile = f.smile > 0.55;
        result.expression = if result.smile {
            "Smile"
        } else if f.jaw > 0.42 {
            "Open mouth"
        } else if f.brow > 0.55 {
            "Raised brows"
        } else {
            "No clear expression"
        }
        .into();
    }
    result
}
impl Findings {
    // Relative pick adjustments, never used to assign a move category.
    pub fn factors(&self, prefer_smiles: bool) -> [f32; 4] {
        let detail = |v: Option<f32>| v.map_or(0., |x| (x - 0.5).clamp(-0.2, 0.2));
        [
            detail(self.subject_focus) * 38.,
            detail(self.eye_focus) * 78.,
            if self.blinks > 0 {
                -23.
            } else if self.partial > 0 {
                -5.
            } else {
                0.
            },
            if self.smile && prefer_smiles { 2. } else { 0. },
        ]
    }
    pub fn concern(&self) -> Option<&'static str> {
        if self.blinks > 0 {
            Some("Possible closed eyes. Check whether the expression is intentional.")
        } else if self.partial > 0 {
            Some("Possible blink, wink or squint. Check the eyes.")
        } else if self.eye_focus.is_some_and(|x| x < 0.435) {
            Some("Eye detail looks soft on the main face. Check focus.")
        } else if self.eye_focus.is_none() && self.subject_focus.is_some_and(|x| x < 0.395) {
            Some("The detected subject looks soft. Check focus.")
        } else {
            None
        }
    }
}
#[cfg(test)]
mod tests {
    use super::*;
    #[test]
    fn blinks_include_secondary_faces_and_smiles_are_optional() {
        let face = |size: f32, blink| Face {
            eyes: [[(0., 30.), (20., 30.)], [(size - 20., 30.), (size, 30.)]],
            blink,
            smile: 0.9,
            jaw: 0.,
            brow: 0.,
        };
        let scene = Scene {
            faces: vec![
                face(80., [0.8, 0.9]),
                face(100., [0.1, 0.1]),
                face(70., [0.1, 0.9]),
                face(30., [0.9, 0.9]),
            ],
            objects: vec![],
        };
        let result = measure(&RgbImage::new(120, 100), scene);
        assert_eq!((result.blinks, result.partial), (1, 1));
        assert!(result.concern().unwrap().contains("closed eyes"));
        assert_eq!(result.factors(false)[3], 0.);
        assert!(result.factors(true)[3] > 0.);
        assert!(result.eye_focus.is_none());
    }
    #[test]
    #[ignore = "requires MediaPipe test images under target"]
    fn model_examples() {
        let dir = tempfile::tempdir().unwrap();
        let analyzer = Analyzer::new(dir.path()).unwrap();
        for name in ["portrait", "pets"] {
            let img = image::open(format!("target/{name}.jpg"))
                .unwrap()
                .thumbnail(960, 960)
                .into_rgb8();
            let result = analyzer.inspect(&img).unwrap();
            eprintln!("{name}: {result:?}");
            assert!(!result.subject.is_empty());
            if name == "portrait" {
                assert!(result.faces > 0);
                assert!(result.eye_focus.is_some());
                assert!(result.smile && result.concern().is_none());
                let soft = analyzer.inspect(&image::imageops::blur(&img, 3.)).unwrap();
                eprintln!("blurred: {soft:?}");
                assert!(soft.eye_focus.is_some() && soft.eye_focus < result.eye_focus);
                assert!(soft.concern().is_some());
            }
        }
    }
}

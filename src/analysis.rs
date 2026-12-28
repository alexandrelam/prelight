use crate::{
    library::{self, Options, Photo},
    media,
    rank::{self, Analysis, Decision},
    sorting, vision,
};
use rayon::prelude::*;
use serde::{Deserialize, Serialize};
use std::{
    collections::HashMap,
    fs,
    io::{BufRead, BufReader, Write},
    path::{Path, PathBuf},
    sync::{
        Mutex,
        atomic::{AtomicU8, AtomicUsize, Ordering::Relaxed},
    },
    time::{Duration, Instant},
};

#[derive(Serialize, Default, Clone)]
pub struct Progress {
    stage: String,
    done: usize,
    total: usize,
    eta: Option<u64>,
}
#[derive(Default)]
pub struct Job {
    pub signal: AtomicU8,
    pub progress: Mutex<Progress>,
    clock: Mutex<Option<(Instant, Duration, Option<Instant>)>>,
}
impl Job {
    pub fn control(&self, action: &str) {
        let mut clock = self.clock.lock().unwrap();
        match action {
            "pause" => {
                if self.signal.compare_exchange(0, 1, Relaxed, Relaxed).is_ok()
                    && let Some((_, _, p)) = &mut *clock
                {
                    *p = Some(Instant::now())
                }
            }
            "resume" => {
                if self.signal.compare_exchange(1, 0, Relaxed, Relaxed).is_ok()
                    && let Some((_, delay, p)) = &mut *clock
                    && let Some(t) = p.take()
                {
                    *delay += t.elapsed()
                }
            }
            "cancel" => self.signal.store(2, Relaxed),
            _ => {}
        }
    }
    fn check(&self) -> Result<(), String> {
        while self.signal.load(Relaxed) == 1 {
            std::thread::sleep(Duration::from_millis(80))
        }
        if self.signal.load(Relaxed) == 2 {
            return Err("Cancelled".into());
        }
        Ok(())
    }
    pub fn update(&self, stage: &str, done: usize, total: usize) {
        let mut p = self.progress.lock().unwrap();
        let mut clock = self.clock.lock().unwrap();
        if stage != p.stage {
            *clock = Some((Instant::now(), Duration::ZERO, None))
        } else if done < p.done {
            return;
        }
        let elapsed = clock
            .as_ref()
            .map(|(start, delay, _)| start.elapsed().saturating_sub(*delay).as_secs_f64())
            .unwrap_or_default();
        let eta = (done > 0 && total > done)
            .then(|| (elapsed * (total - done) as f64 / done as f64).ceil() as u64);
        *p = Progress {
            stage: stage.into(),
            done,
            total,
            eta,
        };
    }
}
#[derive(Serialize)]
pub struct Row {
    pub name: String,
    files: Vec<String>,
    bytes: u64,
    locked: bool,
    measurements: Option<Measurements>,
    #[serde(flatten)]
    pub decision: Decision,
}
#[derive(Serialize)]
struct Measurements {
    #[serde(skip_serializing_if = "Option::is_none")]
    subject: Option<crate::subjects::Findings>,
    shadow: f32,
    highlight: f32,
    noise: f32,
    zone: Option<usize>,
    iso: f32,
    shutter: f32,
}
#[derive(Serialize)]
pub struct Report {
    session: String,
    pub root: PathBuf,
    pub rows: Vec<Row>,
    errors: Vec<String>,
    cached: usize,
    #[serde(skip)]
    pub photos: Vec<Photo>,
    pub options: Options,
}

#[derive(Serialize, Deserialize)]
struct Cache {
    key: String,
    features: vision::Features,
}
fn key(p: &Photo) -> String {
    blake3::hash(&serde_json::to_vec(p).unwrap())
        .to_hex()
        .to_string()
}
fn load_cache(path: &Path) -> HashMap<String, vision::Features> {
    let Ok(f) = fs::File::open(path) else {
        return HashMap::new();
    };
    if f.metadata().map_or(true, |m| m.len() > 48 * 1024 * 1024) {
        return HashMap::new();
    }
    BufReader::new(f)
        .lines()
        .map_while(Result::ok)
        .filter_map(|s| serde_json::from_str::<Cache>(&s).ok())
        .map(|r| (r.key, r.features))
        .collect()
}
fn save_cache(path: &Path, photos: &[Photo], data: &[Analysis]) -> std::io::Result<()> {
    let temp = path.with_extension("tmp");
    let mut f = std::io::BufWriter::new(fs::File::create(&temp)?);
    let mut size = 0;
    for (p, a) in photos.iter().zip(data) {
        if let Some(features) = &a.features
            && a.issue.is_none()
        {
            let bytes = serde_json::to_vec(&Cache {
                key: key(p),
                features: features.clone(),
            })?;
            size += bytes.len() + 1;
            if size > 48 * 1024 * 1024 {
                break;
            }
            f.write_all(&bytes)?;
            f.write_all(b"\n")?;
        }
    }
    f.flush()?;
    drop(f);
    fs::rename(temp, path)
}
fn shape(p: &Photo) -> Vec<(String, u64)> {
    p.files.iter().map(|f| (f.role(), f.stamp.size)).collect()
}
pub fn run(root: PathBuf, options: Options, store: &Path, job: &Job) -> Result<Report, String> {
    let library = library::scan(&root, &options, |n| {
        job.update("Finding photographs", n, 0);
        job.check()
    })?;
    let photos = library.photos;
    let mut errors = library.errors;
    if photos.is_empty() {
        return Err(errors.pop().unwrap_or_else(|| {
            "No ARW or JPEG photographs found. Check the folder and subfolder setting.".into()
        }));
    }
    let path = store.join(if options.ai {
        "features-ai-v1.jsonl"
    } else {
        "features-v1.jsonl"
    });
    let cache = load_cache(&path);
    let analyzer = if options.ai && photos.iter().any(|p| !cache.contains_key(&key(p))) {
        job.update("Starting local subject and face analysis", 0, photos.len());
        Some(crate::subjects::Analyzer::new(store).map_err(|e| {
            format!("Local AI unavailable. Turn off Local AI to use technical checks only. {e}")
        })?)
    } else {
        None
    };
    let mut sizes = HashMap::new();
    if options.on("Duplicates") {
        for p in &photos {
            *sizes.entry(shape(p)).or_insert(0usize) += 1
        }
    }
    let done = AtomicUsize::new(0);
    let cached = AtomicUsize::new(0);
    let total = photos.len();
    let pool = rayon::ThreadPoolBuilder::new()
        .num_threads(
            std::thread::available_parallelism()
                .map_or(2, |n| n.get().saturating_sub(1).clamp(1, 6)),
        )
        .build()
        .map_err(|e| e.to_string())?;
    let stage = if analyzer.is_some() {
        "Checking subjects, eyes and image quality"
    } else {
        "Analyzing photographs"
    };
    job.update(stage, 0, total);
    let data: Vec<Analysis> = pool.install(|| {
        photos
            .par_iter()
            .map(|p| {
                job.check()?;
                let (features, mut issue) = if let Some(f) = cache.get(&key(p)) {
                    cached.fetch_add(1, Relaxed);
                    (Some(f.clone()), None)
                } else {
                    match std::panic::catch_unwind(|| {
                        media::load(p, 960).map(|mut frame| {
                            let mut warning = frame.warning.take();
                            let subject =
                                analyzer
                                    .as_ref()
                                    .and_then(|ai| match ai.inspect(&frame.rgb) {
                                        Ok(s) => Some(s),
                                        Err(e) => {
                                            warning.get_or_insert_with(|| {
                                                format!("Local AI could not assess this frame. {e}")
                                            });
                                            None
                                        }
                                    });
                            let mut f = vision::extract(frame);
                            f.subject = subject;
                            (Some(f), warning)
                        })
                    }) {
                        Ok(Ok(pair)) => pair,
                        Ok(Err(e)) => (None, Some(e)),
                        Err(_) => (None, Some("Decoder failed on this image".into())),
                    }
                };
                let mut digest = None;
                if issue.is_none() && sizes.get(&shape(p)).is_some_and(|&n| n > 1) {
                    let mut identity = String::new();
                    for f in &p.files {
                        job.check()?;
                        match sorting::digest(&f.path) {
                            Ok(hash) => {
                                identity.push_str(&f.role());
                                identity.push_str(&hash)
                            }
                            Err(e) => {
                                issue = Some(e.to_string());
                                break;
                            }
                        }
                    }
                    if issue.is_none() {
                        digest = Some(identity)
                    }
                }
                job.update(stage, done.fetch_add(1, Relaxed) + 1, total);
                Ok::<_, String>(Analysis {
                    features,
                    issue,
                    digest,
                })
            })
            .collect::<Result<_, _>>()
    })?;
    job.check()?;
    job.update("Comparing similar shots", 0, total);
    let decisions = rank::rank(&photos, &data, &options, |n| {
        job.update("Comparing similar shots", n.min(total), total);
        job.check()
    })?;
    if let Err(e) = save_cache(&path, &photos, &data) {
        errors.push(format!("Could not save local analysis cache: {e}"))
    }
    job.check()?;
    let rows = photos
        .iter()
        .zip(decisions)
        .zip(data)
        .map(|((p, decision), a)| {
            let name = p
                .primary()
                .path
                .strip_prefix(&root)
                .unwrap()
                .to_string_lossy()
                .to_string();
            if let Some(issue) = a.issue {
                errors.push(format!("{name}: {issue}"))
            }
            if p.blocked {
                errors.push(format!(
                    "{name}: Ambiguous set or incomplete folder. Locked in place."
                ))
            }
            Row {
                name,
                bytes: p.size(),
                locked: p.blocked,
                measurements: a.features.map(|f| Measurements {
                    subject: f.subject,
                    shadow: f.blacks,
                    highlight: f.whites,
                    noise: f.noise,
                    zone: (f.focus > 0.).then_some(f.zone),
                    iso: f.capture.iso,
                    shutter: f.capture.shutter,
                }),
                files: p
                    .files
                    .iter()
                    .map(|m| m.path.file_name().unwrap().to_string_lossy().into())
                    .collect(),
                decision,
            }
        })
        .collect();
    let mut fingerprint = blake3::Hasher::new();
    serde_json::to_writer(&mut fingerprint, &(&photos, &options, &rows))
        .map_err(|e| e.to_string())?;
    Ok(Report {
        session: fingerprint.finalize().to_hex().to_string(),
        root,
        rows,
        photos,
        options,
        errors,
        cached: cached.load(Relaxed),
    })
}

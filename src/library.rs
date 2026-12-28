use serde::{Deserialize, Serialize};
use std::{
    collections::BTreeMap,
    fs, io,
    os::windows::fs::MetadataExt,
    path::{Path, PathBuf},
};

pub const MARKER: &str = ".prelight-output";
pub const CATEGORIES: [&str; 8] = [
    "Blur",
    "Exposure",
    "Noise",
    "Other",
    "Duplicates",
    "Redundant",
    "Uncertain",
    "Manual",
];

#[derive(Clone, Deserialize, Serialize, Debug)]
pub struct Options {
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub ai: bool,
    #[serde(default, skip_serializing_if = "std::ops::Not::not")]
    pub prefer_smiles: bool,
    pub mode: i32,
    pub grouping: u8,
    pub blur: i32,
    pub exposure: i32,
    pub similarity: i32,
    pub minimum: usize,
    pub enabled: Vec<String>,
    pub moves: Vec<String>,
    pub recursive: bool,
    pub rejected: String,
    pub uncertain: String,
    pub separate: bool,
}
impl Options {
    pub fn validate(&self) -> Result<(), String> {
        if !(-1..=1).contains(&self.mode)
            || self.grouping > 2
            || [self.blur, self.exposure, self.similarity]
                .iter()
                .any(|i| !(0..=100).contains(i))
            || !(1..=100).contains(&self.minimum)
        {
            return Err("Invalid analysis settings".into());
        }
        for name in [&self.rejected, &self.uncertain] {
            let base = name.split('.').next().unwrap().trim().to_uppercase();
            if name.trim() != name
                || name.is_empty()
                || name.len() > 80
                || name.starts_with('.')
                || name.ends_with('.')
                || name.contains(['<', '>', ':', '"', '/', '\\', '|', '?', '*', '~'])
                || name.chars().any(char::is_control)
                || matches!(
                    base.as_str(),
                    "CON" | "PRN" | "AUX" | "NUL" | "CONIN$" | "CONOUT$"
                )
                || (base.chars().count() == 4
                    && (base.starts_with("COM") || base.starts_with("LPT")))
            {
                return Err("Use a simple folder name without paths or special characters.".into());
            }
        }
        if self.rejected.to_lowercase() == self.uncertain.to_lowercase() {
            return Err("Use different names for the two folders.".into());
        }
        Ok(())
    }
    pub fn on(&self, kind: &str) -> bool {
        self.enabled.iter().any(|s| s == kind)
    }
    pub fn selected(&self, kind: &str) -> bool {
        CATEGORIES.contains(&kind) && self.moves.iter().any(|s| s == kind)
    }
}

#[derive(Clone, Serialize, Deserialize, PartialEq, Eq, Debug)]
pub struct Stamp {
    pub size: u64,
    pub modified: u64,
    created: u64,
}
impl Stamp {
    pub fn read(path: &Path) -> io::Result<Self> {
        let m = fs::symlink_metadata(path)?;
        if !m.is_file() || link(&m) {
            return Err(io::Error::other("Not an ordinary file"));
        }
        Ok(Self {
            size: m.len(),
            modified: m.last_write_time(),
            created: m.creation_time(),
        })
    }
}
pub fn link(m: &fs::Metadata) -> bool {
    m.file_attributes() & 0x400 != 0
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Member {
    pub path: PathBuf,
    pub stamp: Stamp,
}
impl Member {
    pub fn role(&self) -> String {
        let suffix = self.ext();
        if self.jpeg() {
            return "jpg".into();
        }
        if !self.raw()
            && let Some((_, parent)) = companion_target(&self.path)
        {
            return format!("{parent}.{suffix}");
        }
        suffix
    }
    pub fn ext(&self) -> String {
        ext(&self.path)
    }
    pub fn jpeg(&self) -> bool {
        matches!(self.ext().as_str(), "jpg" | "jpeg")
    }
    pub fn raw(&self) -> bool {
        self.ext() == "arw"
    }
}
#[derive(Clone, Debug, Serialize, Deserialize, PartialEq, Eq)]
pub struct Photo {
    pub files: Vec<Member>,
    pub blocked: bool,
}
impl Photo {
    pub fn raw(&self) -> Option<&Member> {
        self.files.iter().find(|f| f.raw())
    }
    pub fn jpeg(&self) -> Option<&Member> {
        self.files.iter().find(|f| f.jpeg())
    }
    pub fn primary(&self) -> &Member {
        self.jpeg().or_else(|| self.raw()).unwrap()
    }
    pub fn size(&self) -> u64 {
        self.files.iter().map(|m| m.stamp.size).sum()
    }
    pub fn edited(&self) -> bool {
        self.files.iter().any(|f| {
            matches!(
                f.ext().as_str(),
                "xmp" | "dop" | "pp3" | "cos" | "on1" | "aae"
            )
        })
    }
    pub fn time(&self) -> i64 {
        (self.primary().stamp.modified / 10_000_000) as i64 - 11644473600
    }
}
fn ext(p: &Path) -> String {
    p.extension()
        .and_then(|v| v.to_str())
        .unwrap_or_default()
        .to_ascii_lowercase()
}
fn companion_target(path: &Path) -> Option<(&Path, &'static str)> {
    let stem = Path::new(path.file_stem()?);
    let target = match ext(stem).as_str() {
        "arw" => "arw",
        "jpg" | "jpeg" => "jpg",
        _ => return None,
    };
    Some((Path::new(stem.file_stem()?), target))
}
pub fn key(p: &Path) -> Option<String> {
    let mut stem = Path::new(p.file_stem()?);
    match ext(p).as_str() {
        "jpg" | "jpeg" | "arw" => {}
        "xmp" | "dop" | "pp3" | "cos" | "on1" | "aae" | "thm" | "wav" | "xml" | "srf" | "hif"
        | "heic" | "json" | "iptc" => {
            if let Some((base, _)) = companion_target(p) {
                stem = base
            }
        }
        _ => return None,
    }
    Some(stem.to_str()?.to_lowercase())
}

#[derive(Default)]
pub struct Library {
    pub photos: Vec<Photo>,
    pub errors: Vec<String>,
}
pub fn scan(
    root: &Path,
    opt: &Options,
    mut checkpoint: impl FnMut(usize) -> Result<(), String>,
) -> Result<Library, String> {
    opt.validate()?;
    if !root.is_dir()
        || root.to_str().is_none()
        || root.join(MARKER).try_exists().map_err(|e| e.to_string())?
    {
        return Err("Choose a readable source folder outside a Prelight output folder.".into());
    }
    let mut dirs = vec![root.to_owned()];
    let mut lib = Library::default();
    // A user-chosen destination can coincide with an unprocessed folder.
    // Only the two reserved names and directories we marked may be skipped.
    let ignore = ["_rejected", "_uncertain"];
    while let Some(dir) = dirs.pop() {
        checkpoint(lib.photos.len())?;
        let mut groups = BTreeMap::<String, Photo>::new();
        let mut incomplete = false;
        let entries = match fs::read_dir(&dir) {
            Ok(it) => it,
            Err(e) => {
                lib.errors.push(format!("{}: {e}", dir.display()));
                continue;
            }
        };
        for (i, item) in entries.enumerate() {
            if i % 128 == 0 {
                checkpoint(lib.photos.len() + groups.len())?;
            }
            let visit = || -> io::Result<()> {
                let entry = item?;
                let path = entry.path();
                let m = entry.metadata()?;
                let name = entry
                    .file_name()
                    .into_string()
                    .map_err(|_| io::Error::other("Invalid Windows filename"))?;
                if link(&m) {
                    if key(&path).is_some() {
                        return Err(io::Error::other(format!("Skipped link {name}")));
                    }
                    return Ok(());
                }
                if m.is_dir() {
                    if opt.recursive
                        && !ignore.contains(&name.to_lowercase().as_str())
                        && !path.join(MARKER).try_exists()?
                    {
                        dirs.push(path)
                    }
                } else if let Some(k) = key(&path) {
                    let photo = groups.entry(k).or_insert_with(|| Photo {
                        files: vec![],
                        blocked: false,
                    });
                    photo.files.push(Member {
                        stamp: Stamp::read(&path)?,
                        path,
                    });
                }
                Ok(())
            };
            if let Err(e) = visit() {
                incomplete = true;
                lib.errors.push(format!("{}: {e}", dir.display()))
            }
        }
        for mut p in groups.into_values() {
            if p.jpeg().is_none() && p.raw().is_none() {
                continue;
            }
            p.files.sort_by_key(|m| (m.ext(), m.path.clone()));
            p.blocked = incomplete
                || p.files.iter().filter(|m| m.jpeg()).count() > 1
                || p.files.iter().filter(|m| m.raw()).count() > 1;
            lib.photos.push(p)
        }
    }
    lib.photos
        .sort_by(|a, b| a.primary().path.cmp(&b.primary().path));
    Ok(lib)
}

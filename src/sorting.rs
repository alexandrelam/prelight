use crate::library::{self, MARKER, Member, Options, Photo, Stamp};
use serde::{Deserialize, Serialize};
use std::{
    collections::{BTreeSet, HashMap, HashSet},
    fs::{self, File},
    io::{self, Read, Write},
    os::windows::ffi::OsStrExt,
    path::{Path, PathBuf},
    time::SystemTime,
};
use windows_sys::Win32::Storage::FileSystem::{MOVEFILE_WRITE_THROUGH, MoveFileExW};
type Result<T> = std::result::Result<T, String>;

pub fn digest(path: &Path) -> io::Result<String> {
    let mut file = File::open(path)?;
    let mut hash = blake3::Hasher::new();
    let mut buf = vec![0; 256 * 1024];
    loop {
        let n = file.read(&mut buf)?;
        if n == 0 {
            break;
        }
        hash.update(&buf[..n]);
    }
    Ok(hash.finalize().to_hex().to_string())
}
fn exists(p: &Path) -> Result<bool> {
    match fs::symlink_metadata(p) {
        Ok(m) if library::link(&m) => Err(format!("Refusing a link or junction: {}", p.display())),
        Ok(_) => Ok(true),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(false),
        Err(e) => Err(format!("{}: {e}", p.display())),
    }
}
// No REPLACE_EXISTING or COPY_ALLOWED. A collision, including one racing
// preflight, must fail at the OS rename itself, even during restoration.
fn rename(from: &Path, to: &Path) -> Result<()> {
    let wide = |p: &Path| p.as_os_str().encode_wide().chain([0]).collect::<Vec<_>>();
    let a = wide(from);
    let b = wide(to);
    // SAFETY: both paths are NUL-terminated UTF-16 and live through the call.
    if unsafe { MoveFileExW(a.as_ptr(), b.as_ptr(), MOVEFILE_WRITE_THROUGH) } == 0 {
        return Err(format!(
            "{} → {}: {}",
            from.display(),
            to.display(),
            io::Error::last_os_error()
        ));
    }
    Ok(())
}
fn create(path: &Path, bytes: &[u8]) -> Result<()> {
    let write = || {
        let mut f = File::create_new(path)?;
        f.write_all(bytes)?;
        f.sync_all()
    };
    write().map_err(|e| format!("{}: {e}", path.display()))
}
fn check_chain(root: &Path, path: &Path) -> Result<()> {
    if !path.starts_with(root) || !root.is_dir() || !exists(root)? {
        return Err(format!("Source unavailable: {}", root.display()));
    }
    for p in path.ancestors().skip(1).take_while(|p| *p != root) {
        if exists(p)? && !p.is_dir() {
            return Err(format!("Expected directory at {}", p.display()));
        }
    }
    Ok(())
}
#[derive(Serialize, Deserialize)]
struct Change {
    from: Member,
    to: PathBuf,
    hash: String,
}
#[derive(Serialize, Deserialize)]
pub struct Plan {
    root: PathBuf,
    count: usize,
    changes: Vec<Change>,
    folders: BTreeSet<PathBuf>,
    markers: BTreeSet<PathBuf>,
}
#[derive(Serialize)]
pub struct Record {
    pub id: String,
    pub root: PathBuf,
    pub count: usize,
    pub state: String,
}
pub fn history(store: &Path) -> Result<Vec<Record>> {
    let mut rows = vec![];
    for item in fs::read_dir(store).map_err(|e| e.to_string())? {
        let path = item.map_err(|e| e.to_string())?.path();
        let state = path
            .extension()
            .and_then(|v| v.to_str())
            .unwrap_or_default();
        if !matches!(state, "moving" | "sorted" | "undoing" | "restored") {
            continue;
        }
        let plan = read(&path)?;
        rows.push(Record {
            id: path.file_name().unwrap().to_string_lossy().into(),
            root: plan.root,
            count: plan.count,
            state: state.into(),
        })
    }
    rows.sort_by(|a, b| b.id.cmp(&a.id));
    Ok(rows)
}
fn read(path: &Path) -> Result<Plan> {
    serde_json::from_slice(&fs::read(path).map_err(|e| e.to_string())?)
        .map_err(|e| format!("Cannot read journal {}: {e}", path.display()))
}
fn verify(m: &Member) -> Result<()> {
    if Stamp::read(&m.path).ok().as_ref() != Some(&m.stamp) {
        return Err(format!(
            "File changed or missing. Analyze again: {}",
            m.path.display()
        ));
    }
    Ok(())
}
type Names = HashMap<PathBuf, HashMap<String, Vec<PathBuf>>>;
fn names<'a>(cache: &'a mut Names, path: &Path) -> Result<&'a [PathBuf]> {
    let dir = path.parent().ok_or("Missing parent")?;
    if !cache.contains_key(dir) {
        let mut map = HashMap::<String, Vec<PathBuf>>::new();
        if exists(dir)? {
            for entry in fs::read_dir(dir).map_err(|e| e.to_string())? {
                let p = entry.map_err(|e| e.to_string())?.path();
                if let Some(key) = library::key(&p) {
                    map.entry(key).or_default().push(p)
                }
            }
        }
        cache.insert(dir.into(), map);
    }
    Ok(cache[dir]
        .get(&library::key(path).ok_or("Unknown companion")?)
        .map_or(&[], Vec::as_slice))
}

pub fn prepare(
    root: &Path,
    photos: &[Photo],
    categories: &[String],
    opt: &Options,
    mut progress: impl FnMut(usize),
) -> Result<Plan> {
    opt.validate()?;
    if photos.len() != categories.len() {
        return Err("Results changed. Analyze again.".into());
    }
    let mut plan = Plan {
        root: root.into(),
        count: 0,
        changes: vec![],
        folders: BTreeSet::new(),
        markers: BTreeSet::new(),
    };
    let mut cache = Names::new();
    let mut planned = HashSet::new();
    for (i, (p, cat)) in photos.iter().zip(categories).enumerate() {
        progress(i);
        // Verify retained alternatives too. A missing best shot invalidates the plan.
        if p.blocked {
            continue;
        }
        for m in &p.files {
            verify(m)?
        }
        if !opt.selected(cat) {
            continue;
        }
        let dir = p.primary().path.parent().unwrap();
        let relative = dir
            .strip_prefix(root)
            .map_err(|_| "Outside selected folder")?;
        let uncertain = cat == "Uncertain";
        let top = root.join(if uncertain {
            &opt.uncertain
        } else {
            &opt.rejected
        });
        let mut target = top.clone();
        if !uncertain && opt.separate {
            target.push(if cat == "Blur" { "Blurry" } else { cat })
        }
        target.push(relative);
        let marker = top.join(MARKER);
        if exists(&top)?
            && !exists(&marker)?
            && !matches!(
                top.file_name().and_then(|n| n.to_str()),
                Some("_Rejected" | "_Uncertain")
            )
        {
            return Err(format!(
                "Custom destination already exists. Choose a new name: {}",
                top.display()
            ));
        }
        let siblings = names(&mut cache, &p.primary().path)?;
        if siblings.len() != p.files.len()
            || siblings
                .iter()
                .any(|s| !p.files.iter().any(|m| m.path == *s))
        {
            return Err(format!(
                "Photo companions changed. Analyze again: {}",
                p.primary().path.display()
            ));
        }
        for folder in target.ancestors().take_while(|d| *d != root) {
            if !exists(folder)? {
                plan.folders.insert(folder.to_owned());
                plan.markers.insert(folder.join(MARKER));
            }
        }
        for member in &p.files {
            let to = target.join(member.path.file_name().unwrap());
            check_chain(root, &member.path)?;
            check_chain(root, &to)?;
            if exists(&to)?
                || !names(&mut cache, &to)?.is_empty()
                || !planned.insert(to.to_string_lossy().to_lowercase())
            {
                return Err(format!(
                    "Destination collision. Nothing moved: {}",
                    to.display()
                ));
            }
            let hash = digest(&member.path)
                .map_err(|e| format!("Cannot verify {}: {e}", member.path.display()))?;
            plan.changes.push(Change {
                from: member.clone(),
                to,
                hash,
            });
        }
        plan.count += 1
    }
    if plan.count == 0 {
        return Err("There are no photos selected for moving.".into());
    }
    Ok(plan)
}
pub fn persist(store: &Path, plan: &Plan) -> Result<PathBuf> {
    let id = SystemTime::now()
        .duration_since(SystemTime::UNIX_EPOCH)
        .unwrap_or_default()
        .as_millis();
    let journal = store.join(format!("{id}.moving"));
    let pending = journal.with_extension("pending");
    create(
        &pending,
        &serde_json::to_vec(plan).map_err(|e| e.to_string())?,
    )?;
    rename(&pending, &journal)?;
    Ok(journal)
}
impl Plan {
    fn directories(&self, journal: &Path) -> Result<()> {
        for folder in &self.folders {
            check_chain(&self.root, folder)?;
            fs::create_dir(folder).map_err(|e| format!("{}: {e}", folder.display()))?;
            // A planned path is not proof of ownership after a crash or collision.
            create(
                &folder.join(MARKER),
                journal.file_stem().unwrap().as_encoded_bytes(),
            )?
        }
        Ok(())
    }
    fn execute(&self, journal: &Path, mut progress: impl FnMut(usize, usize)) -> Result<()> {
        self.directories(journal)?;
        for (i, c) in self.changes.iter().enumerate() {
            progress(i, self.changes.len());
            check_chain(&self.root, &c.from.path)?;
            check_chain(&self.root, &c.to)?;
            verify(&c.from)?;
            rename(&c.from.path, &c.to)?;
        }
        rename(journal, &journal.with_extension("sorted"))
    }
    pub fn apply(&self, store: &Path, progress: impl FnMut(usize, usize)) -> Result<String> {
        let journal = persist(store, self)?;
        if let Err(e) = self.execute(&journal, progress) {
            return match restore(&journal, |_, _| {}) {
                Ok(_) => Err(format!("{e}. Original locations restored.")),
                Err(r) => Err(format!("{e}. Interrupted. Open History to recover. {r}")),
            };
        }
        Ok(journal
            .with_extension("sorted")
            .file_name()
            .unwrap()
            .to_string_lossy()
            .into_owned())
    }
}
pub fn restore(path: &Path, mut progress: impl FnMut(usize, usize)) -> Result<()> {
    let plan = read(path)?;
    let state = path.extension().unwrap().to_str().unwrap();
    if !matches!(state, "moving" | "sorted" | "undoing") {
        return Err("Already restored".into());
    }
    let mut cache = Names::new();
    let mut pending = vec![];
    let valid: HashSet<_> = plan.changes.iter().map(|c| &c.from.path).collect();
    let destinations: HashSet<_> = plan.changes.iter().map(|c| &c.to).collect();
    for (i, c) in plan.changes.iter().enumerate() {
        progress(i, 2 * plan.changes.len());
        let src = &c.from.path;
        check_chain(&plan.root, src)?;
        check_chain(&plan.root, &c.to)?;
        if !src.parent().unwrap().is_dir()
            || names(&mut cache, src)?.iter().any(|p| !valid.contains(p))
        {
            return Err(format!(
                "Original directory missing or conflicting companions at {}",
                src.display()
            ));
        }
        let file = match (exists(src)?, exists(&c.to)?) {
            (true, false) if state != "sorted" => src,
            // A destination can appear after preflight. If our original is
            // still here, verify it below and leave the other file alone.
            (true, true) if state == "moving" && verify(&c.from).is_ok() => src,
            (false, true) => {
                if names(&mut cache, &c.to)?
                    .iter()
                    .any(|p| !destinations.contains(p))
                {
                    return Err(format!(
                        "New companion in the sorting folder. Check files beside {}",
                        c.to.display()
                    ));
                }
                pending.push(c);
                &c.to
            }
            _ => {
                return Err(format!(
                    "Conflict or missing file. Check {} and {}",
                    src.display(),
                    c.to.display()
                ));
            }
        };
        if digest(file).map_err(|e| e.to_string())? != c.hash {
            return Err(format!("File contents changed: {}", file.display()));
        }
    }
    // Keep the original state throughout a rollback. A second interruption
    // must not make an unrelated destination look like a completed move.
    let undo = if state == "moving" {
        path.to_owned()
    } else {
        path.with_extension("undoing")
    };
    if path != undo {
        rename(path, &undo)?
    }
    for (i, c) in pending.iter().rev().enumerate() {
        progress(i + plan.changes.len(), 2 * plan.changes.len());
        check_chain(&plan.root, &c.from.path)?;
        check_chain(&plan.root, &c.to)?;
        rename(&c.to, &c.from.path)?;
    }
    for dir in plan.folders.iter().rev() {
        let marker = dir.join(MARKER);
        if plan.markers.contains(&marker)
            && exists(&marker)?
            && fs::read(&marker).ok().as_deref()
                == Some(path.file_stem().unwrap().as_encoded_bytes())
            && fs::read_dir(dir).is_ok_and(|it| it.count() == 1)
            && fs::remove_file(marker).is_ok()
        {
            let _ = fs::remove_dir(dir);
        }
    }
    rename(&undo, &path.with_extension("restored"))
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tests::options;
    use tempfile::TempDir;
    fn setup() -> (TempDir, PathBuf, PathBuf, Vec<Photo>) {
        let tmp = tempfile::tempdir().unwrap();
        let root = tmp.path().join("trip");
        let store = tmp.path().join("journal");
        fs::create_dir(&store).unwrap();
        fs::create_dir(&root).unwrap();
        for f in ["A.ARW", "a.jpg", "A.ARW.xmp"] {
            fs::write(root.join(f), f).unwrap()
        }
        let photos = library::scan(&root, &options(), |_| Ok(())).unwrap().photos;
        (tmp, root, store, photos)
    }
    #[test]
    fn move_and_undo() {
        let (_t, root, store, p) = setup();
        let plan = prepare(&root, &p, &["Blur".into()], &options(), |_| {}).unwrap();
        plan.apply(&store, |_, _| {}).unwrap();
        assert!(!root.join("A.ARW").exists());
        assert_eq!(
            fs::read_dir(root.join("_Rejected/Blurry")).unwrap().count(),
            4 // Three photo files and the ownership marker.
        );
        assert!(
            library::scan(&root, &options(), |_| Ok(()))
                .unwrap()
                .photos
                .is_empty()
        );
        restore(&store.join(&history(&store).unwrap()[0].id), |_, _| {}).unwrap();
        assert_eq!(fs::read_dir(&root).unwrap().count(), 3);
        for f in &p[0].files {
            assert_eq!(
                fs::read_to_string(&f.path).unwrap(),
                f.path.file_name().unwrap().to_str().unwrap()
            )
        }
    }
    #[test]
    fn rollback_and_recovery_leave_unclaimed_directories_alone() {
        let (_t, root, store, p) = setup();
        let plan = prepare(&root, &p, &["Blur".into()], &options(), |_| {}).unwrap();
        let top = root.join("_Rejected");
        fs::create_dir(&top).unwrap();
        assert!(plan.apply(&store, |_, _| {}).is_err());
        assert!(top.is_dir());
        assert_eq!(history(&store).unwrap()[0].state, "restored");

        let recovery_store = tempfile::tempdir().unwrap();
        let journal = persist(recovery_store.path(), &plan).unwrap();
        let nested = top.join("Blurry");
        fs::create_dir(&nested).unwrap();
        restore(&journal, |_, _| {}).unwrap();
        assert!(nested.is_dir());
    }
    #[test]
    fn no_overwrite_even_when_racing() {
        let (_t, root, _, p) = setup();
        fs::create_dir_all(root.join("_Rejected/Blurry")).unwrap();
        let target = root.join("_Rejected/Blurry/a.jpg");
        fs::write(&target, "existing").unwrap();
        assert!(prepare(&root, &p, &["Blur".into()], &options(), |_| {}).is_err());
        assert!(rename(&root.join("a.jpg"), &target).is_err());
        assert_eq!(fs::read_to_string(target).unwrap(), "existing");
        assert_eq!(fs::read_to_string(root.join("a.jpg")).unwrap(), "a.jpg");
    }
    #[test]
    fn recovery_after_partial_pair_and_interrupted_undo() {
        let (_t, root, store, p) = setup();
        let plan = prepare(&root, &p, &["Blur".into()], &options(), |_| {}).unwrap();
        let path = persist(&store, &plan).unwrap();
        plan.directories(&path).unwrap();
        let c = &plan.changes[0];
        rename(&c.from.path, &c.to).unwrap();
        restore(&path, |_, _| {}).unwrap();
        assert!(c.from.path.exists());
        let path = persist(&store, &plan).unwrap();
        plan.execute(&path, |_, _| {}).unwrap();
        rename(
            &path.with_extension("sorted"),
            &path.with_extension("undoing"),
        )
        .unwrap();
        rename(&c.to, &c.from.path).unwrap();
        restore(&path.with_extension("undoing"), |_, _| {}).unwrap();
        assert_eq!(fs::read_dir(root).unwrap().count(), 3);
    }
    #[test]
    fn late_collision_rolls_back_the_already_moved_raw() {
        let (_t, root, store, p) = setup();
        let plan = prepare(&root, &p, &["Blur".into()], &options(), |_| {}).unwrap();
        let target = plan.changes[1].to.clone();
        let err = plan
            .apply(&store, |i, _| {
                if i == 1 {
                    fs::write(&target, "other photo").unwrap()
                }
            })
            .unwrap_err();
        assert!(err.contains("Original locations restored"), "{err}");
        assert_eq!(fs::read_to_string(target).unwrap(), "other photo");
        for f in &p[0].files {
            assert!(f.path.exists())
        }
        assert_eq!(history(&store).unwrap()[0].state, "restored");
    }
    #[test]
    fn recovery_waits_for_missing_drive() {
        let (tmp, root, store, p) = setup();
        let plan = prepare(&root, &p, &["Blur".into()], &options(), |_| {}).unwrap();
        let path = persist(&store, &plan).unwrap();
        plan.directories(&path).unwrap();
        let c = &plan.changes[0];
        rename(&c.from.path, &c.to).unwrap();
        let disconnected = tmp.path().join("unavailable");
        rename(&root, &disconnected).unwrap();
        assert!(restore(&path, |_, _| {}).is_err());
        assert!(!root.exists() && path.exists());
        rename(&disconnected, &root).unwrap();
        restore(&path, |_, _| {}).unwrap();
        assert!(c.from.path.exists());
    }
    #[test]
    fn undo_does_not_orphan_new_sidecars() {
        let (_t, root, store, p) = setup();
        let plan = prepare(&root, &p, &["Blur".into()], &options(), |_| {}).unwrap();
        plan.apply(&store, |_, _| {}).unwrap();
        let path = store.join(&history(&store).unwrap()[0].id);
        fs::write(root.join("_Rejected/Blurry/a.jpg.xmp"), "edit").unwrap();
        assert!(restore(&path, |_, _| {}).is_err());
        assert!(plan.changes.iter().all(|c| c.to.exists()));
    }
    #[test]
    fn undo_rejects_replaced_files_and_conflicts() {
        let (_t, root, store, p) = setup();
        let plan = prepare(&root, &p, &["Blur".into()], &options(), |_| {}).unwrap();
        plan.apply(&store, |_, _| {}).unwrap();
        let path = store.join(&history(&store).unwrap()[0].id);
        fs::write(root.join("A.ARW"), "new").unwrap();
        assert!(restore(&path, |_, _| {}).is_err());
        assert_eq!(fs::read_to_string(root.join("A.ARW")).unwrap(), "new");
        fs::remove_file(root.join("A.ARW")).unwrap();
        fs::write(&plan.changes[0].to, "replacement").unwrap();
        assert!(restore(&path, |_, _| {}).is_err());
    }
}

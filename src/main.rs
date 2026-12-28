#![cfg_attr(not(debug_assertions), windows_subsystem = "windows")]
mod analysis;
mod library;
mod lightroom;
mod media;
mod rank;
mod scenes;
mod sorting;
mod subjects;
mod vision;

use analysis::{Job, Progress, Report};
use base64::{Engine, engine::general_purpose::STANDARD};
use library::{CATEGORIES, Options};
use std::{
    fs::{self, File},
    path::PathBuf,
    sync::{Arc, Mutex},
};
use tauri::{Manager, State};

struct App {
    store: PathBuf,
    _exclusive: File,
    report: Mutex<Option<Arc<Report>>>,
    active: Mutex<Option<(Arc<Job>, bool)>>,
}
type Shared = Arc<App>;
struct Task {
    app: Shared,
    job: Arc<Job>,
}
impl Drop for Task {
    fn drop(&mut self) {
        *self.app.active.lock().unwrap() = None
    }
}
fn start(state: &Shared, writing: bool) -> Result<Task, String> {
    let mut slot = state.active.lock().unwrap();
    if slot.is_some() {
        return Err("Another operation is in progress.".into());
    }
    let job = Arc::new(Job::default());
    *slot = Some((job.clone(), writing));
    Ok(Task {
        app: state.clone(),
        job,
    })
}
fn report(state: &App) -> Result<Arc<Report>, String> {
    state
        .report
        .lock()
        .unwrap()
        .clone()
        .ok_or_else(|| "Run a new analysis.".into())
}
fn require_recovered(state: &App) -> Result<(), String> {
    if sorting::history(&state.store)?
        .iter()
        .any(|r| matches!(r.state.as_str(), "moving" | "undoing"))
    {
        return Err("Recover the interrupted operation in History first.".into());
    }
    Ok(())
}
#[tauri::command]
async fn choose() -> Result<Option<PathBuf>, String> {
    Ok(rfd::AsyncFileDialog::new()
        .set_title("Select photo folder")
        .pick_folder()
        .await
        .map(|p| p.path().to_owned()))
}
#[tauri::command]
async fn export_groups(
    state: State<'_, Shared>,
    picks: Vec<usize>,
    selection: Option<lightroom::Selection>,
) -> Result<Option<PathBuf>, String> {
    let task = start(&state, true)?;
    let report = report(&task.app)?;
    let manifest = match selection {
        Some(s) => s.manifest(&report, &picks)?,
        None => lightroom::manifest(&report, &picks)?,
    };
    let label = report
        .root
        .file_name()
        .unwrap_or_default()
        .to_string_lossy();
    let Some(file) = rfd::AsyncFileDialog::new()
        .set_title("Export groups for Lightroom Classic")
        .add_filter("Prelight groups", &["prelight"])
        .set_file_name(format!("{label}.prelight"))
        .save_file()
        .await
    else {
        return Ok(None);
    };
    let path = file.path().to_owned();
    tauri::async_runtime::spawn_blocking(move || {
        lightroom::save(&path, &manifest)?;
        Ok(Some(path))
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
fn progress(state: State<Shared>) -> Option<Progress> {
    state
        .active
        .lock()
        .unwrap()
        .as_ref()
        .map(|(job, _)| job.progress.lock().unwrap().clone())
}
#[tauri::command]
fn control(state: State<Shared>, action: String) {
    if let Some((job, false)) = &*state.active.lock().unwrap() {
        job.control(&action)
    }
}
#[tauri::command]
async fn analyze(
    state: State<'_, Shared>,
    folder: PathBuf,
    options: Options,
) -> Result<Arc<Report>, String> {
    let task = start(&state, false)?;
    tauri::async_runtime::spawn_blocking(move || {
        require_recovered(&task.app)?;
        let root = fs::canonicalize(folder).map_err(|e| format!("Cannot open folder: {e}"))?;
        let report = Arc::new(analysis::run(root, options, &task.app.store, &task.job)?);
        *task.app.report.lock().unwrap() = Some(report.clone());
        Ok(report)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn thumbnail(state: State<'_, Shared>, index: usize, large: bool) -> Result<String, String> {
    let report = report(&state)?;
    tauri::async_runtime::spawn_blocking(move || {
        let photo = report.photos.get(index).ok_or("Unknown photo")?;
        let frame = media::load(photo, if large { 2560 } else { 640 })?;
        let mut bytes = vec![];
        image::codecs::jpeg::JpegEncoder::new_with_quality(&mut bytes, if large { 93 } else { 86 })
            .encode_image(&frame.rgb)
            .map_err(|e| e.to_string())?;
        Ok(format!("data:image/jpeg;base64,{}", STANDARD.encode(bytes)))
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn apply(state: State<'_, Shared>, categories: Vec<String>) -> Result<String, String> {
    let task = start(&state, true)?;
    tauri::async_runtime::spawn_blocking(move || {
        require_recovered(&task.app)?;
        let r = report(&task.app)?;
        if categories
            .iter()
            .any(|c| c != "Keep" && !CATEGORIES.contains(&c.as_str()))
        {
            return Err("Invalid category".into());
        }
        let plan = sorting::prepare(&r.root, &r.photos, &categories, &r.options, |i| {
            task.job.update("Verifying originals", i, r.photos.len())
        })?;
        let id = plan.apply(&task.app.store, |i, n| {
            task.job.update("Moving files", i, n)
        })?;
        *task.app.report.lock().unwrap() = None;
        Ok(id)
    })
    .await
    .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn history(state: State<'_, Shared>) -> Result<Vec<sorting::Record>, String> {
    let store = state.store.clone();
    tauri::async_runtime::spawn_blocking(move || sorting::history(&store))
        .await
        .map_err(|e| e.to_string())?
}
#[tauri::command]
async fn undo(state: State<'_, Shared>, id: String) -> Result<(), String> {
    let task = start(&state, true)?;
    tauri::async_runtime::spawn_blocking(move || {
        let rows = sorting::history(&task.app.store)?;
        if !rows.iter().any(|r| r.id == id && r.state != "restored") {
            return Err("This operation is no longer available.".into());
        }
        sorting::restore(&task.app.store.join(id), |i, n| {
            task.job.update("Restoring photographs", i, n)
        })?;
        *task.app.report.lock().unwrap() = None;
        Ok(())
    })
    .await
    .map_err(|e| e.to_string())?
}
fn main() {
    let result = tauri::Builder::default()
        .setup(|app| {
            let store = app.path().app_local_data_dir()?.join("operations");
            fs::create_dir_all(&store)?;
            let file = File::options()
                .create(true)
                .truncate(false)
                .write(true)
                .open(store.join("lock"))?;
            fs2::FileExt::try_lock_exclusive(&file)
                .map_err(|_| std::io::Error::other("Prelight is already running."))?;
            app.manage(Arc::new(App {
                store,
                _exclusive: file,
                report: Mutex::default(),
                active: Mutex::default(),
            }));
            Ok(())
        })
        .on_window_event(|w, event| {
            if let tauri::WindowEvent::CloseRequested { api, .. } = event
                && let Some(state) = w.try_state::<Shared>()
                && let Some((job, writing)) = &*state.active.lock().unwrap()
            {
                if *writing {
                    api.prevent_close()
                } else {
                    job.control("cancel")
                }
            }
        })
        .invoke_handler(tauri::generate_handler![
            choose,
            progress,
            control,
            analyze,
            thumbnail,
            apply,
            history,
            undo,
            export_groups
        ])
        .run(tauri::generate_context!());
    if let Err(e) = result {
        rfd::MessageDialog::new()
            .set_title("Prelight")
            .set_description(e.to_string())
            .show();
    }
}

#[cfg(test)]
mod tests;

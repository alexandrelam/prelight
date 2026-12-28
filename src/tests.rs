use super::*;
pub fn options() -> Options {
    Options {
        ai: false,
        prefer_smiles: false,
        mode: 0,
        grouping: 1,
        blur: 50,
        exposure: 50,
        similarity: 50,
        minimum: 1,
        enabled: CATEGORIES.map(String::from).to_vec(),
        moves: CATEGORIES.map(String::from).to_vec(),
        recursive: true,
        rejected: "_Rejected".into(),
        uncertain: "_Uncertain".into(),
        separate: true,
    }
}

use image::{Rgb, RgbImage};
use tempfile::tempdir;
fn pattern() -> RgbImage {
    RgbImage::from_fn(720, 480, |x, y| {
        let v = if (x / 26 + y / 21) % 2 == 0 { 35 } else { 210 };
        Rgb([v, v, v])
    })
}
fn jpeg(image: &RgbImage) -> Vec<u8> {
    let mut buffer = vec![];
    image::codecs::jpeg::JpegEncoder::new_with_quality(&mut buffer, 94)
        .encode_image(image)
        .unwrap();
    buffer
}
fn arw(jpg: &[u8]) -> Vec<u8> {
    // Little-endian TIFF fixture with an embedded JPEG and an image-width tag.
    let mut tiff=b"II*\x00\x08\x00\x00\x00\x01\x00\x00\x01\x04\x00\x01\x00\x00\x00\xd0\x02\x00\x00\x00\x00\x00\x00".to_vec();
    tiff.extend_from_slice(jpg);
    tiff
}
#[test]
fn same_stem_pairs_with_sidecars_are_scoped_to_one_directory() {
    let tmp = tempdir().unwrap();
    let dir = tmp.path();
    for d in ["one", "two", "_Rejected", "_Uncertain", "custom"] {
        fs::create_dir(dir.join(d)).unwrap()
    }
    for name in [
        "one/DSC1.ARW",
        "one/dsc1.JpEg",
        "one/dsc1.ARW.XMP",
        "one/DSC1.wav",
        "two/DSC1.jpg",
        "_Rejected/a.arw",
        "_Uncertain/b.jpg",
        "custom/c.jpg",
        "custom/.prelight-output",
        "orphan.xmp",
        "root.ARW",
    ] {
        fs::write(dir.join(name), name).unwrap();
    }
    let mut o = options();
    let lib = library::scan(dir, &o, |_| Ok(())).unwrap();
    assert_eq!(lib.photos.len(), 3);
    assert_eq!(lib.photos.iter().map(|p| p.files.len()).sum::<usize>(), 6);
    let p = lib.photos.iter().find(|p| p.files.len() == 4).unwrap();
    assert!(p.raw().is_some() && p.jpeg().is_some() && p.edited());
    o.recursive = false;
    assert_eq!(library::scan(dir, &o, |_| Ok(())).unwrap().photos.len(), 1);
    fs::write(dir.join("root.jpg"), "a").unwrap();
    fs::write(dir.join("root.jpeg"), "b").unwrap();
    assert!(library::scan(dir, &o, |_| Ok(())).unwrap().photos[0].blocked);
}
#[test]
fn logical_duplicates_require_identical_raw_and_sidecar_content() {
    let dir = tempdir().unwrap();
    let cache = tempdir().unwrap();
    let jpg = jpeg(&pattern());
    for id in ["A", "B", "C", "D"] {
        fs::write(dir.path().join(format!("{id}.jpg")), &jpg).unwrap();
        let mut raw = arw(&jpg);
        raw.push(if id == "D" { 1 } else { 0 });
        fs::write(dir.path().join(format!("{id}.arw")), raw).unwrap();
        fs::write(
            dir.path().join(format!("{id}.xmp")),
            if id == "C" { "edited" } else { "normal" },
        )
        .unwrap();
    }
    let run = |o| analysis::run(dir.path().into(), o, cache.path(), &Job::default()).unwrap();
    let report = run(options());
    assert_eq!(report.rows.len(), 4);
    assert_eq!(
        report
            .rows
            .iter()
            .filter(|r| r.decision.category == "Duplicates")
            .count(),
        1
    );
    let again = serde_json::to_value(run(options())).unwrap();
    assert_eq!(again["cached"], 4);
    fs::write(dir.path().join("C.xmp"), "changed!").unwrap();
    assert_eq!(serde_json::to_value(run(options())).unwrap()["cached"], 3);
    let mut o = options();
    o.enabled.clear();
    assert!(
        run(o)
            .rows
            .iter()
            .all(|r| r.decision.category == "Keep" && r.decision.group.is_none())
    );
}
#[test]
fn duplicates_respect_the_image_targeted_by_each_sidecar() {
    let dir = tempdir().unwrap();
    let cache = tempdir().unwrap();
    let jpg = jpeg(&pattern());
    for (id, suffix) in [
        ("A", "ARW.xmp"),
        ("B", "JPG.xmp"),
        ("C", "arw.XMP"),
        ("D", "jpg.XMP"),
        ("E", "xmp"),
    ] {
        fs::write(dir.path().join(format!("{id}.jpg")), &jpg).unwrap();
        fs::write(dir.path().join(format!("{id}.arw")), arw(&jpg)).unwrap();
        fs::write(dir.path().join(format!("{id}.{suffix}")), "same").unwrap();
    }
    let mut opt = options();
    opt.enabled = vec!["Duplicates".into()];
    let report = analysis::run(dir.path().into(), opt, cache.path(), &Job::default()).unwrap();
    let groups: Vec<_> = report.rows.iter().map(|r| r.decision.group).collect();
    assert_eq!(groups.len(), 5);
    assert!(groups[0].is_some() && groups[1].is_some());
    assert_ne!(groups[0], groups[1]);
    assert_eq!(groups[0], groups[2]);
    assert_eq!(groups[1], groups[3]);
    assert_eq!(groups[4], None);
}
#[test]
fn preview_fallback_is_conservative_and_errors_are_visible() {
    let dir = tempdir().unwrap();
    let cache = tempdir().unwrap();
    let jpg = jpeg(&pattern());
    let root = dir.path();
    fs::write(root.join("solo.arw"), arw(&jpg)).unwrap();
    fs::write(root.join("partial.arw"), arw(&jpg)).unwrap();
    fs::write(root.join("partial.jpg"), b"invalid").unwrap();
    fs::write(root.join("broken.jpg"), b"not a jpeg").unwrap();
    fs::write(root.join("missing.arw"), b"not a raw").unwrap();
    fs::write(root.join("black.jpg"), jpeg(&RgbImage::new(720, 480))).unwrap();
    let report = analysis::run(root.into(), options(), cache.path(), &Job::default()).unwrap();
    let cat = |name: &str| {
        report
            .rows
            .iter()
            .find(|r| r.name == name)
            .unwrap()
            .decision
            .category
            .as_str()
    };
    assert_eq!(cat("solo.arw"), "Keep");
    assert_eq!(cat("partial.jpg"), "Uncertain");
    assert_eq!(cat("missing.arw"), "Uncertain");
    assert_eq!(cat("broken.jpg"), "Other");
    assert_eq!(cat("black.jpg"), "Other");
    assert_eq!(
        serde_json::to_value(report).unwrap()["errors"]
            .as_array()
            .unwrap()
            .len(),
        3
    );
}
fn features(rgb: RgbImage) -> vision::Features {
    vision::extract(media::Frame {
        rgb,
        meta: Default::default(),
        warning: None,
    })
}
fn decisions(frames: Vec<vision::Features>, o: Options) -> Vec<rank::Decision> {
    let dir = tempdir().unwrap();
    for i in 0..frames.len() {
        fs::write(dir.path().join(format!("{i}.jpg")), b"fixture").unwrap()
    }
    let lib = library::scan(dir.path(), &o, |_| Ok(())).unwrap();
    let data: Vec<_> = frames
        .into_iter()
        .map(|f| rank::Analysis {
            features: Some(f),
            issue: None,
            digest: None,
        })
        .collect();
    rank::rank(&lib.photos, &data, &o, |_| Ok(())).unwrap()
}
#[test]
fn sharp_subject_beats_global_blur_and_similar_frames_keep_ties() {
    let sharp = pattern();
    let mut soft = image::imageops::blur(&sharp, 4.);
    let blurred = features(soft.clone());
    for y in 120..250 {
        for x in 270..402 {
            soft.put_pixel(x, y, *sharp.get_pixel(x, y))
        }
    }
    let subject = features(soft);
    let crisp = features(sharp);
    let sorted = decisions(
        vec![crisp.clone(), blurred.clone(), crisp.clone()],
        options(),
    );
    assert_eq!(decisions(vec![subject], options())[0].category, "Keep");
    assert_eq!(
        decisions(vec![blurred.clone()], options())[0].category,
        "Blur"
    );
    assert_eq!(sorted.iter().filter(|r| r.close_pick).count(), 1);
    assert_eq!(sorted[0].category, "Keep");
    assert_eq!(sorted[2].category, "Keep");
    assert_eq!(sorted[1].category, "Redundant");
    let mut o = options();
    o.minimum = 2;
    assert!(
        decisions(vec![crisp.clone(), blurred.clone()], o)
            .iter()
            .all(|r| r.category == "Keep")
    );
    let mut bracket = blurred.clone();
    bracket.capture.bias = 1.;
    assert!(
        decisions(vec![crisp, bracket], options())
            .iter()
            .all(|r| r.category == "Keep")
    );
    let mut long = blurred;
    long.capture.shutter = 5.;
    assert_eq!(decisions(vec![long], options())[0].category, "Keep");
}
#[test]
fn rechecks_companions_and_unsafe_names_before_moving() {
    let dir = tempdir().unwrap();
    let root = dir.path();
    fs::write(root.join("DSC001.ARW"), "raw").unwrap();
    let p = library::scan(root, &options(), |_| Ok(())).unwrap().photos;
    fs::write(root.join("DSC001.xmp"), "new edit").unwrap();
    assert!(sorting::prepare(root, &p, &["Blur".into()], &options(), |_| {}).is_err());
    for invalid in [
        "..",
        "..\\outside",
        "abs/sub",
        "_Uncertain",
        "con",
        "c:",
        "A.",
    ] {
        let mut o = options();
        o.rejected = invalid.into();
        assert!(o.validate().is_err())
    }
}
#[test]
fn canonical_paths_custom_layout_apply_and_restore_end_to_end() {
    let tmp = tempdir().unwrap();
    let root = tmp.path().canonicalize().unwrap();
    let store = tempdir().unwrap();
    let mut o = options();
    o.rejected = "Set aside".into();
    o.separate = false;
    fs::create_dir(root.join("Day 1")).unwrap();
    let jpg = jpeg(&pattern());
    for name in ["Day 1/α", "β"] {
        fs::write(root.join(format!("{name}.JPG")), &jpg).unwrap();
        fs::write(root.join(format!("{name}.ARW")), arw(&jpg)).unwrap();
    }
    let r = analysis::run(root.clone(), o.clone(), store.path(), &Job::default()).unwrap();
    assert_eq!(r.rows.len(), 2);
    let cats: Vec<_> = r.rows.iter().map(|r| r.decision.category.clone()).collect();
    sorting::prepare(&root, &r.photos, &cats, &o, |_| {})
        .unwrap()
        .apply(store.path(), |_, _| {})
        .unwrap();
    assert_eq!(
        library::scan(&root, &options(), |_| Ok(()))
            .unwrap()
            .photos
            .len(),
        1
    );
    let record = &sorting::history(store.path()).unwrap()[0];
    sorting::restore(&store.path().join(&record.id), |_, _| {}).unwrap();
    assert_eq!(
        library::scan(&root, &o, |_| Ok(())).unwrap().photos,
        r.photos
    );
    assert!(!root.join("Set aside").exists());
}
#[test]
fn cancellation_while_paused_has_no_writes() {
    let tmp = tempdir().unwrap();
    let job = Job::default();
    job.control("pause");
    job.control("resume");
    job.control("pause");
    job.control("cancel");
    let r = analysis::run(tmp.path().into(), options(), tmp.path(), &job);
    assert_eq!(r.err().unwrap(), "Cancelled");
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 0)
}

#[tauri::command]
fn smoke_finished(result: String, app: tauri::AppHandle, state: State<Mutex<Option<String>>>) {
    *state.lock().unwrap() = Some(result);
    app.exit(0);
}

/// Run separately. Requires a Windows session with WebView2.
#[test]
#[ignore = "native WebView2 integration test"]
fn native_round_trip() {
    let temp = tempdir().unwrap();
    let folder = temp.path().join("Day 1");
    let store = temp.path().join("operations");
    fs::create_dir(&store).unwrap();
    fs::create_dir(&folder).unwrap();
    let photo = jpeg(&pattern());
    for name in ["A", "B", "C", "D"] {
        fs::write(folder.join(format!("{name}.jpg")), &photo).unwrap();
        fs::write(folder.join(format!("{name}.ARW")), arw(&photo)).unwrap();
        fs::write(folder.join(format!("{name}.xmp")), "edits").unwrap();
    }
    fs::write(folder.join("black.jpg"), jpeg(&RgbImage::new(700, 500))).unwrap();
    let before = library::scan(&folder, &options(), |_| Ok(()))
        .unwrap()
        .photos;
    let mut context = tauri::generate_context!();
    let mut config = context.config_mut().app.windows.remove(0);
    config.visible = false;
    let webview = temp.path().join("webview");
    let script =
        include_str!("smoke.js").replace("TEST_PATH", &serde_json::to_string(&folder).unwrap());
    let app = tauri::Builder::default()
        .any_thread()
        .setup(move |app| {
            tauri::WebviewWindowBuilder::from_config(app, &config)?
                .data_directory(webview)
                .build()?;
            Ok(())
        })
        .manage(Arc::new(App {
            _exclusive: File::create(store.join("lock")).unwrap(),
            store,
            report: Mutex::default(),
            active: Mutex::default(),
        }))
        .manage(Mutex::new(None::<String>))
        .invoke_handler(tauri::generate_handler![
            analyze,
            apply,
            undo,
            progress,
            control,
            thumbnail,
            history,
            smoke_finished
        ])
        .on_page_load(move |view, payload| {
            if payload.event() == tauri::webview::PageLoadEvent::Finished {
                view.eval(&script).unwrap();
            }
        })
        .build(context)
        .unwrap();
    let handle = app.handle().clone();
    let timeout = handle.clone();
    std::thread::spawn(move || {
        std::thread::sleep(std::time::Duration::from_secs(40));
        timeout.exit(1)
    });
    let status = app.run_return(|_, _| {});
    let message = handle
        .state::<Mutex<Option<String>>>()
        .lock()
        .unwrap()
        .clone();
    assert_eq!(
        status, 0,
        "WebView2 integration test timed out: {message:?}"
    );
    assert_eq!(message.as_deref(), Some("ok"));
    assert_eq!(
        library::scan(&folder, &options(), |_| Ok(()))
            .unwrap()
            .photos,
        before
    );
}

#[test]
fn clipping_noise_and_silhouettes() {
    let image = |low: u8, high: u8| {
        RgbImage::from_fn(720, 480, |x, _| Rgb([if x < 710 { low } else { high }; 3]))
    };
    for (low, high) in [(0, 24), (255, 230)] {
        let f = features(image(low, high));
        assert_eq!(decisions(vec![f], options())[0].category, "Exposure");
    }
    let silhouette = features(image(0, 240));
    assert_eq!(decisions(vec![silhouette], options())[0].category, "Keep");
    let mut seed = 1_u32;
    let noisy = features(RgbImage::from_fn(720, 480, |_, _| {
        seed = seed.wrapping_mul(1664525).wrapping_add(1013904223);
        Rgb([80 + (seed >> 25) as u8; 3])
    }));
    assert_eq!(decisions(vec![noisy], options())[0].category, "Noise");
}

#[test]
fn bounded_grouping_ten_thousand_shots() {
    let tmp = tempdir().unwrap();
    fs::write(tmp.path().join("frame.jpg"), "fixture").unwrap();
    let base = library::scan(tmp.path(), &options(), |_| Ok(()))
        .unwrap()
        .photos
        .remove(0);
    let photos = vec![base; 10_000];
    let mut f = features(pattern());
    let data: Vec<_> = (0..10_000)
        .map(|i| {
            f.hash = 0x9e3779b97f4a7c15u64.wrapping_mul(i / 2);
            // Both the gradient hash and the appearance grid describe a scene.
            // Generate distinct grids, with two identical takes of each.
            f.signature = blake3::hash(&(i / 2).to_le_bytes()).as_bytes().repeat(7);
            f.signature.truncate(216);
            f.capture.time = Some(i as i64);
            rank::Analysis {
                features: Some(f.clone()),
                issue: None,
                digest: None,
            }
        })
        .collect();
    let result = rank::rank(&photos, &data, &options(), |_| Ok(())).unwrap();
    assert_eq!(result.len(), 10_000);
    assert_eq!(result.iter().filter(|r| r.best).count(), 5_000);
    assert!(result.iter().all(|r| r.category == "Keep"));
}

#[test]
#[ignore = "Compare visual grouping presets using a prior audit's feature cache"]
fn audit_grouping_presets() {
    let cache = fs::read_to_string("target/audit/features-v1.jsonl").unwrap();
    let frames: Vec<vision::Features> = cache
        .lines()
        .map(|line| {
            let row: serde_json::Value = serde_json::from_str(line).unwrap();
            serde_json::from_value(row["features"].clone()).unwrap()
        })
        .collect();
    for grouping in 0..=2 {
        let r = decisions(
            frames.clone(),
            Options {
                grouping,
                ..options()
            },
        );
        let grouped = r.iter().filter(|d| d.group.is_some()).count();
        let picks = r.iter().filter(|d| d.best).count();
        let largest = r.iter().filter_map(|d| d.rank).max().unwrap_or_default();
        println!(
            "Preset {grouping}: {grouped}/{} grouped, {picks} groups, largest {largest}, {} singles",
            r.len(),
            r.len() - grouped
        );
    }
}

#[test]
#[ignore = "Read-only diagnostics on a supplied library"]
fn audit_groups() {
    let root = std::path::PathBuf::from(
        std::env::var_os("PRELIGHT_AUDIT").expect("Set PRELIGHT_AUDIT to a source folder"),
    )
    .canonicalize()
    .unwrap();
    let store = std::path::Path::new("target/audit");
    fs::create_dir_all(store).unwrap();
    let report = analysis::run(root, options(), store, &Job::default()).unwrap();
    fs::write(
        store.join("results.json"),
        serde_json::to_vec(&report).unwrap(),
    )
    .unwrap();
    let rows = &report.rows;
    let picks: Vec<_> = rows
        .iter()
        .enumerate()
        .filter_map(|(i, r)| r.decision.best.then_some(i))
        .collect();
    if !picks.is_empty() {
        fs::write(
            store.join("groups.prelight"),
            lightroom::manifest(&report, &picks).unwrap(),
        )
        .unwrap();
    }
    println!(
        "{} shots, {} grouped, {} picks, {} redundant",
        rows.len(),
        rows.iter().filter(|r| r.decision.group.is_some()).count(),
        rows.iter().filter(|r| r.decision.best).count(),
        rows.iter()
            .filter(|r| r.decision.category == "Redundant")
            .count()
    );
}

#[test]
fn handheld_burst_tolerates_movement_but_rejects_another_scene() {
    // The subject moves in several cells and the framing shifts one cell.
    let mut a = features(pattern());
    a.capture.time = Some(1000);
    for (i, p) in a.signature[..192].iter_mut().enumerate() {
        *p = ((i * 43 + i / 9 * 65) % 137 + 50) as u8;
    }
    let mut b = a.clone();
    b.capture.time = Some(1001);
    b.hash ^= 0x1000_3040_0040_00ab;
    b.signature[..192].rotate_left(1);
    b.signature[85..98].fill(165);
    b.focus -= 0.11;
    assert!(a.distance(&b) > 13.);
    let mut other = b.clone();
    other.signature[..192].reverse();
    let mut much_later = b.clone();
    much_later.capture.time = Some(20_000);
    let r = decisions(vec![a, b, other, much_later], options());
    assert_eq!(r[0].group, Some(1));
    assert_eq!(r[0].group, r[1].group);
    assert!(r[0].best && !r[1].best);
    assert_eq!(r[0].rank, Some(1));
    assert_eq!(r[1].rank, Some(2));
    assert!(r[1].comparison.as_ref().unwrap().contains("detail"));
    assert_eq!(r[2].group, None);
    assert_eq!(r[3].group, None);
}

#[test]
fn broader_review_joins_reframed_bursts_without_extra_rejections() {
    let mut a = features(pattern());
    a.capture.time = Some(1000);
    for (i, p) in a.signature[..192].iter_mut().enumerate() {
        *p = ((i * 43 + i / 9 * 65) % 137 + 50) as u8;
    }
    let mut b = a.clone();
    b.capture.time = Some(1002);
    b.hash ^= 0xaaaa_aaaa_aaaa_aaaa;
    for row in b.signature[..192].chunks_mut(16) {
        row.rotate_left(1);
    }
    b.focus -= 0.1;
    let frames = vec![a.clone(), a.clone(), b.clone(), b.clone()];
    let tight = decisions(
        frames.clone(),
        Options {
            grouping: 0,
            ..options()
        },
    );
    assert_eq!(tight.iter().filter(|r| r.best).count(), 2);
    let broad = decisions(frames, options());
    assert!(broad.iter().all(|r| r.group == Some(1)));
    assert_eq!(broad.iter().filter(|r| r.best).count(), 1);
    for (before, after) in tight.iter().zip(&broad) {
        assert!(after.category == "Keep" || after.category == before.category);
    }

    b.capture.time = Some(1020);
    let pair = |opts| decisions(vec![a.clone(), b.clone()], opts);
    assert!(pair(options())[0].group.is_none());
    let mut widest = Options {
        grouping: 2,
        ..options()
    };
    assert!(pair(widest.clone())[0].best);
    widest.enabled.retain(|c| c != "Redundant");
    assert!(pair(widest)[0].group.is_none());
    b.capture.time = Some(1300);
    assert!(
        decisions(
            vec![a, b],
            Options {
                grouping: 2,
                ..options()
            }
        )[0]
        .group
        .is_none()
    );
}

#[test]
fn widest_review_respects_scene_and_folder_boundaries() {
    let tmp = tempdir().unwrap();
    for folder in ["a", "b"] {
        fs::create_dir(tmp.path().join(folder)).unwrap();
        fs::write(tmp.path().join(folder).join("shot.jpg"), "fixture").unwrap();
    }
    let o = Options {
        grouping: 2,
        ..options()
    };
    let photos = library::scan(tmp.path(), &o, |_| Ok(())).unwrap().photos;
    let mut a = features(pattern());
    a.capture.time = Some(1000);
    for (i, p) in a.signature[..192].iter_mut().enumerate() {
        *p = if i < 96 { 35 } else { 190 };
    }
    let data: Vec<_> = (0..2)
        .map(|_| rank::Analysis {
            features: Some(a.clone()),
            issue: None,
            digest: None,
        })
        .collect();
    let r = rank::rank(&photos, &data, &o, |_| Ok(())).unwrap();
    assert!(r.iter().all(|r| r.group.is_none()));

    let mut b = a.clone();
    b.signature[..192].reverse();
    assert!(decisions(vec![a, b], o).iter().all(|r| r.group.is_none()));
}

#[test]
fn explanations_compare_each_take_with_the_original_winner() {
    let best = features(pattern());
    let mut noisy = best.clone();
    noisy.noise += 2.;
    let mut clipped = best.clone();
    clipped.whites += 0.02;
    let r = decisions(vec![best, noisy, clipped], options());
    assert_eq!(r[0].comparison, r[2].comparison);
    assert_eq!(r[2].rank, Some(2));
    assert!(r[2].comparison.as_ref().unwrap().contains("clipping"));
    assert!(r[1].comparison.as_ref().unwrap().contains("noise"));
}

#[test]
fn lightroom_export_preserves_pairs_picks_and_existing_files() {
    let tmp = tempdir().unwrap();
    let cache = tempdir().unwrap();
    let jpg = jpeg(&pattern());
    for name in ["α", "β"] {
        fs::write(tmp.path().join(format!("{name}.JPG")), &jpg).unwrap();
        fs::write(tmp.path().join(format!("{name}.ARW")), arw(&jpg)).unwrap();
    }
    let report = analysis::run(
        tmp.path().canonicalize().unwrap(),
        options(),
        cache.path(),
        &Job::default(),
    )
    .unwrap();
    assert!(lightroom::manifest(&report, &[]).is_err());
    assert!(lightroom::manifest(&report, &[0, 1]).is_err());
    assert!(lightroom::manifest(&report, &[99]).is_err());
    assert!(report.rows.iter().all(|r| !r.decision.close_pick));
    let export = lightroom::Selection {
        stars: true,
        ratings: vec![None, Some(5)],
    };
    let v2 = export.manifest(&report, &[1]).unwrap();
    assert!(v2.starts_with("Prelight\t2\tstars\t"));
    assert!(v2.contains("\n5\t1\tpick\t") && v2.contains("\n?\t1\ttake\t"));
    let saved = lightroom::manifest(&report, &[1]).unwrap();
    let rows: Vec<_> = saved.lines().collect();
    assert_eq!(rows.len(), 3);
    assert!(
        rows[1].starts_with("1\tpick\t")
            && rows[1].contains("β.ARW\t")
            && rows[1].ends_with("β.JPG")
    );
    assert!(rows[2].starts_with("1\ttake\t"));
    assert!(!saved.contains(r"\\?\"));
    let file = cache.path().join("photo groups.prelight");
    lightroom::save(&file, &saved).unwrap();
    assert!(lightroom::save(&file, "replace").is_err());
    assert!(lightroom::save(&file.with_extension("xmp"), "replace").is_err());
    assert_eq!(fs::read_to_string(file).unwrap(), saved);
    assert_eq!(fs::read_dir(tmp.path()).unwrap().count(), 4);
}

#[test]
fn subject_ranking_protects_alternates_and_only_queues_unresolved_blinks() {
    let mut blink = features(pattern());
    blink.subject = Some(subjects::Findings {
        faces: 1,
        blinks: 1,
        ..Default::default()
    });
    let mut open = blink.clone();
    open.subject.as_mut().unwrap().blinks = 0;
    let sorted = decisions(vec![blink.clone(), open], options());
    assert!(
        sorted[1].best
            && sorted[1]
                .comparison
                .as_ref()
                .unwrap()
                .contains("closed eyes")
    );
    assert!(
        sorted
            .iter()
            .all(|d| d.category == "Keep" && d.concern.is_none())
    );
    let missing = features(pattern());
    let mismatch = decisions(vec![blink.clone(), missing], options());
    assert!(
        mismatch
            .iter()
            .any(|d| d.best && d.subject_question && d.concern.is_some())
    );
    let single = decisions(vec![blink], options());
    assert!(single[0].concern.is_some() && single[0].category == "Keep");
}

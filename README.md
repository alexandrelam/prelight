# Prelight

Prelight pre-sorts Sony ARW and JPEG folders before Lightroom import. This build targets **Windows x64**. It uses Rust, Tauri 2 and a bundled HTML interface. No network, external model, Lightroom plug-in, Node installation or account is required to sort photos.

## Run

Close Prelight after the current operation finishes before recompiling. Only one instance can use the local journal at a time. Open `target\release\prelight.exe` after building, or build and launch from PowerShell in this directory.

```powershell
cargo run --release --locked
```

For a new development machine, install the [Windows prerequisites for Tauri](https://v2.tauri.app/start/prerequisites/) including the Microsoft C++ build tools, Windows SDK, WebView2 Runtime and stable Rust with the MSVC toolchain. The first Cargo build needs access to crates.io unless the locked dependencies are cached. Tauri and the app assets compile into the executable.

```powershell
cargo build --release --locked
cargo test --release --locked
cargo test --release --locked native_round_trip -- --ignored
```

The last command needs an interactive Windows session with WebView2. It drives a hidden app window against temporary generated photos and an isolated profile. Normal tests use temporary directories and synthetic JPEG and TIFF fixtures.

## Reviewing photos

After analysis, choose **Review photos** for the whole shoot or **View groups** for similar takes. Click a reason in the summary to start with just those photos. Use the filter to see **My changes**, **Group picks**, keepers or flagged photos. The size slider changes how many photos fit across the window.

- In the **All photos** grid, turn on **Stack groups** to see each group's pick alongside ungrouped photos. Click the group count to inspect all takes, then **All stacks** to return. Changing the pick updates the cover in place. Groups without a keeper show their original cover labeled **No pick**.
- Click a photo to enlarge it. Click again to zoom into a specific spot, scroll for finer control and drag to pan. The mouse Back button returns directly from Single to the same grid, even while zoomed. Detail previews use up to 2,560 pixels on the long edge. RAW-only photos use the embedded JPEG.
- Open any grouped photo to see just that group's takes in the filmstrip, even from a stack or a filtered grid. **Grid** returns to the previous view.
- **Compare** shows up to four takes side by side, with a second row for larger groups. For bursts longer than eight, use the filmstrip or arrow keys to reach the next set. Zoom and pan are linked. The outlined photo receives keyboard shortcuts.
- To compare two photos manually, hover over a grid photo and click its pin, then choose the other photo in the filmstrip. Click **Pinned** to swap sides.
- **Keep** leaves a photo in place. **Reject** assigns it to Manual rejects, which move to `_Rejected\Manual` by default. Change this in **Customize** before analysis. The **Stay** and **Move** labels reflect your settings. Use the information button for measurements, paired files and the full category list.
- **Pick** marks one favorite per group for Lightroom and keeps it. The previous favorite stays kept until you change its category. If you reject the pick, Prelight selects the highest-ranked remaining keeper. You can reject a whole group. **Find missing picks** takes you to groups that need a keeper before Lightroom export.
- **Undo** reverses the last review change. **Reset group** restores the original pick and categories for a group. **Summary** returns to the updated move plan. Review edits last for the current analysis. Starting another analysis or closing the app clears them. Only **Apply organization** moves files.

| Shortcut | Action |
| --- | --- |
| F or F11 | Toggle full screen |
| G, Enter, C | Grid, single photo, compare |
| Left / right | Browse photos, select a comparison pane or change the unpinned side |
| [ / ] | Previous / next group |
| K, X, P | Keep, reject, pick the active photo |
| I | Details and category |
| +, −, 0 | Zoom in, zoom out, fit |
| Ctrl+Z | Undo a review change |
| Esc | Reset zoom, return to grid, then return to summary |

## Similar shots and Lightroom Classic

For a portrait session or burst, start with **Balanced** and leave **Advanced → Similar shots** enabled. Use **Group similar shots** on the home screen to choose which photos to compare. Run a new analysis after changing it.

- **Tight** uses the original grouping rules.
- **Broader** is the default. It joins visually similar sets taken up to 12 seconds apart, allowing changes in pose, exposure and framing.
- **Widest** looks up to 30 seconds between sets and allows larger camera shifts. Check for different subjects against similar backgrounds.

The extra pass checks both ends of a sequence and stays within the same folder. It can keep additional picks. It never adds rejections. **Sorting strength** and **Advanced → Similarity** still affect the initial matching and file decisions.

Groups appear in technical rank order. The explanation identifies the biggest scoring advantage of the automatic pick over the runner-up or the take under inspection. Ties are labeled.

Prelight chooses **one best shot per group** even when the file organization settings keep multiple good frames. A pick is a technical recommendation. Facial expressions and closed eyes are not scored. A near match is an alternate take. Exact duplicates require identical file contents. Movement decisions have stricter criteria than grouping.

To keep all takes together on disk and browse the picks in Lightroom Classic, use the following workflow.

1. Choose **Lightroom Classic → Export groups** on the analysis summary. Save the small `.prelight` file outside the photo folder. It contains local paths and group assignments. **Skip Apply organization** for this workflow. Moving the photos invalidates the paths.
2. In Lightroom Classic, use **Import → Add** on the source folder if the shots are not already in the catalog. Keep the original paths and names.
3. In **File → Plug-in Manager → Add**, select the supplied `Prelight.lrplugin` directory once. Keep it where you installed it.
4. Choose **Library → Plug-in Extras → Import Prelight groups…**, open the `.prelight` file and confirm. The grey **Prelight Groups** heading sits above the clickable command. The plug-in matches ARW first, then JPEG if needed. If a grouped shot is missing, it stops before writing any collections.

Plug-in version 0.2.0.2 also registers the command under **File → Plug-in Extras**. If Plug-in Manager still lists 0.2.0.1 after updating, select **Prelight Groups**, expand **Plug-in Author Tools** and click **Reload Plug-in**. You can also restart Lightroom Classic.

The plug-in creates a new [Lightroom Classic collection set](https://helpx.adobe.com/lightroom-classic/desktop/organize-photos-in-lightroom-classic/photo-collections.html) with **Best shots**, **Other takes** and **Groups**. Each numbered collection includes the whole group and names its pick. Singles remain in their normal folder. Repeat imports create separate sets. There is no live sync. The groups appear in the Collections panel and leave existing folder stacks alone. No photo moves, star ratings, flags or XMP changes are needed. The plug-in requires Lightroom Classic.

The data-only import format uses UTF-8 tab-separated rows with a versioned header, group number, role, ARW path and JPEG path. From the project root, `lua tests/lightroom.lua` checks the plug-in against simulated SDK calls. The optional ignored Rust test `audit_groups` uses the folder named in `PRELIGHT_AUDIT` and writes local diagnostics under `target/audit`.

## First sort

1. Keep an independent backup. Select or drop the folder you intend to import. Leave Lightroom and any software that writes to this folder idle during sorting.
2. Start with **Balanced**. **Conservative** needs stronger evidence to flag a shot. **Advanced** adjusts the checks, sensitivity and minimum number of keepers. **Customize** controls destinations, separation by reason and the categories that actually move. Settings persist locally.
3. Choose **Start analysis**. You can pause, resume or cancel. Large files finish their current decode or read before stopping. The time estimate covers the current phase. Analysis leaves the photo folder untouched.
4. Check the counts and any errors. **Review photos** is optional. Choose a category or **Similar groups**, open a preview, or change a recommendation with the dropdown. Category movement settings still apply after overrides. The footer shows the final move count.
5. Choose **Apply organization** once. Leave the drive connected. Prelight verifies the plan, records it locally and moves the selected files. No space is freed. Potential recovery is the size of all files in the move proposal.
6. Import the original folder into Lightroom. Exclude the output folders in Lightroom if you import recursively. To reverse a sort, use **History → Undo** before modifying the moved files.

A shot in `Holiday\Day 1` flagged for blur moves to `Holiday\_Rejected\Blurry\Day 1` by default. Other reason folders are Exposure, Noise, Other, Duplicates and Redundant. Uncertain shots stay in place unless you enable moving them to `_Uncertain`. Use a new folder name for a custom destination. Subdirectories named `_Rejected`, `_Uncertain` or containing a `.prelight-output` marker are excluded. Junctions and other reparse points are skipped. Use a fully local folder with ordinary files.

## What to trust

- **Pairing** uses the case-insensitive stem within each directory. One ARW and its JPG or JPEG count once. Known same-stem companions include XMP, DOP, PP3, COS, ON1, AAE, THM, WAV, XML, SRF, HIF, HEIC, JSON and IPTC. Double suffixes like `DSC0123.ARW.xmp` are recognized. Nonstandard names, catalog-only settings and companions outside the folder are not tracked. Multiple JPEG candidates sharing a stem are locked in place. Keep unrelated same-stem files in separate directories.
- **Exact duplicates** require matching file types and lengths and a full BLAKE3 content match across the logical photo, including its recognized sidecars. A JPEG paired with a RAW is never compared against that RAW. Different metadata, companion sets or edits can prevent an exact match. The group minimum can keep copies.
- **Technical flags** are estimates. Prelight decodes the JPEG at reduced resolution, examines local edge contrast at two scales in 64 regions, and gives extra weight to EXIF subject coordinates when available. It measures clipping, tonal range, directional detail and residual noise in low-gradient patches. Strong detail in a small region can protect a blurred background. Dark frames, long exposures and edits receive extra caution. Motion, shake and missed focus can look alike. A sharp background can conceal a soft subject. There is no face, closed-eye or eye-focus model.
- **Similar groups** compare nearby captures within a folder using brightness correlation, a difference hash, color grids and capture time. File modification time is the fallback. The matcher tests small framing offsets, limits the impact of moving regions and checks both the first and most recent take to limit drift across pans. Ranking emphasizes local subject detail, low noise and limited clipping. Close ties stay. Exposure shifts, changing focus regions and differing compositions can protect sequences. These checks can miss reframing, panoramas, stacks or creative intent. Inspect unusual shoots before applying.
- **RAW and corruption checks** validate common Sony little-endian TIFF headers, directories and selected data offsets. A missing or unreadable JPEG triggers a search for a preview in the first 24 MiB of the ARW. A broken companion or unsupported RAW is marked uncertain. This does not demosaic or validate all sensor samples. Preview exposure and noise reflect camera processing. JPEG input is capped at 128 MiB and 150 megapixels. Some damaged files still have a valid preview.
- **Performance** uses up to six workers, scaled JPEG decoding and on-demand previews. The last scan's feature cache is limited to 48 MiB and keyed by paths, sizes and timestamps. Changes that preserve these attributes can evade invalidation. Close Prelight and remove only `features-v1.jsonl` from the directory below to force a fresh scan. Duplicate candidates are rehashed. Full verification before moves and undo can take time on external media.

## Safety and recovery

The Windows rename operation uses [MoveFileExW](https://learn.microsoft.com/en-us/windows/win32/api/winbase/nf-winbase-movefileexw) with write-through, without replacement or cross-volume copying. Each file moves intact. Preflight rejects changed source stamps, new companions and existing target names. A multi-file operation is not atomic. A flushed journal records original paths, destinations and file digests before the first move. Prelight attempts rollback on errors.

After a crash or disconnect, reconnect the same drive at its original letter and use **History → Recover** to restore original locations. If a location is occupied, a file is missing or contents have changed, resolve the reported conflict and retry. Never overwrite a conflict. Undo removes only empty output directories created for the operation and its own marker when safe. Undo overlapping sorts newest first.

Prelight writes a `.prelight-output` marker in each output directory it creates. Leave these markers in place. Undo and recovery leave directories behind when the matching marker is missing, including unmarked subfolders from older sorts.

Keep `%LOCALAPPDATA%\photo.prelight.desktop\operations` intact. It contains the local journals and feature cache. History records persist, including file names, so undo survives a restart. Moving the drive to a different machine, losing the journal, concurrent edits, filesystem damage or failed storage can prevent recovery. A journal cannot replace a backup.

## Implementation

- `src/library.rs` inventories photographs and validates options.
- `src/media.rs` reads ARW structures, scaled previews and EXIF with [jpeg-decoder](https://docs.rs/jpeg-decoder/latest/jpeg_decoder/struct.Decoder.html) and [kamadak-exif](https://docs.rs/crate/kamadak-exif/latest).
- `src/vision.rs` extracts image features. `src/scenes.rs` groups takes and `src/rank.rs` recommends shots.
- `src/lightroom.rs` exports group choices. `Prelight.lrplugin` imports them using the [Lightroom Classic catalog SDK](https://lrc.mcor.dev/modules/LrCatalog.html).
- `src/analysis.rs` runs the worker pool, cache and progress tracking.
- `src/sorting.rs` owns preflight, journaling, moves, recovery and undo.
- `src/main.rs` exposes the Tauri commands used by `ui/`.
- `ui/review.js` manages review decisions, navigation and comparison. `ui/previews.js` handles thumbnail caching and synchronized zoom.

## License

Copyright © 2026 Alexandre LAM.

Prelight and the included Lightroom Classic plug-in are licensed under the [GNU General Public License, version 3 only](LICENSE) (`GPL-3.0-only`). They are distributed without warranty.

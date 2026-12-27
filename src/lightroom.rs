//! A data-only interchange with the Lightroom Classic plug-in. No catalog,
//! image or XMP file is opened for writing by this module.
use crate::{analysis::Report, library::Member};
use std::{
    collections::{BTreeMap, HashSet},
    fs::File,
    io::Write,
    path::Path,
};

fn text(path: &Path) -> Result<String, String> {
    let s = path.to_str().ok_or("Unsupported filename")?;
    if s.contains(['\t', '\n', '\r']) {
        return Err("Unsupported filename in selection".into());
    }
    if let Some(unc) = s.strip_prefix(r"\\?\UNC\") {
        return Ok(format!(r"\\{unc}"));
    }
    Ok(s.strip_prefix(r"\\?\").unwrap_or(s).into())
}

pub fn manifest(report: &Report, picks: &[usize]) -> Result<String, String> {
    let mut groups = BTreeMap::<usize, Vec<usize>>::new();
    for (i, row) in report.rows.iter().enumerate() {
        if let Some(id) = row.decision.group {
            groups.entry(id).or_default().push(i)
        }
    }
    let chosen: HashSet<_> = picks.iter().copied().collect();
    if groups.is_empty() || picks.len() != groups.len() {
        return Err("Select one pick for every group.".into());
    }
    let mut out = format!(
        "Prelight\t1\t{}\n",
        text(
            report
                .root
                .file_name()
                .map(Path::new)
                .unwrap_or(Path::new("Photos"))
        )?
    );
    for (group, mut members) in groups {
        if members.iter().filter(|i| chosen.contains(i)).count() != 1 {
            return Err(format!("Group {group} must have one pick."));
        }
        members.sort_by_key(|i| !chosen.contains(i));
        for i in members {
            let photo = &report.photos[i];
            let flag = if chosen.contains(&i) { "pick" } else { "take" };
            let path = |m: Option<&Member>| m.map_or(Ok(String::new()), |m| text(&m.path));
            out.push_str(&format!(
                "{group}\t{flag}\t{}\t{}\n",
                path(photo.raw())?,
                path(photo.jpeg())?
            ));
        }
    }
    Ok(out)
}

pub fn save(path: &Path, content: &str) -> Result<(), String> {
    if path.extension().and_then(|e| e.to_str()) != Some("prelight") {
        return Err("Use the .prelight extension.".into());
    }
    let mut file = File::create_new(path).map_err(|e| format!("Choose a new file name. {e}"))?;
    file.write_all(content.as_bytes())
        .and_then(|_| file.sync_all())
        .map_err(|e| e.to_string())
}

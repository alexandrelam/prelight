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

#[derive(serde::Deserialize)]
pub struct Selection {
    pub stars: bool,
    pub ratings: Vec<Option<u8>>,
}

impl Selection {
    pub fn manifest(&self, report: &Report, picks: &[usize]) -> Result<String, String> {
        if self.ratings.len() != report.rows.len() || self.ratings.iter().flatten().any(|&v| v > 5)
        {
            return Err("Invalid Lightroom ratings.".into());
        }
        render(report, picks, Some(self))
    }
}

pub fn manifest(report: &Report, picks: &[usize]) -> Result<String, String> {
    render(report, picks, None)
}

fn render(
    report: &Report,
    picks: &[usize],
    selection: Option<&Selection>,
) -> Result<String, String> {
    let mut groups = BTreeMap::<usize, Vec<usize>>::new();
    for (i, row) in report.rows.iter().enumerate() {
        if let Some(id) = row.decision.group {
            groups.entry(id).or_default().push(i)
        }
    }
    let group_count = groups.len();
    if selection.is_some() {
        for (i, row) in report.rows.iter().enumerate() {
            if row.decision.group.is_none() {
                groups.entry(0).or_default().push(i);
            }
        }
    }
    let chosen: HashSet<_> = picks.iter().copied().collect();
    if groups.is_empty() || picks.len() != group_count {
        return Err("Select one pick for every group.".into());
    }
    let version = match selection {
        None => "1",
        Some(s) if s.stars => "2\tstars",
        Some(_) => "2\tsets",
    };
    let mut out = format!(
        "Prelight\t{version}\t{}\n",
        text(
            report
                .root
                .file_name()
                .map(Path::new)
                .unwrap_or(Path::new("Photos"))
        )?
    );
    for (group, mut members) in groups {
        if members.iter().filter(|i| chosen.contains(i)).count() != usize::from(group != 0) {
            return Err(format!("Group {group} must have one pick."));
        }
        members.sort_by_key(|i| !chosen.contains(i));
        for i in members {
            let photo = &report.photos[i];
            let flag = if chosen.contains(&i) { "pick" } else { "take" };
            let path = |m: Option<&Member>| m.map_or(Ok(String::new()), |m| text(&m.path));
            if let Some(s) = selection {
                out.push_str(&format!(
                    "{}\t",
                    s.ratings[i].map_or_else(|| "?".into(), |n| n.to_string())
                ));
            }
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

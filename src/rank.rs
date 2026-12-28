use crate::{
    library::{Options, Photo},
    vision::Features,
};
use serde::Serialize;
use std::collections::{HashMap, HashSet};

#[derive(Serialize, Clone, Debug)]
pub struct Decision {
    pub category: String,
    pub reason: String,
    pub group: Option<usize>,
    pub best: bool,
    pub rank: Option<usize>,
    pub concern: Option<String>,
    pub close_pick: bool,
    #[serde(skip_serializing_if = "std::ops::Not::not")]
    pub subject_question: bool,
    pub comparison: Option<String>,
}
impl Decision {
    fn new(category: &str, reason: impl Into<String>) -> Self {
        Self {
            category: category.into(),
            reason: reason.into(),
            group: None,
            best: false,
            rank: None,
            concern: None,
            close_pick: false,
            subject_question: false,
            comparison: None,
        }
    }
    fn set(&mut self, cat: &str, why: impl Into<String>) {
        self.category = cat.into();
        self.reason = why.into()
    }
}
pub struct Analysis {
    pub features: Option<Features>,
    pub issue: Option<String>,
    pub digest: Option<String>,
}
fn initial(p: &Photo, a: &Analysis, o: &Options) -> Decision {
    let flag = Decision::new;
    if p.blocked {
        return flag(
            "Uncertain",
            "Ambiguous files or incomplete folder listing. Locked in place.",
        );
    }
    if let Some(issue) = &a.issue {
        return Decision::new(
            if a.features.is_none() && o.on("Other") && p.raw().is_none() {
                "Other"
            } else {
                "Uncertain"
            },
            issue.clone(),
        );
    }
    let Some(f) = &a.features else {
        return flag("Uncertain", "No usable preview");
    };
    let dark = f.mean < 45.;
    let bright = f.mean > 220.;
    let long = f.capture.shutter >= 0.5;
    let protected = p.edited() || long || f.capture.small;
    let caution = |kind: &str| {
        if protected {
            "Uncertain".to_string()
        } else {
            kind.to_string()
        }
    };
    let sensitivity = |v: i32| (v as f32 - 50.) / 50. + o.mode as f32 * 0.55;
    let clipping = f.blacks.max(f.whites);
    if o.on("Other") && f.spread < 1.6 && (f.mean < 5. || f.mean > 251.) {
        return flag(&caution("Other"), "Nearly uniform black or white frame");
    }
    if o.on("Exposure") {
        let s = sensitivity(o.exposure);
        let side = if f.blacks > f.whites {
            "shadows"
        } else {
            "highlights"
        };
        let almost_empty = clipping > 0.98 && f.contrast < 32.;
        if almost_empty
            || (clipping > 0.94 - 0.036 * s && f.contrast < 95. + s * 24. && f.focus < 0.44)
        {
            return Decision::new(
                &caution("Exposure"),
                format!(
                    "{:.0}% clipped {side} with very little tonal detail",
                    clipping * 100.
                ),
            );
        }
        if (clipping > 0.68 - 0.10 * s || f.mean < 11. + s * 5. || f.mean > 244. - s * 5.)
            && f.contrast < 115.
            && !long
        {
            return Decision::new(
                "Uncertain",
                format!(
                    "Extreme brightness or clipping ({:.0}% {side}). May be intentional.",
                    100. * clipping
                ),
            );
        }
    }
    if o.on("Noise") && f.noise > 8. - o.mode as f32 {
        return Decision::new(
            if f.noise > 12. && !protected && !dark && o.mode >= 0 {
                "Noise"
            } else {
                "Uncertain"
            },
            format!(
                "High noise estimate in smooth areas ({:.1} levels)",
                f.noise
            ),
        );
    }
    if o.on("Blur")
        && !long
        && !dark
        && !bright
        && f.contrast > 55.
        && f.noise < 6.
        && !f.capture.small
    {
        let cut = 0.405 + 0.041 * sensitivity(o.blur);
        if f.focus < cut + 0.025 {
            let why = if f.direction > 0.65
                || (f.capture.shutter > 0. && f.capture.shutter * f.capture.focal > 1.5)
            {
                "Weak edges with possible motion or camera shake"
            } else if f.focus == 0. {
                "No distinct edges. Could be a low-detail scene."
            } else {
                "No sharp region found. Possible missed focus."
            };
            return Decision::new(
                if f.focus > 0. && f.focus < cut && !p.edited() {
                    "Blur"
                } else {
                    "Uncertain"
                },
                why,
            );
        }
    }
    flag("Keep", "No strong technical issue detected")
}

struct Rating {
    factors: [f32; 12],
    total: f32,
}

impl Rating {
    fn new(f: &Features, photo: &Photo, category: &str) -> Self {
        let [detail, noise, exposure, motion, iso] = f.pick_factors();
        let factors = [
            detail,
            noise,
            exposure,
            motion,
            iso,
            if photo.edited() { 3. } else { 0. },
            if photo.raw().is_some() { 2. } else { 0. },
            match category {
                "Keep" => 0.,
                "Uncertain" => -8.,
                _ => -40.,
            },
            0.,
            0.,
            0.,
            0.,
        ];
        Self {
            total: factors.iter().sum(),
            factors,
        }
    }

    fn consider_subject(&mut self, f: &Features, prefer_smiles: bool) {
        if let Some(subject) = &f.subject {
            let factors = subject.factors(prefer_smiles);
            self.factors[8..].copy_from_slice(&factors);
            self.total += factors.iter().sum::<f32>();
        }
    }

    fn explain(&self, other: &Self) -> String {
        let gap = self.total - other.total;
        if gap < 0.001 {
            return "Technical tie. Prelight chose the first matching take.".into();
        }
        let reasons = [
            "stronger fine detail",
            "lower estimated noise",
            "less clipping",
            "less evidence of motion blur",
            "a smaller ISO penalty",
            "an existing edit",
            "an available RAW file",
            "fewer technical concerns",
            "sharper subject detail",
            "sharper detail around the eyes",
            "less evidence of closed eyes",
            "a detected smile (your preference)",
        ];
        let advantage = |i: usize| self.factors[i] - other.factors[i];
        let i = (0..reasons.len())
            .max_by(|&a, &b| advantage(a).total_cmp(&advantage(b)))
            .unwrap();
        let lead = if gap < 1. { "A close call. " } else { "" };
        format!("{lead}The biggest advantage was {}.", reasons[i])
    }
}

pub fn rank(
    photos: &[Photo],
    data: &[Analysis],
    o: &Options,
    mut check: impl FnMut(usize) -> Result<(), String>,
) -> Result<Vec<Decision>, String> {
    let mut result: Vec<_> = photos
        .iter()
        .zip(data)
        .map(|(p, a)| initial(p, a, o))
        .collect();
    // Retention rules can mask a technical warning without resolving it.
    for (row, a) in result.iter_mut().zip(data) {
        if row.category == "Uncertain" || a.issue.is_some() {
            row.concern = Some(row.reason.clone());
        }
    }
    let flagged: Vec<_> = result.iter().map(|r| r.category != "Keep").collect();
    let groups = crate::scenes::group(photos, data, o, &mut check)?;
    let feat = |i: usize| data[i].features.as_ref().unwrap();
    let time = |i: usize| feat(i).capture.time.unwrap_or_else(|| photos[i].time());
    // Keep the stricter movement threshold independent of visual grouping.
    let limit = 13. + (o.similarity as f32 - 50.) * 0.12 + o.mode as f32 * 1.5;
    let mut ratings = HashMap::new();
    for (number, batch) in groups.iter().enumerate() {
        if number % 32 == 0 {
            check(photos.len() + number)?;
        }
        for &i in batch {
            ratings.insert(i, Rating::new(feat(i), &photos[i], &result[i].category));
        }
        if batch.len() == 1 {
            continue;
        }
        let mut group = batch.clone();
        group.sort_by(|a, b| ratings[b].total.total_cmp(&ratings[a].total));
        let best = group[0];
        let reference = feat(best);
        let mut seen = HashMap::new();
        let mut unique = HashSet::new();
        let mut candidates = vec![];
        // Reserve distinct candidates first. A copy shouldn't consume a best-shot slot.
        for &i in &group {
            if let Some(key) = &data[i].digest
                && !unique.insert(key)
            {
                continue;
            }
            candidates.push(i)
        }
        let intentional = candidates.iter().any(|&i| reference.intentional(feat(i)));
        let mut retain: HashSet<usize> = candidates.into_iter().take(o.minimum).collect();
        for &i in &group {
            if retain.len() >= o.minimum {
                break;
            }
            retain.insert(i);
        }
        for i in group {
            let row = &mut result[i];
            let matched = data[i].digest.as_ref().and_then(|d| seen.insert(d, i));
            if retain.contains(&i) {
                let why = if row.category == "Keep" {
                    if i == best {
                        "Strongest technical balance among closely matching takes".into()
                    } else {
                        "Retained by group minimum".into()
                    }
                } else {
                    format!("Kept to meet group minimum. {}", row.reason)
                };
                row.set("Keep", why);
            } else if matched.is_some() && o.on("Duplicates") {
                row.set(
                    "Duplicates",
                    "Same image and companion bytes as another shot in this group",
                )
            } else if photos[i].edited()
                || intentional
                || reference.distance(feat(i)) > limit * 0.72
            {
                row.set("Keep","Distinct framing, edit, exposure or focus region. Possible intentional sequence.")
            } else if o.on("Redundant") {
                let f = feat(i);
                let gap = reference.score() - f.score();
                let delta = (time(i) - time(best)).abs();
                if gap > 10. - o.mode as f32 * 3.
                    && delta <= 60
                    && row.category != "Exposure"
                    && row.category != "Other"
                {
                    let burst = if delta <= 2 { "Burst" } else { "Similar shot" };
                    row.set("Redundant",format!("{burst} · lower detail or more noise than the best shot ({gap:.0} point gap)"))
                } else if row.category == "Keep" {
                    row.reason = "Alternate take with comparable quality. Kept in place.".into()
                }
            }
        }
    }

    // Broader review groups can protect an additional pick, but never mark
    // another photo for movement. Rank using the original technical flags.
    let review = crate::scenes::review_groups(groups, photos, data, o, &mut check)?;
    for (number, mut group) in review.into_iter().filter(|g| g.len() > 1).enumerate() {
        check(photos.len() + number)?;
        // Protect the same technical keepers regardless of the AI preference.
        group.sort_by(|a, b| ratings[b].total.total_cmp(&ratings[a].total));
        let mut kept = group
            .iter()
            .filter(|&&i| result[i].category == "Keep")
            .count();
        for &i in &group {
            let row = &mut result[i];
            if (i == group[0] || kept < o.minimum) && row.category != "Keep" {
                row.set("Keep", format!("Kept for this group. {}", row.reason));
                kept += 1;
            }
        }
        let faces = |i| feat(i).subject.as_ref().map_or(0, |s| s.faces);
        let max_faces = group.iter().map(|&i| faces(i)).max().unwrap_or(0);
        // Apply model scores only after the technical move plan has been formed.
        for &i in &group {
            ratings
                .get_mut(&i)
                .unwrap()
                .consider_subject(feat(i), o.prefer_smiles);
        }
        group.sort_by(|a, b| ratings[b].total.total_cmp(&ratings[a].total));
        let best = group[0];
        // Use the first distinct contender, even when the runner-up is a copy.
        let contender = group.iter().copied().skip(1).find(|&i| {
            result[i].category == "Keep"
                && (data[best].digest.is_none() || data[i].digest != data[best].digest)
        });
        result[best].close_pick =
            contender.is_some_and(|i| ratings[&best].total - ratings[&i].total < 1.);
        if flagged[best] && result[best].concern.is_none() {
            result[best].concern = Some(result[best].reason.clone());
        }
        if faces(best) < max_faces && result[best].concern.is_none() {
            result[best].concern = Some(
                "Fewer faces detected in this pick than in another take. Check for hidden faces."
                    .into(),
            );
            result[best].subject_question = true;
        }
        for (index, &i) in group.iter().enumerate() {
            let row = &mut result[i];
            row.group = Some(number + 1);
            row.rank = Some(index + 1);
            row.best = i == best;
            let other = if row.best {
                contender.unwrap_or(group[1])
            } else {
                i
            };
            row.comparison = Some(ratings[&best].explain(&ratings[&other]));
            if row.best && row.category != "Keep" {
                row.set("Keep", "Kept as the preferred subject in this group.");
            }
        }
    }
    for (row, a) in result.iter_mut().zip(data) {
        if row.concern.is_some()
            || (row.group.is_some() && !row.best)
            || row.category == "Duplicates"
        {
            continue;
        }
        if let Some(s) = a.features.as_ref().and_then(|f| f.subject.as_ref()) {
            if let Some(why) = s.concern() {
                row.concern = Some(why.into());
                row.subject_question = true;
            } else if row.category == "Blur"
                && s.eye_focus.or(s.subject_focus).is_some_and(|x| x > 0.52)
            {
                row.concern =
                    Some("The subject has detail despite a blur flag. Check before moving.".into());
            }
        }
    }
    Ok(result)
}

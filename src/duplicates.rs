//! Optional exact-duplicate check (Organize 3.1.6, Quick rename and
//! Tools › Find duplicates in 3.1.9).
//!
//! Off until the user ticks **Check for duplicates** or opens Find
//! duplicates. Files are grouped by size, then a short prefix hash, then a
//! full SHA-256 of the contents (streamed). Extras are never deleted; the
//! default action is leave in place. **Move to _Duplicates** puts a copy
//! under `_Duplicates` inside the destination / source root.

use std::collections::{HashMap, HashSet};
use std::io::Read;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use sha2::{Digest, Sha256};

use crate::date_source::{DateConfig, ResolvedDate, resolve_date};
use crate::filetypes;
use crate::plan::{self, DuplicateAction, DuplicateMark, Plan, PlanItem, Status, key, unique_dest_for};
use crate::scan::{self, has_extension};

/// First chunk compared before a full-content hash.
pub const PREFIX_BYTES: u64 = 64 * 1024;
/// Folder created inside the destination root (`base_dir`).
pub const DUPLICATES_FOLDER: &str = "_Duplicates";

/// How many extras were found and the space they occupy.
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DuplicateSummary {
    pub groups: usize,
    pub extras: usize,
    pub bytes: u64,
}

impl DuplicateSummary {
    pub fn is_empty(&self) -> bool {
        self.extras == 0
    }

    /// e.g. "3 duplicates found (2.1 MB)".
    pub fn label(&self) -> String {
        if self.extras == 0 {
            return "No duplicates found".into();
        }
        let n = self.extras;
        let noun = if n == 1 { "duplicate" } else { "duplicates" };
        format!("{n} {noun} found ({})", format_bytes(self.bytes))
    }
}

pub fn format_bytes(n: u64) -> String {
    const KB: u64 = 1024;
    const MB: u64 = 1024 * 1024;
    const GB: u64 = 1024 * 1024 * 1024;
    if n >= GB {
        format!("{:.1} GB", n as f64 / GB as f64)
    } else if n >= MB {
        format!("{:.1} MB", n as f64 / MB as f64)
    } else if n >= KB {
        format!("{:.1} KB", n as f64 / KB as f64)
    } else if n == 1 {
        "1 byte".into()
    } else {
        format!("{n} bytes")
    }
}

/// SHA-256 of up to `limit` bytes (None = the whole file), streamed.
/// Returns `(hex, bytes_read)`.
pub fn hash_file(path: &Path, limit: Option<u64>, cancel: &AtomicBool) -> Result<(String, u64), String> {
    let mut f = std::fs::File::open(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    let mut hasher = Sha256::new();
    let mut buf = [0u8; 64 * 1024];
    let mut read_total = 0u64;
    let cap = limit.unwrap_or(u64::MAX);
    while read_total < cap {
        if cancel.load(Ordering::Relaxed) {
            return Err("Canceled".into());
        }
        let want = std::cmp::min(buf.len() as u64, cap - read_total) as usize;
        let n = f.read(&mut buf[..want]).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
        if n == 0 {
            break;
        }
        hasher.update(&buf[..n]);
        read_total += n as u64;
    }
    Ok((format!("{:x}", hasher.finalize()), read_total))
}

/// Hex SHA-256 of a byte slice (tests and small fixtures).
pub fn hash_bytes(data: &[u8]) -> String {
    let mut hasher = Sha256::new();
    hasher.update(data);
    format!("{:x}", hasher.finalize())
}

/// Destination for **Move to _Duplicates**: `{base_dir}/_Duplicates/{relative subfolders}/{name}`.
pub fn duplicates_dir(item: &PlanItem) -> PathBuf {
    let mut dir = item.base_dir.join(DUPLICATES_FOLDER);
    if let Ok(rel) = item.source.strip_prefix(&item.base_dir)
        && let Some(parent) = rel.parent()
        && !parent.as_os_str().is_empty()
    {
        dir.push(parent);
    }
    dir
}

/// Earliest resolved date wins; missing dates sort last. Tie: shorter path,
/// then alphabetical (case-insensitive).
pub fn cmp_keeper(
    a_date: Option<ResolvedDate>,
    a_path: &Path,
    b_date: Option<ResolvedDate>,
    b_path: &Path,
) -> std::cmp::Ordering {
    use chrono::{Datelike, Timelike};
    fn stamp(d: Option<ResolvedDate>) -> (u8, i32, u32, u32, u32, u32, u32) {
        match d {
            None => (1, i32::MAX, 0, 0, 0, 0, 0),
            Some(d) => {
                let (h, m, s) = if let Some(dt) = d.datetime {
                    (dt.time().hour(), dt.time().minute(), dt.time().second())
                } else {
                    (0, 0, 0)
                };
                (0, d.date.year(), d.date.month(), d.date.day(), h, m, s)
            }
        }
    }
    stamp(a_date)
        .cmp(&stamp(b_date))
        .then_with(|| a_path.as_os_str().len().cmp(&b_path.as_os_str().len()))
        .then_with(|| key(a_path).cmp(&key(b_path)))
}

/// Pick the keeper of a hash group. A file that already exists in a
/// destination folder always wins over one that is only planned to move there.
pub fn choose_keeper<'a>(cands: &'a [KeeperCand<'a>]) -> Option<&'a KeeperCand<'a>> {
    if cands.is_empty() {
        return None;
    }
    let use_dest = cands.iter().any(|c| c.at_dest);
    cands.iter().filter(|c| !use_dest || c.at_dest).min_by(|a, b| cmp_keeper(a.date, a.path, b.date, b.path))
}

#[derive(Debug, Clone)]
pub struct KeeperCand<'a> {
    pub path: &'a Path,
    pub date: Option<ResolvedDate>,
    pub at_dest: bool,
    pub plan_index: Option<usize>,
    pub size: u64,
}

/// How [`annotate_plan_with`] treats extras and destination folders.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct AnnotateOpts {
    /// Also compare against files already in the destination Month YYYY
    /// folders the plan would land in (Organize). Off for Quick rename
    /// and Tools › Find duplicates (compare the selection / scan only).
    pub scan_dest_folders: bool,
    /// Leave in place keeps the planned rename or move (Quick rename:
    /// extras are still renamed in place, only flagged). When false
    /// (Organize / Find duplicates), Leave means do not move or rename.
    pub leave_keeps_planned: bool,
}

impl Default for AnnotateOpts {
    fn default() -> Self {
        AnnotateOpts { scan_dest_folders: true, leave_keeps_planned: false }
    }
}

/// Mark extras on `plan` with the Organize defaults (scan destination
/// folders; Leave means do not move). `exts` is the type list (image/video
/// only). Cancelable; progress is `(done, total)` over files that need hashing.
pub fn annotate_plan(
    plan: &mut Plan,
    exts: &[String],
    date: &DateConfig,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(usize, usize),
) -> DuplicateSummary {
    annotate_plan_with(plan, exts, date, cancel, progress, AnnotateOpts::default())
}

/// Like [`annotate_plan`], with explicit leave / destination-scan behaviour.
pub fn annotate_plan_with(
    plan: &mut Plan,
    exts: &[String],
    date: &DateConfig,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(usize, usize),
    opts: AnnotateOpts,
) -> DuplicateSummary {
    let media: Vec<String> = if exts.iter().any(|e| e == "*") {
        scan::MEDIA_EXTENSIONS.iter().map(|s| (*s).to_string()).collect()
    } else {
        exts.iter().filter(|e| scan::is_media_extension(e)).cloned().collect()
    };
    if media.is_empty() {
        progress(0, 0);
        return DuplicateSummary::default();
    }
    let source_keys: HashSet<String> = plan.items.iter().map(|i| key(&i.source)).collect();

    let dest_dirs = if opts.scan_dest_folders { dest_dirs_of(plan) } else { Vec::new() };
    let dest_keys: HashSet<String> = dest_dirs.iter().map(|p| key(p)).collect();

    struct Node {
        path: PathBuf,
        size: u64,
        date: Option<ResolvedDate>,
        at_dest: bool,
        plan_index: Option<usize>,
    }

    let mut nodes: Vec<Node> = Vec::new();

    for (i, it) in plan.items.iter().enumerate() {
        if matches!(it.status, Status::Error(_)) || it.is_dir {
            continue;
        }
        if !it.source.is_file() {
            continue;
        }
        if !has_extension(&it.source, &media) {
            continue;
        }
        let Ok(meta) = std::fs::metadata(&it.source) else { continue };
        let at_dest = dest_keys.contains(&key(&it.current_dir));
        nodes.push(Node {
            path: it.source.clone(),
            size: meta.len(),
            date: it.date.or_else(|| resolve_date(&it.source, Some(&meta), date)),
            at_dest,
            plan_index: Some(i),
        });
    }

    for dir in &dest_dirs {
        if cancel.load(Ordering::Relaxed) {
            return DuplicateSummary::default();
        }
        let Ok(rd) = std::fs::read_dir(dir) else { continue };
        for ent in rd.flatten() {
            let p = ent.path();
            if !p.is_file() {
                continue;
            }
            if source_keys.contains(&key(&p)) {
                continue;
            }
            let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if filetypes::is_protected_name(&name) {
                continue;
            }
            if !media.is_empty() && !has_extension(&p, &media) {
                continue;
            }
            let Ok(meta) = ent.metadata() else { continue };
            if !meta.is_file() {
                continue;
            }
            nodes.push(Node {
                path: p.clone(),
                size: meta.len(),
                date: resolve_date(&p, Some(&meta), date),
                at_dest: true,
                plan_index: None,
            });
        }
    }

    // size -> indices
    let mut by_size: HashMap<u64, Vec<usize>> = HashMap::new();
    for (i, n) in nodes.iter().enumerate() {
        by_size.entry(n.size).or_default().push(i);
    }
    let size_groups: Vec<Vec<usize>> = by_size.into_values().filter(|v| v.len() >= 2).collect();
    let to_hash: usize = size_groups.iter().map(|v| v.len()).sum();
    if to_hash == 0 {
        progress(0, 0);
        return DuplicateSummary::default();
    }

    let mut hashed = 0usize;
    let mut bump = |n: usize| {
        hashed += n;
        progress(hashed, to_hash);
    };

    // prefix hash, then full hash for prefix collisions
    let mut prefix_of: HashMap<usize, String> = HashMap::new();
    for grp in &size_groups {
        for &i in grp {
            if cancel.load(Ordering::Relaxed) {
                return DuplicateSummary::default();
            }
            let limit = Some(PREFIX_BYTES.min(nodes[i].size));
            if let Ok((h, _)) = hash_file(&nodes[i].path, limit, cancel) {
                prefix_of.insert(i, h);
            }
            bump(1);
        }
    }

    let mut by_prefix: HashMap<(u64, String), Vec<usize>> = HashMap::new();
    for grp in &size_groups {
        for &i in grp {
            if let Some(h) = prefix_of.get(&i) {
                by_prefix.entry((nodes[i].size, h.clone())).or_default().push(i);
            }
        }
    }

    // Full hash only when prefix collided (and the file is longer than the prefix).
    let mut full_of: HashMap<usize, String> = HashMap::new();
    for grp in by_prefix.values().filter(|v| v.len() >= 2) {
        for &i in grp {
            if cancel.load(Ordering::Relaxed) {
                return DuplicateSummary::default();
            }
            if nodes[i].size <= PREFIX_BYTES {
                if let Some(h) = prefix_of.get(&i) {
                    full_of.insert(i, h.clone());
                }
                continue;
            }
            if let Ok((h, _)) = hash_file(&nodes[i].path, None, cancel) {
                full_of.insert(i, h);
            }
        }
    }

    let mut by_full: HashMap<(u64, String), Vec<usize>> = HashMap::new();
    for (i, h) in &full_of {
        by_full.entry((nodes[*i].size, h.clone())).or_default().push(*i);
    }

    let mut summary = DuplicateSummary::default();
    let mut reserved: HashSet<String> =
        plan.items.iter().filter(|i| i.status == Status::Move).map(|i| key(&i.dest_path)).collect();

    for grp in by_full.values().filter(|v| v.len() >= 2) {
        let cands: Vec<KeeperCand> = grp
            .iter()
            .map(|&i| KeeperCand {
                path: nodes[i].path.as_path(),
                date: nodes[i].date,
                at_dest: nodes[i].at_dest,
                plan_index: nodes[i].plan_index,
                size: nodes[i].size,
            })
            .collect();
        let Some(keeper) = choose_keeper(&cands) else { continue };
        let keeper_path = keeper.path.to_path_buf();
        let keeper_label = keeper_label(plan, &keeper_path);
        let size = keeper.size;
        let mut extras_here = 0u32;
        for c in &cands {
            if plan::same_file(c.path, &keeper_path) || key(c.path) == key(&keeper_path) {
                continue;
            }
            let Some(idx) = c.plan_index else { continue };
            let item = &mut plan.items[idx];
            // A dest-existing plan item that lost still counts as an extra
            // (leave in place, or move out to _Duplicates).
            item.duplicate = Some(DuplicateMark {
                keeper: keeper_path.clone(),
                keeper_label: keeper_label.clone(),
                size,
                action: DuplicateAction::Leave,
                leave_status: if opts.leave_keeps_planned { item.status.clone() } else { Status::Duplicate },
                leave_dest_dir: item.dest_dir.clone(),
                leave_dest_path: item.dest_path.clone(),
                leave_new_name: item.new_name.clone(),
                leave_renamed_for_collision: item.renamed_for_collision,
            });
            item.include = true;
            if !opts.leave_keeps_planned {
                if item.status == Status::Move {
                    // Do not create a " (1)" copy of the keeper.
                    item.status = Status::Duplicate;
                } else if matches!(item.status, Status::AlreadySorted | Status::Unchanged) {
                    item.status = Status::Duplicate;
                }
                reserved.remove(&key(&item.dest_path));
            }
            extras_here += 1;
            summary.extras += 1;
            summary.bytes += size;
        }
        if extras_here > 0 {
            summary.groups += 1;
        }
        let _ = reserved;
    }
    summary
}

fn keeper_label(plan: &Plan, path: &Path) -> String {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| path.display().to_string());
    if let Ok(rel) = path.strip_prefix(&plan.root) {
        let s = rel.to_string_lossy().replace('\\', "/");
        if !s.is_empty() && s != name {
            return s;
        }
    }
    name
}

fn dest_dirs_of(plan: &Plan) -> Vec<PathBuf> {
    let mut seen = HashSet::new();
    let mut out = Vec::new();
    let mut push = |dir: &PathBuf| {
        if dir.as_os_str().is_empty() || !dir.is_dir() {
            return;
        }
        if seen.insert(key(dir)) {
            out.push(dir.clone());
        }
    };
    for it in &plan.items {
        if it.is_dir {
            continue;
        }
        // The Month YYYY (or rename-in-place) folder this file would land in,
        // if it already exists on disk. Not the file's current folder unless
        // it is already sorted there.
        if it.status == Status::Move {
            push(&it.dest_dir);
        }
        if it.status == Status::AlreadySorted {
            push(&it.current_dir);
        }
    }
    out
}

/// Apply the current **Move to _Duplicates** / Leave choice to a plan item.
/// Returns true if the item changed.
pub fn apply_action(item: &mut PlanItem, action: DuplicateAction, reserved: &mut HashSet<String>) -> bool {
    let Some(mark) = item.duplicate.as_mut() else { return false };
    if mark.action == action {
        return false;
    }
    mark.action = action;
    match action {
        DuplicateAction::Leave => {
            reserved.remove(&key(&item.dest_path));
            let mark = item.duplicate.as_ref().unwrap();
            item.dest_dir = mark.leave_dest_dir.clone();
            item.dest_path = mark.leave_dest_path.clone();
            item.new_name = mark.leave_new_name.clone();
            item.renamed_for_collision = mark.leave_renamed_for_collision;
            item.status = mark.leave_status.clone();
            if item.status == Status::Move && item.include {
                reserved.insert(key(&item.dest_path));
            }
        }
        DuplicateAction::MoveToDuplicates => {
            if !item.include {
                item.status = Status::Duplicate;
                return true;
            }
            let dir = duplicates_dir(item);
            let orig = item.original_name();
            let name = if let Some(std_name) = crate::plan::standardized_file_name(&orig) {
                let std_ext = crate::plan::split_name(&std_name).1;
                let planned_ext = crate::plan::split_name(&item.new_name).1;
                if planned_ext.eq_ignore_ascii_case(std_ext) {
                    std_name
                } else {
                    orig
                }
            } else {
                orig
            };
            let (dest, renamed) = unique_dest_for(&dir, &name, reserved, Some(&item.source));
            reserved.insert(key(&dest));
            item.dest_dir = dir;
            item.dest_path = dest;
            item.new_name = item.final_name();
            item.renamed_for_collision = renamed;
            item.status = Status::Move;
        }
    }
    true
}

/// Refresh dest reservations after a checkbox / action change on one row.
pub fn reserved_dests(plan: &Plan) -> HashSet<String> {
    plan.items.iter().filter(|i| i.status == Status::Move && i.include).map(|i| key(&i.dest_path)).collect()
}

/// Build a report-only plan of image/video files for Tools › Find duplicates.
/// Items start as Unchanged (Leave = report only). `base_dir` is the scan root
/// so Move to `_Duplicates` lands under `{root}/_Duplicates/…`.
pub fn plan_for_scan(root: &Path, files: &[PathBuf], date: &DateConfig) -> Plan {
    let mut items = Vec::new();
    for f in files {
        if !f.is_file() {
            continue;
        }
        let mut item = PlanItem::new(f.clone());
        item.base_dir = root.to_path_buf();
        item.dest_dir = item.current_dir.clone();
        item.dest_path = item.source.clone();
        item.new_name = item.original_name();
        item.status = Status::Unchanged;
        if let Ok(meta) = std::fs::metadata(f) {
            item.date = resolve_date(f, Some(&meta), date);
        }
        items.push(item);
    }
    Plan { root: root.to_path_buf(), items }
}

/// Change one extra's Leave / Move to _Duplicates action.
pub fn set_action(plan: &mut Plan, index: usize, action: DuplicateAction) {
    let mut reserved = reserved_dests(plan);
    if let Some(it) = plan.items.get(index) {
        reserved.remove(&key(&it.dest_path));
    }
    if let Some(it) = plan.items.get_mut(index) {
        apply_action(it, action, &mut reserved);
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::date_source::{DateConfig, DateMode, SourceKind};
    use crate::ops;
    use crate::plan::{PlanOptions, stages_with_rules};
    use crate::template::DEFAULT_TEMPLATE;
    use std::fs;
    use std::sync::atomic::AtomicBool;
    use std::time::{Duration, SystemTime};

    fn write_dated(p: &Path, bytes: &[u8], unix: u64) {
        if let Some(d) = p.parent() {
            fs::create_dir_all(d).unwrap();
        }
        fs::write(p, bytes).unwrap();
        let t = SystemTime::UNIX_EPOCH + Duration::from_secs(unix);
        fs::File::options().write(true).open(p).unwrap().set_modified(t).unwrap();
    }

    fn ext_jpg() -> Vec<String> {
        vec!["jpg".into()]
    }

    fn mod_date() -> DateConfig {
        DateConfig { mode: DateMode::Only(SourceKind::Modified), ..Default::default() }
    }

    fn plan_of(root: &Path, files: &[PathBuf]) -> Plan {
        let opts = PlanOptions {
            template: DEFAULT_TEMPLATE.into(),
            date: mod_date(),
            sort_into_folders: true,
            ..Default::default()
        };
        let stages = stages_with_rules(&[], &ext_jpg()).unwrap();
        let cancel = AtomicBool::new(false);
        plan::build_plan(root, files, &opts, &stages, &cancel, &mut |_, _| {})
    }

    fn annotate(plan: &mut Plan) -> DuplicateSummary {
        let cancel = AtomicBool::new(false);
        annotate_plan(plan, &ext_jpg(), &mod_date(), &cancel, &mut |_, _| {})
    }

    // 2024-03-15 12:00 UTC and 2023-07-15 12:00 UTC (stable across zones)
    const MAR_2024: u64 = 1_710_504_000;
    const JUL_2023: u64 = 1_689_422_400;
    // 2023-07-20 12:00 UTC — same month as JUL_2023, later day
    const JUL_2023_LATE: u64 = 1_689_854_400;

    #[test]
    fn hash_bytes_and_file_and_prefix_agree_for_small_files() {
        let data = b"hello exact duplicate";
        let want = hash_bytes(data);
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.jpg");
        fs::write(&p, data).unwrap();
        let cancel = AtomicBool::new(false);
        let (full, n) = hash_file(&p, None, &cancel).unwrap();
        assert_eq!(full, want);
        assert_eq!(n, data.len() as u64);
        let (pref, n2) = hash_file(&p, Some(PREFIX_BYTES), &cancel).unwrap();
        assert_eq!(pref, full, "short file: prefix hash equals full hash");
        assert_eq!(n2, data.len() as u64);
    }

    #[test]
    fn grouping_same_size_same_hash_different_content_split() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("a.jpg");
        let b = d.path().join("b.jpg");
        let c = d.path().join("c.jpg");
        write_dated(&a, b"SAME-BYTES-XXXX", JUL_2023);
        write_dated(&b, b"SAME-BYTES-XXXX", MAR_2024);
        write_dated(&c, b"OTHER-BYTES-XXXX", MAR_2024);
        let mut plan = plan_of(d.path(), &[a.clone(), b.clone(), c.clone()]);
        let sum = annotate(&mut plan);
        assert_eq!(sum.extras, 1);
        assert_eq!(sum.groups, 1);
        assert_eq!(sum.bytes, 15);
        // earliest date is a (Jul 2023); b is the extra
        let pa = plan.items.iter().find(|i| i.source == a).unwrap();
        let pb = plan.items.iter().find(|i| i.source == b).unwrap();
        let pc = plan.items.iter().find(|i| i.source == c).unwrap();
        assert!(pa.duplicate.is_none(), "earliest is the keeper");
        assert!(pb.duplicate.is_some());
        assert_eq!(pb.duplicate.as_ref().unwrap().keeper, a);
        assert!(matches!(pb.status, Status::Duplicate));
        assert!(pc.duplicate.is_none(), "different content is not a duplicate");
    }

    #[test]
    fn keeper_is_earliest_date_then_shorter_path_then_alpha() {
        // same date, shorter path wins; same length, alphabetical
        let d = tempfile::tempdir().unwrap();
        let alpha = d.path().join("a.jpg");
        let zee = d.path().join("z.jpg");
        write_dated(&alpha, b"TIE", MAR_2024);
        write_dated(&zee, b"TIE", MAR_2024);
        let mut plan = plan_of(d.path(), &[zee.clone(), alpha.clone()]);
        annotate(&mut plan);
        let extra = plan.items.iter().find(|i| i.duplicate.is_some()).unwrap();
        assert_eq!(extra.source, zee, "z.jpg loses to a.jpg alphabetically at the same path length and date");
        assert_eq!(extra.duplicate.as_ref().unwrap().keeper, alpha);

        let d2 = tempfile::tempdir().unwrap();
        let nested = d2.path().join("sub");
        fs::create_dir(&nested).unwrap();
        let short = d2.path().join("p.jpg");
        let longp = nested.join("p.jpg");
        write_dated(&short, b"TIE2", MAR_2024);
        write_dated(&longp, b"TIE2", MAR_2024);
        let mut plan = plan_of(d2.path(), &[longp.clone(), short.clone()]);
        annotate(&mut plan);
        let extra = plan.items.iter().find(|i| i.duplicate.is_some()).unwrap();
        assert_eq!(extra.source, longp, "longer path loses when dates match");
        assert_eq!(extra.duplicate.as_ref().unwrap().keeper, short);
    }

    #[test]
    fn existing_file_at_destination_is_the_keeper() {
        let d = tempfile::tempdir().unwrap();
        // Already-sorted keeper in March 2024 (MAR_2024), newer than the
        // incoming extra — dest-existing still wins.
        let dest = d.path().join("July 2023");
        let keeper = dest.join("keep.jpg");
        let incoming = d.path().join("card.jpg");
        write_dated(&keeper, b"IDENTICAL-PHOTO", JUL_2023_LATE); // later date, already at dest
        write_dated(&incoming, b"IDENTICAL-PHOTO", JUL_2023); // earlier date, but not at dest
        // Only the incoming file is in the plan (as when include-subfolders is off).
        let mut plan = plan_of(d.path(), &[incoming.clone()]);
        assert!(plan.items[0].status == Status::Move, "incoming is planned to move into the month folder");
        let sum = annotate(&mut plan);
        assert_eq!(sum.extras, 1);
        let it = &plan.items[0];
        assert_eq!(it.duplicate.as_ref().unwrap().keeper, keeper);
        assert!(matches!(it.status, Status::Duplicate), "must not move in as a (1) copy");
        assert_eq!(it.duplicate.as_ref().unwrap().action, DuplicateAction::Leave);
    }

    #[test]
    fn duplicates_path_preserves_source_relative_subfolders() {
        let d = tempfile::tempdir().unwrap();
        let sub = d.path().join("DCIM");
        fs::create_dir(&sub).unwrap();
        let f = sub.join("img.jpg");
        write_dated(&f, b"X", MAR_2024);
        let plan = plan_of(d.path(), &[f.clone()]);
        let it = &plan.items[0];
        let dir = duplicates_dir(it);
        // Destination root is the file's base_dir (DCIM), where Month YYYY would be created.
        assert_eq!(it.base_dir, sub);
        assert_eq!(dir, sub.join("_Duplicates"));
        // unique dest name uses original name
        let (p, clash) = unique_dest_for(&dir, &it.original_name(), &HashSet::new(), Some(&it.source));
        assert_eq!(p, dir.join("img.jpg"));
        assert!(!clash);
    }

    #[test]
    fn move_to_duplicates_and_undo_restores_and_keeps_existing() {
        let d = tempfile::tempdir().unwrap();
        let dest = d.path().join("DCIM").join("July 2023");
        let keeper = dest.join("keep.jpg");
        let incoming = d.path().join("DCIM").join("card.jpg");
        write_dated(&keeper, b"SAME-IMG", JUL_2023_LATE);
        write_dated(&incoming, b"SAME-IMG", JUL_2023);
        let mut plan = plan_of(d.path(), &[incoming.clone()]);
        annotate(&mut plan);
        assert_eq!(plan.items.len(), 1);
        let mut reserved = reserved_dests(&plan);
        apply_action(&mut plan.items[0], DuplicateAction::MoveToDuplicates, &mut reserved);
        assert!(plan.items[0].include);
        assert_eq!(plan.items[0].status, Status::Move);
        let dest_path = plan.items[0].dest_path.clone();
        assert_eq!(dest_path, d.path().join("DCIM").join("_Duplicates").join("card.jpg"));

        let cancel = AtomicBool::new(false);
        let rep = ops::execute_with(&plan, &cancel, &mut |_, _, _| {}, true);
        assert!(rep.errors.is_empty(), "{:?}", rep.errors);
        assert_eq!(rep.moved, 1);
        assert!(dest_path.is_file(), "moved into _Duplicates");
        assert!(keeper.is_file(), "existing dest file is never deleted");
        assert!(!incoming.exists(), "source was moved");

        let log = rep.undo_log.expect("undo log");
        let u = ops::undo(&log, &mut |_, _| {});
        assert!(u.errors.is_empty(), "{:?}", u.errors);
        assert!(incoming.is_file(), "undo puts the extra back");
        assert!(keeper.is_file());
        assert!(!dest_path.exists(), "the created _Duplicates file is gone");
    }

    #[test]
    fn leave_in_place_is_not_moved_on_apply() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("a.jpg");
        let b = d.path().join("b.jpg");
        write_dated(&a, b"ZZ", JUL_2023);
        write_dated(&b, b"ZZ", MAR_2024);
        let mut plan = plan_of(d.path(), &[a.clone(), b.clone()]);
        annotate(&mut plan);
        let extra = plan.items.iter().find(|i| i.duplicate.is_some()).unwrap();
        assert_eq!(extra.source, b);
        assert_eq!(extra.duplicate.as_ref().unwrap().action, DuplicateAction::Leave);
        assert!(matches!(extra.status, Status::Duplicate));
        let cancel = AtomicBool::new(false);
        let rep = ops::execute_with(&plan, &cancel, &mut |_, _, _| {}, true);
        assert!(b.is_file(), "left in place");
        // keeper a may have been moved into March 2024
        assert!(rep.errors.is_empty(), "{:?}", rep.errors);
        assert!(rep.moved <= 1);
        assert!(a.exists() || d.path().join("July 2023").join("a.jpg").is_file());
    }

    #[test]
    fn cancel_stops_before_marking() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("a.jpg");
        let b = d.path().join("b.jpg");
        write_dated(&a, b"YY", JUL_2023);
        write_dated(&b, b"YY", MAR_2024);
        let mut plan = plan_of(d.path(), &[a, b]);
        let cancel = AtomicBool::new(true);
        let sum = annotate_plan(&mut plan, &ext_jpg(), &mod_date(), &cancel, &mut |_, _| {});
        assert_eq!(sum, DuplicateSummary::default());
        assert!(plan.items.iter().all(|i| i.duplicate.is_none()));
    }

    fn quick_opts() -> AnnotateOpts {
        AnnotateOpts { scan_dest_folders: false, leave_keeps_planned: true }
    }

    fn find_opts() -> AnnotateOpts {
        AnnotateOpts { scan_dest_folders: false, leave_keeps_planned: false }
    }

    #[test]
    fn quick_rename_leave_still_renames_the_extra() {
        let d = tempfile::tempdir().unwrap();
        let a = d.path().join("keep.jpg");
        let b = d.path().join("copy.jpg");
        write_dated(&a, b"QQ-BYTES", JUL_2023);
        write_dated(&b, b"QQ-BYTES", MAR_2024);
        let mut settings = crate::quick_rename::QuickSettings::default();
        settings.prefix = "Trip_".into();
        let date = settings.date_config(crate::filename_date::DateOrder::Us);
        let cancel = AtomicBool::new(false);
        let mut plan = crate::quick_rename::build_plan(
            d.path(),
            &[a.clone(), b.clone()],
            &[],
            &settings,
            &date,
            true,
            &cancel,
            &mut |_, _| {},
        );
        for it in &mut plan.items {
            it.base_dir = d.path().to_path_buf();
        }
        let sum = annotate_plan_with(&mut plan, &ext_jpg(), &date, &cancel, &mut |_, _| {}, quick_opts());
        assert_eq!(sum.extras, 1);
        let extra = plan.items.iter().find(|i| i.duplicate.is_some()).unwrap();
        assert_eq!(extra.source, b);
        assert!(matches!(extra.status, Status::Move), "Leave in place still renames on Quick rename");
        assert_ne!(extra.dest_path, extra.source, "planned new name is kept");
        assert_eq!(extra.duplicate.as_ref().unwrap().action, DuplicateAction::Leave);
        let keeper = plan.items.iter().find(|i| i.source == a).unwrap();
        assert!(keeper.duplicate.is_none());
        assert!(matches!(keeper.status, Status::Move));
        let rep = ops::execute_with(&plan, &cancel, &mut |_, _, _| {}, true);
        assert!(rep.errors.is_empty(), "{:?}", rep.errors);
        assert!(!b.exists(), "extra was renamed in place");
        assert!(extra.dest_path.is_file());
        assert!(keeper.dest_path.is_file() || a.is_file());
        let log = rep.undo_log.expect("undo log");
        let u = ops::undo(&log, &mut |_, _| {});
        assert!(u.errors.is_empty(), "{:?}", u.errors);
        assert!(a.is_file() && b.is_file(), "undo restores both original names");
    }

    #[test]
    fn quick_rename_move_to_duplicates_under_source_root_and_undo() {
        let d = tempfile::tempdir().unwrap();
        let sub = d.path().join("DCIM");
        fs::create_dir(&sub).unwrap();
        let a = sub.join("keep.jpg");
        let b = sub.join("copy.jpg");
        write_dated(&a, b"RR-BYTES", JUL_2023);
        write_dated(&b, b"RR-BYTES", MAR_2024);
        let settings = crate::quick_rename::QuickSettings::default();
        let date = settings.date_config(crate::filename_date::DateOrder::Us);
        let cancel = AtomicBool::new(false);
        let mut plan = crate::quick_rename::build_plan(
            d.path(),
            &[a.clone(), b.clone()],
            &[],
            &settings,
            &date,
            true,
            &cancel,
            &mut |_, _| {},
        );
        for it in &mut plan.items {
            it.base_dir = d.path().to_path_buf();
        }
        annotate_plan_with(&mut plan, &ext_jpg(), &date, &cancel, &mut |_, _| {}, quick_opts());
        let idx = plan.items.iter().position(|i| i.duplicate.is_some()).unwrap();
        assert_eq!(plan.items[idx].source, b);
        set_action(&mut plan, idx, DuplicateAction::MoveToDuplicates);
        let extra = &plan.items[idx];
        assert!(matches!(extra.status, Status::Move));
        assert_eq!(extra.dest_dir, d.path().join("_Duplicates").join("DCIM"));
        assert_eq!(extra.dest_path, d.path().join("_Duplicates").join("DCIM").join("copy.jpg"));
        let rep = ops::execute_with(&plan, &cancel, &mut |_, _, _| {}, true);
        assert!(rep.errors.is_empty(), "{:?}", rep.errors);
        assert!(!b.exists());
        assert!(d.path().join("_Duplicates").join("DCIM").join("copy.jpg").is_file());
        assert!(a.is_file() || plan.items.iter().find(|i| i.source == a).unwrap().dest_path.is_file());
        let log = rep.undo_log.expect("undo log");
        let u = ops::undo(&log, &mut |_, _| {});
        assert!(u.errors.is_empty(), "{:?}", u.errors);
        assert!(b.is_file(), "undo restores the extra");
        assert!(!d.path().join("_Duplicates").join("DCIM").join("copy.jpg").exists());
    }

    #[test]
    fn find_duplicates_scan_leave_is_report_only_move_and_undo() {
        let d = tempfile::tempdir().unwrap();
        let sub = d.path().join("pics");
        fs::create_dir(&sub).unwrap();
        let a = sub.join("keep.jpg");
        let b = sub.join("copy.jpg");
        let other = d.path().join("notes.txt");
        write_dated(&a, b"SS-BYTES", JUL_2023);
        write_dated(&b, b"SS-BYTES", MAR_2024);
        fs::write(&other, b"SS-BYTES").unwrap(); // same bytes, not image/video
        let date = mod_date();
        let mut plan = plan_for_scan(d.path(), &[a.clone(), b.clone(), other.clone()], &date);
        // notes.txt is not a jpg; annotate still only hashes media if we pass jpg exts
        let cancel = AtomicBool::new(false);
        let sum = annotate_plan_with(&mut plan, &ext_jpg(), &date, &cancel, &mut |_, _| {}, find_opts());
        assert_eq!(sum.extras, 1, "the text file is not compared");
        let extra = plan.items.iter().find(|i| i.duplicate.is_some()).unwrap();
        assert_eq!(extra.source, b);
        assert!(matches!(extra.status, Status::Duplicate));
        assert_eq!(extra.duplicate.as_ref().unwrap().action, DuplicateAction::Leave);
        let cancel = AtomicBool::new(false);
        let rep = ops::execute_with(&plan, &cancel, &mut |_, _, _| {}, true);
        assert!(rep.errors.is_empty(), "{:?}", rep.errors);
        assert!(b.is_file(), "Leave is report only");
        assert_eq!(rep.moved, 0);
        // now move
        let idx = plan.items.iter().position(|i| i.duplicate.is_some()).unwrap();
        set_action(&mut plan, idx, DuplicateAction::MoveToDuplicates);
        assert_eq!(plan.items[idx].dest_path, d.path().join("_Duplicates").join("pics").join("copy.jpg"));
        let rep = ops::execute_with(&plan, &cancel, &mut |_, _, _| {}, true);
        assert!(rep.errors.is_empty(), "{:?}", rep.errors);
        assert!(!b.exists());
        assert!(d.path().join("_Duplicates").join("pics").join("copy.jpg").is_file());
        assert!(a.is_file(), "keeper stays");
        let u = ops::undo(&rep.undo_log.unwrap(), &mut |_, _| {});
        assert!(u.errors.is_empty(), "{:?}", u.errors);
        assert!(b.is_file());
    }
}

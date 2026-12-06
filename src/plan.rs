//! Planning: turn scanned files into a list of operations, without touching
//! the disk (other than reading metadata).
//!
//! Each file becomes a [`PlanItem`] which is passed through an ordered list of
//! [`Stage`]s. Today:
//!
//! 1. [`RenameStage`] – ordered Renamer-style rules ([`crate::rename`]);
//!    with no enabled rules it keeps the original name (v1 behaviour).
//! 2. [`FolderStage`] – computes the `Month YYYY` destination folder from the
//!    folder-name template (or keeps the current folder when sorting into
//!    month folders is switched off).
//!
//! Then collisions are resolved (never overwrite: " (1)", " (2)", ...),
//! including collisions between files renamed within the same batch.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::Mutex;
use std::sync::atomic::{AtomicBool, Ordering};

use crate::date_source::{DateConfig, ResolvedDate, resolve_date};
use crate::rename::{
    MAX_PATH_UTF16, NameParts, RenameRule, RuleContext, RuleSpec, compile_rules, sanitize_file_name, utf16_len,
};
use crate::template::{DEFAULT_TEMPLATE, format_folder_parts, sorted_levels};

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Status {
    /// Will be moved to `dest_path`.
    Move,
    /// Already in the correct folder.
    AlreadySorted,
    /// No date could be determined (and fallback = skip).
    NoDate,
    /// Could not read the file, etc.
    Error(String),
    /// Month-folder sorting is off and the rules do not change the name.
    Unchanged,
    /// 3.1.6+: exact duplicate of another file. Left in place (Organize /
    /// Find duplicates) unless the user chooses Move to _Duplicates.
    Duplicate,
}

impl Status {
    pub fn label(&self) -> &str {
        match self {
            Status::Move => "Move",
            Status::AlreadySorted => "Already sorted",
            Status::NoDate => "No date (skipped)",
            Status::Error(_) => "Error",
            Status::Unchanged => "Unchanged",
            Status::Duplicate => "Duplicate",
        }
    }
}

/// What to do with an exact duplicate (Organize, Quick rename, Find duplicates).
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DuplicateAction {
    /// Default. Organize / Find duplicates: do not move or rename.
    /// Quick rename: still apply the planned in-place rename, only flag it.
    Leave,
    /// Move it to `_Duplicates` under the destination root.
    MoveToDuplicates,
}

impl DuplicateAction {
    pub fn label(self) -> &'static str {
        match self {
            DuplicateAction::Leave => "Leave in place",
            DuplicateAction::MoveToDuplicates => "Move to _Duplicates",
        }
    }
}

/// Set when this plan item is an exact duplicate of `keeper`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DuplicateMark {
    pub keeper: PathBuf,
    pub keeper_label: String,
    pub size: u64,
    pub action: DuplicateAction,
    /// Status and destination restored when the user picks Leave in place.
    /// On Organize / Find duplicates this is `Status::Duplicate` (do not
    /// move or rename). On Quick rename it is the planned in-place rename.
    pub leave_status: Status,
    pub leave_dest_dir: PathBuf,
    pub leave_dest_path: PathBuf,
    pub leave_new_name: String,
    pub leave_renamed_for_collision: bool,
}

#[derive(Debug, Clone)]
pub struct PlanItem {
    pub source: PathBuf,
    /// Folder the file currently lives in.
    pub current_dir: PathBuf,
    /// Folder in which the `Month YYYY` folder is created (normally
    /// `current_dir`; its parent if the file already sits in a sorted folder).
    pub base_dir: PathBuf,
    pub date: Option<ResolvedDate>,
    /// File name after the rename stage (no collision suffix yet).
    pub new_name: String,
    /// Destination folder name, e.g. "October 2026".
    pub dest_folder_name: String,
    pub dest_dir: PathBuf,
    /// Final destination including any collision suffix.
    pub dest_path: PathBuf,
    /// True if a " (n)" suffix was added.
    pub renamed_for_collision: bool,
    pub status: Status,
    /// Notes for the preview (name fixed for Windows, long path, ...).
    pub warnings: Vec<String>,
    /// 3.0.6: this item renames a folder (Plex "Rename only" folder-name
    /// fixes), not a file. Folder items come after all file items.
    pub is_dir: bool,
    /// 3.1.4: remove this folder only if it is empty at Apply time
    /// (empty Subs / Subtitles folders after subtitles are moved).
    pub remove_if_empty: bool,
    /// When false, Apply skips this row (Organize per-row untick). Default true.
    pub include: bool,
    /// 3.1.6+: this file is an exact duplicate of `keeper`.
    pub duplicate: Option<DuplicateMark>,
}

impl PlanItem {
    pub(crate) fn new(source: PathBuf) -> Self {
        let current_dir = source.parent().map(Path::to_path_buf).unwrap_or_default();
        let new_name = source.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        PlanItem {
            base_dir: current_dir.clone(),
            current_dir,
            date: None,
            new_name,
            dest_folder_name: String::new(),
            dest_dir: PathBuf::new(),
            dest_path: PathBuf::new(),
            renamed_for_collision: false,
            status: Status::Move,
            warnings: Vec::new(),
            is_dir: false,
            remove_if_empty: false,
            include: true,
            duplicate: None,
            source,
        }
    }

    /// The file's current name.
    pub fn original_name(&self) -> String {
        self.source.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }

    /// Final file name (after rules and any collision suffix).
    pub fn final_name(&self) -> String {
        if self.dest_path.as_os_str().is_empty() {
            return self.new_name.clone();
        }
        self.dest_path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
    }

    /// True if the file will get a different name (rules or collision).
    pub fn is_renamed(&self) -> bool {
        self.status == Status::Move && self.final_name() != self.original_name()
    }

    /// True if the file stays in its folder and is only renamed.
    pub fn is_rename_only(&self) -> bool {
        self.status == Status::Move && self.dest_dir == self.current_dir
    }
}

#[derive(Debug, Clone)]
pub struct PlanOptions {
    pub template: String,
    pub date: DateConfig,
    /// Move files into `Month YYYY` folders (v1 behaviour). When false the
    /// files stay in their folder and only the rename rules apply.
    pub sort_into_folders: bool,
    /// 3.1.10: change JPEG aliases (and `.JPG`) to `.jpg`, and `.mpeg` /
    /// `.mpe` (and `.MPG`) to `.mpg`. On by default. Not a rename rule.
    pub standardize_extensions: bool,
}

impl Default for PlanOptions {
    fn default() -> Self {
        PlanOptions {
            template: DEFAULT_TEMPLATE.to_string(),
            date: DateConfig::default(),
            sort_into_folders: true,
            standardize_extensions: true,
        }
    }
}

/// Shared data available to every stage.
pub struct StageContext<'a> {
    pub root: &'a Path,
    pub options: &'a PlanOptions,
}

/// One step of the pipeline. Stages only run on items whose status is
/// still [`Status::Move`].
pub trait Stage: Send + Sync {
    fn name(&self) -> &str;
    fn process(&self, item: &mut PlanItem, ctx: &StageContext);
}

/// Runs the ordered rename rules (see [`crate::rename`]) on the file name.
/// With no rules this is a no-op, which keeps v1 behaviour byte-identical.
///
/// Safety: only files whose extension is in `allowed_exts` are renamed, the
/// extension can only change its letter case, and the result is sanitised
/// into a single valid Windows file name (never a path), so a rename can
/// never move a file to another folder by itself.
#[derive(Default)]
pub struct RenameStage {
    pub rules: Vec<Box<dyn RenameRule>>,
    /// Lower-case extensions (no dot) that may be renamed; `"*"` = any
    /// type the scan accepted ("All files"). Protected names never are.
    pub allowed_exts: Vec<String>,
    /// (files renamed so far, per source folder counters)
    counters: Mutex<(u64, HashMap<PathBuf, u64>)>,
}

impl RenameStage {
    pub fn new(rules: Vec<Box<dyn RenameRule>>, allowed_exts: Vec<String>) -> Self {
        RenameStage { rules, allowed_exts, counters: Mutex::new((0, HashMap::new())) }
    }

    /// Compile the enabled rules of `specs`.
    pub fn from_specs(specs: &[RuleSpec], allowed_exts: Vec<String>) -> Result<Self, String> {
        Ok(Self::new(compile_rules(specs)?, allowed_exts))
    }
}

impl Stage for RenameStage {
    fn name(&self) -> &str {
        "rename"
    }
    fn process(&self, item: &mut PlanItem, ctx: &StageContext) {
        if self.rules.is_empty() {
            return;
        }
        let original = item.new_name.clone();
        let (stem, ext) = split_name(&original);
        let ext_key = ext.trim_start_matches('.').to_ascii_lowercase();
        let any = self.allowed_exts.iter().any(|e| e == "*");
        if ext.is_empty()
            || (!any && !self.allowed_exts.contains(&ext_key))
            || crate::filetypes::is_protected_name(&original)
        {
            item.warnings.push("File type not selected: name left unchanged".into());
            return;
        }
        let (index, folder_index) = {
            let mut c = self.counters.lock().unwrap_or_else(|e| e.into_inner());
            let i = c.0;
            c.0 += 1;
            let f = c.1.entry(item.current_dir.clone()).or_insert(0);
            let fi = *f;
            *f += 1;
            (i, fi)
        };
        let rctx = RuleContext {
            source: &item.source,
            current_dir: &item.current_dir,
            base_dir: &item.base_dir,
            date: item.date,
            date_config: &ctx.options.date,
            index,
            folder_index,
        };
        let mut parts = NameParts { stem: stem.to_string(), ext: ext.to_string(), warnings: Vec::new() };
        for r in &self.rules {
            r.apply(&mut parts, &rctx);
        }
        // The extension may only change to another image/video extension
        // (Extension rule) or change its letter case.
        if !parts.ext.eq_ignore_ascii_case(ext) {
            let new = parts.ext.trim_start_matches('.');
            // only image / video files may switch to another image / video
            // extension; every other type keeps its extension (case aside)
            if parts.ext.starts_with('.')
                && crate::scan::is_media_extension(new)
                && crate::scan::is_media_extension(&ext_key)
            {
                if !parts.warnings.iter().any(|w| w.starts_with("Extension")) {
                    parts.warnings.push(format!("Extension changes from {ext} to {}", parts.ext));
                }
            } else {
                parts.warnings.push("A rule tried to change the extension to another type; kept the original".into());
                parts.ext = ext.to_string();
            }
        }
        let (name, mut warns) = sanitize_file_name(&parts.stem, &parts.ext, stem);
        item.warnings.append(&mut parts.warnings);
        item.warnings.append(&mut warns);
        // Belt and braces: must be one plain path component.
        let comp: Vec<_> = Path::new(&name).components().collect();
        if comp.len() != 1 || !matches!(comp[0], std::path::Component::Normal(_)) {
            item.warnings.push("Rules produced an invalid name; kept the original".into());
            return;
        }
        item.new_name = name;
    }
}

/// Computes the destination folder from the template.
pub struct FolderStage;

impl Stage for FolderStage {
    fn name(&self) -> &str {
        "folder"
    }
    fn process(&self, item: &mut PlanItem, ctx: &StageContext) {
        if !ctx.options.sort_into_folders {
            item.dest_dir = item.current_dir.clone();
            if item.new_name == item.original_name() {
                item.status = Status::Unchanged;
            }
            return;
        }
        let Some(date) = item.date else {
            item.status = Status::NoDate;
            return;
        };
        // One or more sanitised levels (`{/}` = subfolder); every part is a
        // plain name, so the destination always stays below `base_dir`.
        let parts = format_folder_parts(&ctx.options.template, date.date);
        let mut dest = item.base_dir.clone();
        for p in &parts {
            debug_assert!(p != "." && p != ".." && !p.contains(['/', '\\']));
            dest.push(p);
        }
        item.dest_dir = dest;
        // Already in the right folder? (case-insensitive like Windows)
        let in_place = item.current_dir.strip_prefix(&item.base_dir).ok().is_some_and(|rel| {
            let cur: Vec<String> = rel.components().map(|c| c.as_os_str().to_string_lossy().to_lowercase()).collect();
            cur.len() == parts.len() && cur.iter().zip(&parts).all(|(a, b)| *a == b.to_lowercase())
        });
        if in_place {
            if item.new_name == item.original_name() {
                item.status = Status::AlreadySorted;
            } else {
                // in the right folder already: rename in place
                item.dest_dir = item.current_dir.clone();
            }
        }
        item.dest_folder_name = parts.join(std::path::MAIN_SEPARATOR_STR);
    }
}

pub fn default_stages() -> Vec<Box<dyn Stage>> {
    vec![Box::new(RenameStage::default()), Box::new(FolderStage)]
}

/// Rename rules (enabled ones, in order) followed by the folder stage.
/// `allowed_exts` is the scan extension list (see [`crate::scan::parse_extensions`]).
pub fn stages_with_rules(specs: &[RuleSpec], allowed_exts: &[String]) -> Result<Vec<Box<dyn Stage>>, String> {
    Ok(vec![Box::new(RenameStage::from_specs(specs, allowed_exts.to_vec())?), Box::new(FolderStage)])
}

#[derive(Debug, Clone, Default)]
pub struct Plan {
    pub root: PathBuf,
    pub items: Vec<PlanItem>,
}

#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct PlanCounts {
    pub total: usize,
    pub to_move: usize,
    pub already_sorted: usize,
    pub no_date: usize,
    pub errors: usize,
    pub collisions: usize,
    /// Files that get a new name (rules or collision suffix).
    pub renamed: usize,
    /// Files that only get renamed and stay in their folder.
    pub rename_only: usize,
    pub unchanged: usize,
    /// Files with at least one preview note.
    pub warnings: usize,
    pub new_folders: usize,
    /// Distinct destination folders (new or existing).
    pub dest_folders: usize,
    /// 3.1.6: exact-duplicate extras on the Organize tab.
    pub duplicates: usize,
    /// Total size of those extras (bytes they occupy).
    pub duplicate_bytes: u64,
}

impl Plan {
    pub fn counts(&self) -> PlanCounts {
        let mut c = PlanCounts { total: self.items.len(), ..Default::default() };
        let mut folders = HashSet::new();
        let mut all_folders = HashSet::new();
        for it in &self.items {
            if it.duplicate.is_some() {
                c.duplicates += 1;
                c.duplicate_bytes += it.duplicate.as_ref().map(|d| d.size).unwrap_or(0);
            }
            match it.status {
                Status::Move if it.include => {
                    c.to_move += 1;
                    if it.renamed_for_collision {
                        c.collisions += 1;
                    }
                    if it.is_renamed() {
                        c.renamed += 1;
                    }
                    if it.is_rename_only() {
                        c.rename_only += 1;
                    }
                    all_folders.insert(it.dest_dir.clone());
                    if !it.dest_dir.exists() {
                        folders.insert(it.dest_dir.clone());
                    }
                }
                Status::Move => {}
                Status::AlreadySorted => c.already_sorted += 1,
                Status::NoDate => c.no_date += 1,
                Status::Error(_) => c.errors += 1,
                Status::Unchanged => c.unchanged += 1,
                Status::Duplicate => {}
            }
            if !it.warnings.is_empty() {
                c.warnings += 1;
            }
        }
        c.new_folders = folders.len();
        c.dest_folders = all_folders.len();
        c
    }
}

/// Split "name.ext" into ("name", ".ext"). Dotfiles keep their name.
pub fn split_name(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 => (&name[..i], &name[i..]),
        _ => (name, ""),
    }
}

/// Preferred lowercase extension (no dot) for a JPEG or MPEG-1 alias.
///
/// `.jpeg` / `.jfif` / `.jpe` / `.jif` / `.jfi` / `.JPG` / `.JPEG` → `jpg`.
/// `.mpeg` / `.mpe` / `.MPG` → `mpg`. Other types, including `.mp4`,
/// `.m2ts`, `.ts` and `.m2v`, are left alone (`None`).
pub fn standard_extension(ext: &str) -> Option<&'static str> {
    match ext.trim_start_matches('.').to_ascii_lowercase().as_str() {
        "jpg" | "jpeg" | "jfif" | "jpe" | "jif" | "jfi" => Some("jpg"),
        "mpg" | "mpeg" | "mpe" => Some("mpg"),
        _ => None,
    }
}

/// If `name`'s extension should be standardized, the name with the
/// standard lowercase extension (`.jpg` or `.mpg`). `None` when the
/// name already has that exact extension, or is not an alias.
pub fn standardized_file_name(name: &str) -> Option<String> {
    let (stem, ext) = split_name(name);
    let pref = standard_extension(ext)?;
    let new_ext = format!(".{pref}");
    if ext == new_ext {
        return None;
    }
    Some(format!("{stem}{new_ext}"))
}

/// Apply [`standardized_file_name`] to a plan item and note the change.
/// Returns true when `new_name` changed.
pub fn apply_standard_extension(item: &mut PlanItem) -> bool {
    if item.is_dir {
        return false;
    }
    let Some(new) = standardized_file_name(&item.new_name) else {
        return false;
    };
    let (_, old_ext) = split_name(&item.new_name);
    let (_, new_ext) = split_name(&new);
    if !item.warnings.iter().any(|w| w.starts_with("Extension changes from")) {
        item.warnings.push(format!("Extension changes from {old_ext} to {new_ext}"));
    }
    item.new_name = new;
    true
}

pub(crate) fn key(p: &Path) -> String {
    // Windows file systems are case-insensitive.
    p.to_string_lossy().to_lowercase()
}

/// Find a free path in `dir` for `name`, appending " (1)", " (2)" ... before
/// the extension. A path is taken if it exists on disk or is in `reserved`.
pub fn unique_dest(dir: &Path, name: &str, reserved: &HashSet<String>) -> (PathBuf, bool) {
    unique_dest_for(dir, name, reserved, None)
}

/// Like [`unique_dest`], but a path that is `source` itself (e.g. a
/// case-only rename `a.JPG` -> `a.jpg` on a case-insensitive drive) does not
/// count as taken.
pub fn unique_dest_for(dir: &Path, name: &str, reserved: &HashSet<String>, source: Option<&Path>) -> (PathBuf, bool) {
    let taken =
        |p: &Path| reserved.contains(&key(p)) || (p.exists() && !source.map(|s| same_file(s, p)).unwrap_or(false));
    let first = dir.join(name);
    if !taken(&first) {
        return (first, false);
    }
    let (stem, ext) = split_name(name);
    for n in 1.. {
        let cand = dir.join(format!("{stem} ({n}){ext}"));
        if !taken(&cand) {
            return (cand, true);
        }
    }
    unreachable!()
}

/// Do `a` and `b` name the same existing file? (Unix: same inode; Windows:
/// same path ignoring case, as NTFS is case-insensitive.)
pub fn same_file(a: &Path, b: &Path) -> bool {
    if a == b {
        return a.exists();
    }
    #[cfg(unix)]
    {
        use std::os::unix::fs::MetadataExt;
        match (std::fs::metadata(a), std::fs::metadata(b)) {
            (Ok(x), Ok(y)) => x.dev() == y.dev() && x.ino() == y.ino(),
            _ => false,
        }
    }
    #[cfg(not(unix))]
    {
        key(a) == key(b) && a.exists()
    }
}

/// Build a plan for `files` (as returned by [`crate::scan::scan`]).
pub fn build_plan(
    root: &Path,
    files: &[PathBuf],
    options: &PlanOptions,
    stages: &[Box<dyn Stage>],
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(usize, usize),
) -> Plan {
    let ctx = StageContext { root, options };
    let mut sorted_cache: HashMap<PathBuf, usize> = HashMap::new();
    let mut reserved: HashSet<String> = HashSet::new();
    let mut items = Vec::with_capacity(files.len());

    for (i, f) in files.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if i % 64 == 0 {
            progress(i, files.len());
        }
        let mut item = PlanItem::new(f.clone());

        // If the file already sits in a "Month YYYY"-style folder below the
        // root, its siblings-folders live in the grandparent.
        // With a nested template ({/}) the sorted levels are e.g. "2024\March"
        // (or just "2024") and the base is that many levels up.
        if item.current_dir != root && item.current_dir.starts_with(root) {
            let levels = *sorted_cache.entry(item.current_dir.clone()).or_insert_with(|| {
                let rel: Vec<String> = item
                    .current_dir
                    .strip_prefix(root)
                    .map(|r| r.components().map(|c| c.as_os_str().to_string_lossy().into_owned()).collect())
                    .unwrap_or_default();
                sorted_levels(&options.template, &rel)
            });
            if levels > 0
                && let Some(base) = item.current_dir.ancestors().nth(levels)
            {
                item.base_dir = base.to_path_buf();
            }
        }

        match std::fs::metadata(f) {
            Ok(meta) => item.date = resolve_date(f, Some(&meta), &options.date),
            Err(e) => item.status = Status::Error(format!("Cannot read metadata: {e}")),
        }

        for st in stages {
            if item.status != Status::Move {
                break;
            }
            st.process(&mut item, &ctx);
        }

        // Preference (not a rule): still runs when there are no rename
        // rules and when month-folder sorting is off.
        if options.standardize_extensions
            && !matches!(item.status, Status::Error(_) | Status::NoDate)
            && apply_standard_extension(&mut item)
            && matches!(item.status, Status::Unchanged | Status::AlreadySorted)
        {
            item.status = Status::Move;
        }

        if item.status == Status::Move {
            let (dest, renamed) = unique_dest_for(&item.dest_dir, &item.new_name, &reserved, Some(&item.source));
            reserved.insert(key(&dest));
            if utf16_len(&dest.to_string_lossy()) > MAX_PATH_UTF16 {
                item.warnings.push(format!(
                    "Full path is longer than {} characters; some Windows programs cannot open it",
                    MAX_PATH_UTF16 + 1
                ));
            }
            item.dest_path = dest;
            item.renamed_for_collision = renamed;
        }
        items.push(item);
    }
    progress(files.len(), files.len());
    Plan { root: root.to_path_buf(), items }
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::fs;
    use std::time::{Duration, SystemTime};

    use crate::date_source::{DateMode, SourceKind};

    pub(crate) fn touch(p: &Path, unix: u64) {
        if let Some(d) = p.parent() {
            fs::create_dir_all(d).unwrap();
        }
        fs::write(p, p.to_string_lossy().as_bytes()).unwrap();
        let t = SystemTime::UNIX_EPOCH + Duration::from_secs(unix);
        fs::File::options().write(true).open(p).unwrap().set_modified(t).unwrap();
    }

    fn mod_opts() -> PlanOptions {
        PlanOptions {
            template: DEFAULT_TEMPLATE.into(),
            date: DateConfig { mode: DateMode::Only(SourceKind::Modified), ..Default::default() },
            ..Default::default()
        }
    }

    // 2024-03-15 12:00 UTC: March 2024 in every time zone.
    const MAR_2024: u64 = 1_710_504_000;
    // 2023-07-15 12:00 UTC
    const JUL_2023: u64 = 1_689_422_400;

    fn plan_for(root: &Path, opts: &PlanOptions) -> Plan {
        let files =
            crate::scan::scan(root, true, &crate::scan::parse_extensions(""), &AtomicBool::new(false), &mut |_, _| {})
                .files;
        build_plan(root, &files, opts, &default_stages(), &AtomicBool::new(false), &mut |_, _| {})
    }

    #[test]
    fn split_names() {
        assert_eq!(split_name("a.jpg"), ("a", ".jpg"));
        assert_eq!(split_name("a.b.jpg"), ("a.b", ".jpg"));
        assert_eq!(split_name(".hidden"), (".hidden", ""));
        assert_eq!(split_name("noext"), ("noext", ""));
    }

    #[test]
    fn collision_suffixes() {
        let d = tempfile::tempdir().unwrap();
        let mut reserved = HashSet::new();
        let (p0, r0) = unique_dest(d.path(), "a.jpg", &reserved);
        assert!(!r0);
        fs::write(&p0, b"x").unwrap();
        let (p1, r1) = unique_dest(d.path(), "a.jpg", &reserved);
        assert!(r1);
        assert_eq!(p1.file_name().unwrap(), "a (1).jpg");
        reserved.insert(key(&p1));
        let (p2, _) = unique_dest(d.path(), "a.jpg", &reserved);
        assert_eq!(p2.file_name().unwrap(), "a (2).jpg");
        // case-insensitive reservation
        reserved.insert(key(&d.path().join("B.JPG")));
        let (p3, r3) = unique_dest(d.path(), "b.jpg", &reserved);
        assert!(r3);
        assert_eq!(p3.file_name().unwrap(), "b (1).jpg");
    }

    #[test]
    fn plan_basic_and_per_parent_folders() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        touch(&r.join("a.jpg"), MAR_2024);
        touch(&r.join("sub/b.png"), JUL_2023);
        let plan = plan_for(r, &mod_opts());
        assert_eq!(plan.items.len(), 2);
        let a = plan.items.iter().find(|i| i.source.ends_with("a.jpg")).unwrap();
        assert_eq!(a.dest_path, r.join("March 2024").join("a.jpg"));
        let b = plan.items.iter().find(|i| i.source.ends_with("b.png")).unwrap();
        assert_eq!(b.dest_path, r.join("sub").join("July 2023").join("b.png"));
        assert_eq!(plan.counts().to_move, 2);
        assert_eq!(plan.counts().new_folders, 2);
    }

    #[test]
    fn skip_already_sorted_and_fix_misfiled() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        touch(&r.join("March 2024/ok.jpg"), MAR_2024);
        touch(&r.join("march 2024/ok2.jpg"), MAR_2024); // case-insensitive (may be same dir on case-insensitive fs)
        touch(&r.join("March 2024/wrong.jpg"), JUL_2023);
        let plan = plan_for(r, &mod_opts());
        let ok = plan.items.iter().find(|i| i.source.ends_with("ok.jpg")).unwrap();
        assert_eq!(ok.status, Status::AlreadySorted);
        let ok2 = plan.items.iter().find(|i| i.source.ends_with("ok2.jpg")).unwrap();
        assert_eq!(ok2.status, Status::AlreadySorted);
        let wrong = plan.items.iter().find(|i| i.source.ends_with("wrong.jpg")).unwrap();
        assert_eq!(wrong.status, Status::Move);
        // goes to a sibling folder, not nested inside "March 2024"
        assert_eq!(wrong.dest_path, r.join("July 2023").join("wrong.jpg"));
    }

    #[test]
    fn plan_collisions_with_existing_and_within_run() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        touch(&r.join("March 2024/x.jpg"), JUL_2023); // existing occupant, misfiled -> moves away
        touch(&r.join("x.jpg"), MAR_2024);
        touch(&r.join("July 2023/x.jpg"), JUL_2023); // already sorted, occupies the slot
        let plan = plan_for(r, &mod_opts());
        let top = plan.items.iter().find(|i| i.source == r.join("x.jpg")).unwrap();
        // March 2024/x.jpg exists on disk -> suffix
        assert_eq!(top.dest_path, r.join("March 2024").join("x (1).jpg"));
        let mis = plan.items.iter().find(|i| i.source == r.join("March 2024/x.jpg")).unwrap();
        assert_eq!(mis.dest_path, r.join("July 2023").join("x (1).jpg"));
        assert_eq!(plan.counts().collisions, 2);
    }

    #[test]
    fn no_date_is_skipped_with_skip_fallback() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        touch(&r.join("holiday.jpg"), MAR_2024);
        touch(&r.join("IMG_20200101_000000.jpg"), MAR_2024);
        let opts = PlanOptions {
            template: DEFAULT_TEMPLATE.into(),
            date: DateConfig {
                mode: DateMode::Only(SourceKind::Filename),
                fallback: crate::date_source::Fallback::Skip,
                ..Default::default()
            },
            ..Default::default()
        };
        let plan = plan_for(r, &opts);
        let h = plan.items.iter().find(|i| i.source.ends_with("holiday.jpg")).unwrap();
        assert_eq!(h.status, Status::NoDate);
        let i = plan.items.iter().find(|i| i.source.ends_with("IMG_20200101_000000.jpg")).unwrap();
        assert_eq!(i.dest_path, r.join("January 2020").join("IMG_20200101_000000.jpg"));
    }


    #[test]
    fn standard_extension_maps_jpeg_and_mpeg_aliases_only() {
        assert_eq!(standard_extension("jpeg"), Some("jpg"));
        assert_eq!(standard_extension(".JFIF"), Some("jpg"));
        assert_eq!(standard_extension("JPE"), Some("jpg"));
        assert_eq!(standard_extension("jif"), Some("jpg"));
        assert_eq!(standard_extension("jfi"), Some("jpg"));
        assert_eq!(standard_extension("JPG"), Some("jpg"));
        assert_eq!(standard_extension(".jpg"), Some("jpg"));
        assert_eq!(standard_extension("mpeg"), Some("mpg"));
        assert_eq!(standard_extension(".MPE"), Some("mpg"));
        assert_eq!(standard_extension("MPG"), Some("mpg"));
        assert_eq!(standard_extension("mpg"), Some("mpg"));
        for leave in ["mp4", "m2ts", "ts", "m2v", "png", "mov", "mkv", "heic", "txt"] {
            assert_eq!(standard_extension(leave), None, "{leave}");
        }
        assert_eq!(standardized_file_name("Holiday.JPEG"), Some("Holiday.jpg".into()));
        assert_eq!(standardized_file_name("clip.MPEG"), Some("clip.mpg".into()));
        assert_eq!(standardized_file_name("Photo.JPG"), Some("Photo.jpg".into()));
        assert_eq!(standardized_file_name("already.jpg"), None);
        assert_eq!(standardized_file_name("already.mpg"), None);
        assert_eq!(standardized_file_name("movie.mp4"), None);
    }

    fn rename_only() -> PlanOptions {
        PlanOptions { sort_into_folders: false, ..mod_opts() }
    }

    #[test]
    fn standardize_jpeg_aliases_and_uppercase_jpg_in_place() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        touch(&r.join("a.jpeg"), MAR_2024);
        touch(&r.join("b.JFIF"), MAR_2024);
        touch(&r.join("c.jpe"), MAR_2024);
        touch(&r.join("d.jif"), MAR_2024);
        touch(&r.join("e.jfi"), MAR_2024);
        touch(&r.join("Photo.JPG"), MAR_2024);
        touch(&r.join("keep.jpg"), MAR_2024);
        let plan = plan_for(r, &rename_only());
        let fin = |n: &str| {
            plan.items.iter().find(|i| i.source.ends_with(n)).unwrap()
        };
        for (src, dest) in [
            ("a.jpeg", "a.jpg"),
            ("b.JFIF", "b.jpg"),
            ("c.jpe", "c.jpg"),
            ("d.jif", "d.jpg"),
            ("e.jfi", "e.jpg"),
            ("Photo.JPG", "Photo.jpg"),
        ] {
            let it = fin(src);
            assert_eq!(it.status, Status::Move, "{src}");
            assert_eq!(it.final_name(), dest, "{src}");
            assert_eq!(it.dest_dir, r);
            assert!(it.warnings.iter().any(|w| w.contains("Extension changes from")), "{src}: {:?}", it.warnings);
        }
        let keep = fin("keep.jpg");
        assert_eq!(keep.status, Status::Unchanged);
        assert_eq!(keep.final_name(), "keep.jpg");
    }

    #[test]
    fn standardize_mpeg_aliases_not_other_video() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        touch(&r.join("show.mpeg"), MAR_2024);
        touch(&r.join("clip.MPE"), MAR_2024);
        touch(&r.join("old.MPG"), MAR_2024);
        touch(&r.join("ok.mpg"), MAR_2024);
        touch(&r.join("movie.mp4"), MAR_2024);
        touch(&r.join("tape.m2ts"), MAR_2024);
        let plan = plan_for(r, &rename_only());
        let fin = |n: &str| plan.items.iter().find(|i| i.source.ends_with(n)).unwrap();
        assert_eq!(fin("show.mpeg").final_name(), "show.mpg");
        assert_eq!(fin("clip.MPE").final_name(), "clip.mpg");
        assert_eq!(fin("old.MPG").final_name(), "old.mpg");
        assert_eq!(fin("ok.mpg").status, Status::Unchanged);
        assert_eq!(fin("movie.mp4").status, Status::Unchanged);
        assert_eq!(fin("tape.m2ts").status, Status::Unchanged);
        let off = PlanOptions { standardize_extensions: false, sort_into_folders: false, ..mod_opts() };
        let plan_off = plan_for(r, &off);
        let off_n = |n: &str| plan_off.items.iter().find(|i| i.source.ends_with(n)).unwrap();
        assert_eq!(off_n("show.mpeg").status, Status::Unchanged);
        assert_eq!(off_n("old.MPG").status, Status::Unchanged);
        assert_eq!(off_n("clip.MPE").final_name(), "clip.MPE");
    }

    #[test]
    fn standardize_collision_uses_suffix_and_undo_restores_original_extension() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        // same bytes length not required; contents distinguish them
        touch(&r.join("a.jpg"), MAR_2024);
        fs::write(r.join("a.jpeg"), b"the jpeg alias").unwrap();
        let t = std::time::SystemTime::UNIX_EPOCH + std::time::Duration::from_secs(MAR_2024);
        fs::File::options().write(true).open(r.join("a.jpeg")).unwrap().set_modified(t).unwrap();
        let plan = plan_for(r, &rename_only());
        let jpeg = plan.items.iter().find(|i| i.source.ends_with("a.jpeg")).unwrap();
        assert_eq!(jpeg.final_name(), "a (1).jpg", "existing a.jpg is not overwritten");
        assert!(jpeg.renamed_for_collision);
        let jpg = plan.items.iter().find(|i| i.source.ends_with("a.jpg")).unwrap();
        assert_eq!(jpg.status, Status::Unchanged);

        let rep = crate::ops::execute(&plan, &AtomicBool::new(false), &mut |_, _, _| {});
        assert!(rep.errors.is_empty(), "{:?}", rep.errors);
        assert_eq!(fs::read(r.join("a.jpg")).unwrap(), r.join("a.jpg").to_string_lossy().as_bytes());
        assert_eq!(fs::read_to_string(r.join("a (1).jpg")).unwrap(), "the jpeg alias");
        assert!(!r.join("a.jpeg").exists());
        let u = crate::ops::undo(rep.undo_log.as_ref().unwrap(), &mut |_, _| {});
        assert!(u.errors.is_empty(), "{:?}", u.errors);
        assert!(r.join("a.jpeg").exists(), "undo restores the original extension");
        assert_eq!(fs::read_to_string(r.join("a.jpeg")).unwrap(), "the jpeg alias");
        assert_eq!(fs::read(r.join("a.jpg")).unwrap(), r.join("a.jpg").to_string_lossy().as_bytes());
        assert!(!r.join("a (1).jpg").exists());
    }
}


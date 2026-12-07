//! Quick rename: in-place names for a mixed folder of photos, videos and
//! (optionally) audio, using a free-form prefix and the same token syntax as
//! Game Screenshots templates (`{YYYY}`, `{MM}`, `{n:3}`, plus `{name}`,
//! `{type}` and `{ext}`).
//!
//! This module is used by the Quick rename tab only. The Organize tab's
//! rules, type picker and date-folder options are not involved.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use chrono::{Datelike, NaiveDate, NaiveDateTime, NaiveTime, Timelike};

use crate::date_source::{DateConfig, Fallback, ResolvedDate, resolve_date};
use crate::filetypes::{AUDIO_EXTS, Filter, IMAGE_EXTS, VIDEO_EXTS};
use crate::game_template::{Token, format_seq};
use crate::plan::{self, Plan, PlanItem, Status, unique_dest_for};
use crate::rename::{MAX_PATH_UTF16, sanitize_file_name, utf16_len};

/// Default filename template (the original extension is appended when `{ext}`
/// is not in the template). With prefix `My Crap From_` and a 30 July 2025
/// date this produces `My Crap From_20250730 001.jpg`.
pub const DEFAULT_TEMPLATE: &str = "{YYYY}{MM}{DD} {n:3}";

/// Characters that cannot appear in a Windows file name, listed in the UI
/// and the user guide next to the prefix box.
pub const ILLEGAL_CHARS_HELP: &str =
    r#"The prefix cannot contain \ / : * ? " < > | or control characters; those are replaced with _."#;

/// Token legend shown under the template field.
pub const TOKEN_LEGEND: &str = "{YYYY} 2025  {MM} 07  {DD} 30  {HH}:{mm}:{ss}  {n} / {n:3}  {name}  {type}  {ext}  \
· {type} is photo / video / audio / document / folder / file  · the original extension is kept if {ext} is omitted  · {mm} is minutes, {MM} is month";

/// How `{n}` is counted in a folder.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum CounterMode {
    /// One rising sequence for the folder, files sorted by date then name.
    Folder,
    /// Restart at 1 for each calendar day in that folder.
    PerDay,
}

impl CounterMode {
    pub fn key(self) -> &'static str {
        match self {
            CounterMode::Folder => "folder",
            CounterMode::PerDay => "day",
        }
    }
    pub fn from_key(s: &str) -> Option<Self> {
        match s.trim().to_ascii_lowercase().as_str() {
            "folder" | "all" | "sequence" => Some(CounterMode::Folder),
            "day" | "perday" | "per-day" | "per_day" => Some(CounterMode::PerDay),
            _ => None,
        }
    }
    pub fn label(self) -> &'static str {
        match self {
            CounterMode::Folder => "One sequence for the folder",
            CounterMode::PerDay => "Restart numbering each day",
        }
    }
}

/// Settings for the Quick rename tab (`[QuickRename]` in the INI).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct QuickSettings {
    /// Folder to rename in place.
    pub source: String,
    pub include_subfolders: bool,
    /// Free-form text prepended to the rendered template.
    pub prefix: String,
    pub template: String,
    pub counter: CounterMode,
    pub images: bool,
    pub videos: bool,
    pub audio: bool,
    /// All non-protected files with an extension. Folders are not included;
    /// tick Folders for that.
    pub everything: bool,
    /// Rename subfolders themselves (direct children; also deeper ones when
    /// Include subfolders is on).
    pub folders: bool,
    pub documents: bool,
    pub custom: bool,
    /// Extensions for the Custom type (Quick rename only; not the Organize list).
    pub custom_extensions: String,
    /// Used when Auto finds no date.
    pub fallback: Fallback,
    pub recent: Vec<String>,
    /// 3.1.9: find exact duplicate photos and videos among the files being
    /// renamed (off by default). Independent of the Organize-tab checkbox.
    pub check_for_duplicates: bool,
}

impl Default for QuickSettings {
    fn default() -> Self {
        QuickSettings {
            source: String::new(),
            include_subfolders: false,
            prefix: String::new(),
            template: DEFAULT_TEMPLATE.to_string(),
            counter: CounterMode::Folder,
            images: true,
            videos: true,
            audio: false,
            everything: false,
            folders: false,
            documents: false,
            custom: false,
            custom_extensions: String::new(),
            fallback: Fallback::Modified,
            recent: Vec::new(),
            check_for_duplicates: false,
        }
    }
}

impl QuickSettings {
    pub fn source_trimmed(&self) -> &str {
        self.source.trim().trim_matches('"').trim_end_matches(['\\', '/'])
    }

    /// Date settings used by this tab: Auto (filename, EXIF, modified,
    /// created) plus this tab's fallback. `order` is only how ambiguous
    /// filename dates are read.
    pub fn date_config(&self, order: crate::filename_date::DateOrder) -> DateConfig {
        DateConfig {
            mode: crate::date_source::DateMode::Auto,
            auto_order: crate::date_source::SourceKind::ALL.to_vec(),
            fallback: self.fallback,
            order,
        }
    }
}

/// Document types offered on the Quick rename tab (narrower than Organize's
/// Documents group). The Organize tab's list is unchanged.
pub const QUICK_DOCUMENT_EXTS: &[&str] = &["rtf", "doc", "docx", "txt", "pdf", "odt", "md"];

/// File names always skipped on this tab, in addition to the global protected
/// list (programs, `desktop.ini`, `Thumbs.db`, undo logs, Organimizer.ini, …).
const EXTRA_SKIP_NAMES: &[&str] = &["steam-games.json"];

impl QuickSettings {
    /// Any file-type box that can produce file rows (Folders is separate).
    pub fn selects_files(&self) -> bool {
        self.everything
            || self.images
            || self.videos
            || self.audio
            || self.documents
            || (self.custom && !self.custom_exts().is_empty())
    }

    pub fn selects_anything(&self) -> bool {
        self.selects_files() || self.folders
    }

    /// True when a type other than Images / Video / Audio is on, so the UI
    /// can show a visible note.
    pub fn includes_non_media(&self) -> bool {
        self.everything || self.folders || self.documents || self.custom
    }

    pub fn custom_exts(&self) -> Vec<String> {
        crate::filetypes::parse_custom(&self.custom_extensions).0
    }
}

/// Extension filter for the selected file types. `Filter::All` when Everything
/// is ticked. Empty when no file type is ticked (the scan then finds no files).
/// Protected names never pass.
pub fn file_filter(s: &QuickSettings) -> Filter {
    if s.everything {
        return Filter::All;
    }
    let mut exts = Vec::new();
    if s.images {
        exts.extend(IMAGE_EXTS.iter().map(|e| (*e).to_string()));
    }
    if s.videos {
        exts.extend(VIDEO_EXTS.iter().map(|e| (*e).to_string()));
    }
    if s.audio {
        exts.extend(AUDIO_EXTS.iter().map(|e| (*e).to_string()));
    }
    if s.documents {
        exts.extend(QUICK_DOCUMENT_EXTS.iter().map(|e| (*e).to_string()));
    }
    if s.custom {
        exts.extend(s.custom_exts());
    }
    exts.sort();
    exts.dedup();
    Filter::Exts(exts)
}

/// Images / Videos / Audio only (kept for the default media-only case).
pub fn media_filter(images: bool, videos: bool, audio: bool) -> Filter {
    file_filter(&QuickSettings {
        images,
        videos,
        audio,
        everything: false,
        folders: false,
        documents: false,
        custom: false,
        ..QuickSettings::default()
    })
}

/// `{type}` value: `photo`, `video`, `audio`, `document`, or `file`.
pub fn file_kind(ext: &str) -> &'static str {
    let e = ext.trim_start_matches('.').to_ascii_lowercase();
    if IMAGE_EXTS.iter().any(|x| *x == e) {
        "photo"
    } else if VIDEO_EXTS.iter().any(|x| *x == e) {
        "video"
    } else if AUDIO_EXTS.iter().any(|x| *x == e) {
        "audio"
    } else if QUICK_DOCUMENT_EXTS.iter().any(|x| *x == e) {
        "document"
    } else {
        "file"
    }
}

/// `photo` / `video` / `audio` from the extension; `None` for anything else.
pub fn media_kind(ext: &str) -> Option<&'static str> {
    match file_kind(ext) {
        k @ ("photo" | "video" | "audio") => Some(k),
        _ => None,
    }
}

/// Exact names this tab never touches (on top of [`crate::filetypes::is_protected_name`]).
pub fn is_skipped_name(name: &str) -> bool {
    if crate::filetypes::is_protected_name(name) {
        return true;
    }
    let lower = name.trim_end_matches([' ', '.']).to_ascii_lowercase();
    EXTRA_SKIP_NAMES.contains(&lower.as_str())
}

/// The packaged user-guide folder next to Organimizer.exe / Organimizer.ini.
pub fn is_app_docs_folder(path: &Path) -> bool {
    let Some(name) = path.file_name() else { return false };
    if !name.to_string_lossy().eq_ignore_ascii_case("docs") {
        return false;
    }
    let Some(parent) = path.parent() else { return false };
    parent.join("Organimizer.exe").is_file() || parent.join("Organimizer.ini").is_file()
}

/// Subfolders of `root` that may be renamed. Never includes `root` itself,
/// hidden/system folders, protected directory names, the app's `docs` folder,
/// or blacklisted paths. When `recursive` is false, only direct children.
pub fn collect_folders(
    root: &Path,
    recursive: bool,
    blacklist: &crate::blacklist::Blacklist,
    cancel: &AtomicBool,
) -> Vec<PathBuf> {
    use std::sync::atomic::Ordering;
    let mut out = Vec::new();
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let rd = match std::fs::read_dir(&dir) {
            Ok(rd) => rd,
            Err(_) => continue,
        };
        let mut children = Vec::new();
        for entry in rd {
            let Ok(entry) = entry else { continue };
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_symlink() || !ft.is_dir() {
                continue;
            }
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let hidden = entry.metadata().map(|m| crate::filetypes::is_hidden_or_system(&path, &m)).unwrap_or(true);
            if crate::filetypes::is_protected_dir_name(&name) || hidden || blacklist.is_blocked(&path) {
                continue;
            }
            if is_app_docs_folder(&path) {
                continue;
            }
            out.push(path.clone());
            if recursive {
                children.push(path);
            }
        }
        children.sort();
        stack.extend(children.into_iter().rev());
    }
    out.sort();
    out
}

/// Replace Windows-illegal characters in the prefix with `_`.
pub fn sanitize_prefix(s: &str) -> (String, bool) {
    let clean: String = s.chars().map(|c| if crate::rename::is_illegal_char(c) { '_' } else { c }).collect();
    let changed = clean != s;
    (clean, changed)
}

/// Empty or whitespace-only templates fall back to [`DEFAULT_TEMPLATE`].
pub fn effective_template(template: &str) -> &str {
    let t = template.trim();
    if t.is_empty() { DEFAULT_TEMPLATE } else { t }
}

#[derive(Clone, Debug)]
enum QrToken {
    Shared(Token),
    Name,
    Kind,
    Ext,
}

fn parse_token(name: &str) -> Option<QrToken> {
    match name {
        "name" => Some(QrToken::Name),
        "type" => Some(QrToken::Kind),
        "ext" => Some(QrToken::Ext),
        // Game / folder tokens are not used on this tab; leave them as text.
        "game" | "appid" | "/" => None,
        other => Token::parse(other).map(QrToken::Shared),
    }
}

/// Split a Quick rename template into literals and tokens. Unknown `{...}`
/// is kept as a literal, same as Game Screenshots.
fn tokenize_quick(template: &str) -> (Vec<QrPiece>, Vec<String>) {
    let mut pieces = Vec::new();
    let mut unknown = Vec::new();
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        if start > 0 {
            pieces.push(QrPiece::Lit(rest[..start].to_string()));
        }
        let after = &rest[start..];
        match after.find('}') {
            Some(end) => {
                let name = &after[1..end];
                if let Some(tok) = parse_token(name) {
                    pieces.push(QrPiece::Tok(tok));
                } else {
                    unknown.push(name.to_string());
                    pieces.push(QrPiece::Lit(after[..=end].to_string()));
                }
                rest = &after[end + 1..];
            }
            None => {
                unknown.push(String::new());
                pieces.push(QrPiece::Lit(after.to_string()));
                rest = "";
            }
        }
    }
    if !rest.is_empty() {
        pieces.push(QrPiece::Lit(rest.to_string()));
    }
    (pieces, unknown)
}

#[derive(Clone, Debug)]
enum QrPiece {
    Lit(String),
    Tok(QrToken),
}

fn has_ext_token(pieces: &[QrPiece]) -> bool {
    pieces.iter().any(|p| matches!(p, QrPiece::Tok(QrToken::Ext)))
}

/// Warnings about the typed template (unknown tokens, unclosed `{`, …).
pub fn check_template(template: &str) -> Vec<String> {
    let mut out = Vec::new();
    let trimmed = template.trim();
    if trimmed.is_empty() {
        out.push(format!("Empty — the default {DEFAULT_TEMPLATE} is used."));
        return out;
    }
    let (pieces, unknown) = tokenize_quick(trimmed);
    for u in &unknown {
        if u.is_empty() {
            out.push("“{” without a closing “}” is kept as text.".into());
        } else {
            out.push(format!("{{{u}}} is not a token and is kept as text."));
        }
    }
    let n_count = pieces.iter().filter(|p| matches!(p, QrPiece::Tok(QrToken::Shared(tok)) if tok_is_n(tok))).count();
    if n_count > 1 {
        out.push("More than one {n} token — only one counter is supported.".into());
    }
    out
}

fn tok_is_n(tok: &Token) -> bool {
    matches!(tok, Token::N { .. })
}

/// Values substituted into a Quick rename template.
pub struct RenderCtx<'a> {
    pub taken: NaiveDateTime,
    pub n: u32,
    /// Original file name without the extension.
    pub name: &'a str,
    /// `photo`, `video` or `audio`.
    pub kind: &'a str,
    /// Original extension, no dot (letter case preserved).
    pub ext: &'a str,
}

fn expand_shared(tok: &Token, ctx: &RenderCtx<'_>) -> String {
    let d = ctx.taken;
    match tok {
        Token::Year4 => format!("{:04}", d.year()),
        Token::Year2 => format!("{:02}", d.year().rem_euclid(100)),
        Token::MonthName => month_name(d).to_string(),
        Token::MonthShort => month_name(d)[..3].to_string(),
        Token::Month2 => format!("{:02}", d.month()),
        Token::Month1 => d.month().to_string(),
        Token::Day2 => format!("{:02}", d.day()),
        Token::Hour => format!("{:02}", d.hour()),
        Token::Minute => format!("{:02}", d.minute()),
        Token::Second => format!("{:02}", d.second()),
        Token::N { pad } => format_seq(ctx.n, *pad),
        Token::Game | Token::AppId | Token::Sep => String::new(),
    }
}

fn month_name(taken: NaiveDateTime) -> &'static str {
    const MONTHS: [&str; 12] = [
        "January",
        "February",
        "March",
        "April",
        "May",
        "June",
        "July",
        "August",
        "September",
        "October",
        "November",
        "December",
    ];
    MONTHS[(taken.month().saturating_sub(1) as usize).min(11)]
}

fn expand_pieces(pieces: &[QrPiece], ctx: &RenderCtx<'_>) -> String {
    let mut out = String::new();
    for p in pieces {
        match p {
            QrPiece::Lit(s) => out.push_str(s),
            QrPiece::Tok(QrToken::Shared(t)) => out.push_str(&expand_shared(t, ctx)),
            QrPiece::Tok(QrToken::Name) => out.push_str(ctx.name),
            QrPiece::Tok(QrToken::Kind) => out.push_str(ctx.kind),
            QrPiece::Tok(QrToken::Ext) => out.push_str(ctx.ext),
        }
    }
    out
}

/// Render the final file name (prefix + template + extension as needed).
///
/// If the template contains `{ext}`, the rendered text is treated as the
/// whole file name. Otherwise the original extension is appended.
pub fn render_filename(prefix: &str, template: &str, ctx: &RenderCtx<'_>) -> (String, Vec<String>) {
    let (prefix_clean, prefix_changed) = sanitize_prefix(prefix);
    let tmpl = effective_template(template);
    let (pieces, _) = tokenize_quick(tmpl);
    let body = expand_pieces(&pieces, ctx);
    let mut warnings = Vec::new();
    if prefix_changed {
        warnings.push("Characters not allowed on Windows were replaced with _".into());
    }
    let fallback = if ctx.name.is_empty() { "file" } else { ctx.name };
    let (name, mut name_warns) = if has_ext_token(&pieces) {
        // The template already produced a full name (possibly without a dot
        // if the user omitted it). Keep a leading-dot extension only when the
        // result has no extension of its own.
        let (stem, ext) = split_rendered(&body, ctx.ext);
        sanitize_file_name(&format!("{prefix_clean}{stem}"), &ext, fallback)
    } else {
        let ext = if ctx.ext.is_empty() { String::new() } else { format!(".{}", ctx.ext) };
        sanitize_file_name(&format!("{prefix_clean}{body}"), &ext, fallback)
    };
    warnings.append(&mut name_warns);
    warnings.dedup();
    (name, warnings)
}

/// If `body` already ends with `.ext` (any case), split there; otherwise use
/// the original extension.
fn split_rendered(body: &str, orig_ext: &str) -> (String, String) {
    let want = format!(".{orig_ext}");
    if !orig_ext.is_empty() && body.len() >= want.len() && body[body.len() - want.len()..].eq_ignore_ascii_case(&want) {
        let stem = body[..body.len() - want.len()].to_string();
        return (stem, body[body.len() - want.len()..].to_string());
    }
    if let Some((stem, ext)) = body.rsplit_once('.')
        && !ext.is_empty()
        && !ext.contains(['/', '\\'])
    {
        return (stem.to_string(), format!(".{ext}"));
    }
    let ext = if orig_ext.is_empty() { String::new() } else { format!(".{orig_ext}") };
    (body.to_string(), ext)
}

/// A live example for the template field (30 July 2025, `image.jpg`, n = 1).
pub fn example_name(prefix: &str, template: &str) -> String {
    let taken = NaiveDate::from_ymd_opt(2025, 7, 30).unwrap().and_hms_opt(15, 30, 45).unwrap();
    let ctx = RenderCtx { taken, n: 1, name: "image", kind: "photo", ext: "jpg" };
    render_filename(prefix, template, &ctx).0
}

fn taken_of(date: &ResolvedDate) -> NaiveDateTime {
    date.datetime.unwrap_or_else(|| date.date.and_time(NaiveTime::MIN))
}

fn orig_stem_ext(path: &Path) -> (String, String) {
    let name = path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    match name.rfind('.') {
        Some(i) if i > 0 && i + 1 < name.len() => (name[..i].to_string(), name[i + 1..].to_string()),
        _ => (name, String::new()),
    }
}

/// Build an in-place rename plan. Files not accepted by the type filter are
/// skipped. When `dirs` is not empty, those folders are renamed in place too
/// (`{type}` = `folder`, `{ext}` empty; date from the folder's modified time).
///
/// Counters are per containing folder (or per folder+day), items sorted by
/// date then original name. File items are listed first; folder items follow,
/// deepest first, so Apply can rename files before their parent folders and
/// Undo (which walks the log in reverse) restores folders first.
/// Collisions within the run and on disk get a ` (n)` suffix; existing
/// files and folders are never overwritten.
pub fn build_plan(
    root: &Path,
    files: &[PathBuf],
    dirs: &[PathBuf],
    settings: &QuickSettings,
    date: &DateConfig,
    standardize_extensions: bool,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(usize, usize),
) -> Plan {
    build_plan_ordered(root, files, dirs, settings, date, standardize_extensions, false, cancel, progress)
}

/// Like [`build_plan`], but `{n}` follows the order of `files` (the dropped
/// files list) instead of date-then-name. Counters are still per containing
/// folder, or per folder and calendar day when the counter is Per day.
/// The preview keeps the list order. Files are renamed in place in their
/// own folders. Folder items are not used in this mode.
pub fn build_plan_for_list(
    files_in_order: &[PathBuf],
    settings: &QuickSettings,
    date: &DateConfig,
    standardize_extensions: bool,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(usize, usize),
) -> Plan {
    let root = files_in_order
        .iter()
        .find_map(|f| f.parent().filter(|p| p.is_dir()).map(Path::to_path_buf))
        .unwrap_or_default();
    let mut plan = build_plan_ordered(
        &root,
        files_in_order,
        &[],
        settings,
        date,
        standardize_extensions,
        true,
        cancel,
        progress,
    );
    // Move-to-_Duplicates lands beside the file, in that file's own folder.
    for it in &mut plan.items {
        it.base_dir = it.current_dir.clone();
    }
    plan
}

fn build_plan_ordered(
    root: &Path,
    files: &[PathBuf],
    dirs: &[PathBuf],
    settings: &QuickSettings,
    date: &DateConfig,
    standardize_extensions: bool,
    list_order: bool,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(usize, usize),
) -> Plan {
    let filter = file_filter(settings);
    let folder_date = DateConfig {
        mode: crate::date_source::DateMode::Only(crate::date_source::SourceKind::Modified),
        auto_order: crate::date_source::SourceKind::ALL.to_vec(),
        fallback: date.fallback,
        order: date.order,
    };
    struct Row {
        path: PathBuf,
        date: Option<ResolvedDate>,
        err: Option<String>,
        is_dir: bool,
    }
    let mut rows = Vec::new();
    let total = files.len() + dirs.len();
    for (i, f) in files.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if i % 64 == 0 {
            progress(i, total);
        }
        let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if is_skipped_name(&name) {
            continue;
        }
        if list_order {
            if !is_photo_or_video_name(&name) {
                continue;
            }
        } else if !filter.accepts(&name) {
            continue;
        }
        match std::fs::metadata(f) {
            Ok(meta) => {
                if crate::filetypes::is_hidden_or_system(f, &meta) {
                    continue;
                }
                rows.push(Row { path: f.clone(), date: resolve_date(f, Some(&meta), date), err: None, is_dir: false });
            }
            Err(e) => {
                let msg = if list_order {
                    format!("Missing or moved (skipped): {e}")
                } else {
                    format!("Cannot read metadata: {e}")
                };
                rows.push(Row { path: f.clone(), date: None, err: Some(msg), is_dir: false })
            }
        }
    }
    if settings.folders {
        for (i, d) in dirs.iter().enumerate() {
            if cancel.load(Ordering::Relaxed) {
                break;
            }
            if i % 64 == 0 {
                progress(files.len() + i, total);
            }
            let name = d.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            if name.is_empty() || d == root || crate::filetypes::is_protected_dir_name(&name) || is_app_docs_folder(d)
            {
                continue;
            }
            match std::fs::metadata(d) {
                Ok(meta) => {
                    if !meta.is_dir() || crate::filetypes::is_hidden_or_system(d, &meta) {
                        continue;
                    }
                    rows.push(Row {
                        path: d.clone(),
                        date: resolve_date(d, Some(&meta), &folder_date),
                        err: None,
                        is_dir: true,
                    });
                }
                Err(e) => rows.push(Row {
                    path: d.clone(),
                    date: None,
                    err: Some(format!("Cannot read metadata: {e}")),
                    is_dir: true,
                }),
            }
        }
    }

    // Sort dated items by (date, time, name); undated / errors stay after,
    // in name order, and get no counter.
    let mut dated: Vec<(usize, NaiveDate, NaiveDateTime, String)> = Vec::new();
    for (i, r) in rows.iter().enumerate() {
        if let Some(d) = r.date {
            let name = r.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            dated.push((i, d.date, taken_of(&d), name.to_ascii_lowercase()));
        }
    }
    if !list_order {
        dated.sort_by(|a, b| a.1.cmp(&b.1).then(a.2.cmp(&b.2)).then(a.3.cmp(&b.3)).then(a.0.cmp(&b.0)));
    }

    // Counter per parent folder, or per parent folder+day. Files and sibling
    // folders share the same sequence.
    let mut seq: HashMap<(PathBuf, Option<NaiveDate>), u32> = HashMap::new();
    let mut numbers: HashMap<usize, u32> = HashMap::new();
    for (i, date, _, _) in &dated {
        let parent = rows[*i].path.parent().map(Path::to_path_buf).unwrap_or_default();
        let key = match settings.counter {
            CounterMode::Folder => (parent, None),
            CounterMode::PerDay => (parent, Some(*date)),
        };
        let n = seq.entry(key).or_insert(0);
        *n += 1;
        numbers.insert(*i, *n);
    }

    let mut reserved: HashSet<String> = HashSet::new();
    let mut items = Vec::with_capacity(rows.len());
    for (i, r) in rows.into_iter().enumerate() {
        let is_dir = r.is_dir;
        let mut item = PlanItem::new(r.path);
        item.is_dir = is_dir;
        item.dest_dir = item.current_dir.clone();
        item.dest_folder_name = String::new();
        if let Some(msg) = r.err {
            item.status = Status::Error(msg);
            item.dest_path = item.source.clone();
            items.push(item);
            continue;
        }
        let Some(date) = r.date else {
            item.status = Status::NoDate;
            item.dest_path = item.source.clone();
            items.push(item);
            continue;
        };
        item.date = Some(date);
        if date.via_fallback {
            item.warnings.push(format!("Date from {} (fallback)", date.source.label()));
        }
        let n = *numbers.get(&i).unwrap_or(&1);
        let (stem, ext, kind) = if is_dir {
            (item.original_name(), String::new(), "folder")
        } else {
            let (stem, ext) = orig_stem_ext(&item.source);
            let kind = file_kind(&ext);
            (stem, ext, kind)
        };
        let ctx = RenderCtx { taken: taken_of(&date), n, name: &stem, kind, ext: &ext };
        let (new_name, mut warns) = render_filename(&settings.prefix, &settings.template, &ctx);
        item.warnings.append(&mut warns);
        item.new_name = new_name;
        if standardize_extensions && !item.is_dir {
            crate::plan::apply_standard_extension(&mut item);
        }
        let (dest, renamed) = unique_dest_for(&item.dest_dir, &item.new_name, &reserved, Some(&item.source));
        reserved.insert(plan::key(&dest));
        if utf16_len(&dest.to_string_lossy()) > MAX_PATH_UTF16 {
            item.warnings.push(format!(
                "Full path is longer than {} characters; some Windows programs cannot open it",
                MAX_PATH_UTF16 + 1
            ));
        }
        item.dest_path = dest;
        item.renamed_for_collision = renamed;
        if item.dest_path == item.source
            || plan::same_file(&item.source, &item.dest_path)
                && item.dest_path.file_name().map(|n| n.to_string_lossy().into_owned()).as_deref()
                    == Some(item.original_name().as_str())
        {
            if !item.renamed_for_collision && item.final_name() == item.original_name() {
                item.status = Status::Unchanged;
            } else {
                item.status = Status::Move;
            }
        } else if item.final_name() == item.original_name() {
            item.status = Status::Unchanged;
        } else {
            item.status = Status::Move;
        }
        items.push(item);
    }
    // Files first (stable), then folders deepest-first, so Apply renames
    // files before their parent folders and Undo (log reversed) does folders first.
    let mut files_out: Vec<PlanItem> = Vec::new();
    let mut dirs_out: Vec<PlanItem> = Vec::new();
    for it in items {
        if it.is_dir {
            dirs_out.push(it);
        } else {
            files_out.push(it);
        }
    }
    dirs_out.sort_by(|a, b| {
        b.source
            .components()
            .count()
            .cmp(&a.source.components().count())
            .then_with(|| a.source.as_os_str().cmp(b.source.as_os_str()))
    });
    files_out.extend(dirs_out);
    progress(total, total);
    Plan { root: root.to_path_buf(), items: files_out }
}


/// True when the file name is an image or a video (Quick rename's photo/video types).
pub fn is_photo_or_video_name(name: &str) -> bool {
    let ext = name.rsplit('.').next().unwrap_or("");
    if ext == name {
        return false;
    }
    matches!(file_kind(ext), "photo" | "video")
}

fn path_key(p: &Path) -> String {
    p.to_string_lossy().replace('/', "\\").to_lowercase()
}

/// How the dropped-files list is ordered. Manual means the user moved rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ListOrder {
    Dropped,
    Name,
    Date,
    Manual,
}

/// Result of adding dropped or picked paths to the list.
#[derive(Debug, Clone, Default, PartialEq, Eq)]
pub struct AddListSummary {
    pub added: usize,
    pub skipped_not_media: usize,
    pub duplicates_ignored: usize,
}

impl AddListSummary {
    pub fn note(&self) -> Option<String> {
        let mut parts = Vec::new();
        if self.skipped_not_media > 0 {
            parts.push(format!("{} skipped (not photo/video)", self.skipped_not_media));
        }
        if self.duplicates_ignored > 0 {
            parts.push(format!(
                "{} duplicate{} ignored",
                self.duplicates_ignored,
                if self.duplicates_ignored == 1 { "" } else { "s" }
            ));
        }
        if parts.is_empty() { None } else { Some(parts.join(", ")) }
    }
}

/// Explicit files for Quick rename "Dropped files" mode. Session-only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct DroppedFileList {
    /// Current display / numbering order.
    pub files: Vec<PathBuf>,
    /// Order files were added, used by "As dropped".
    pub added_order: Vec<PathBuf>,
    pub order: ListOrder,
    pub skipped_not_media: usize,
    pub duplicates_ignored: usize,
}

impl Default for DroppedFileList {
    fn default() -> Self {
        DroppedFileList {
            files: Vec::new(),
            added_order: Vec::new(),
            order: ListOrder::Dropped,
            skipped_not_media: 0,
            duplicates_ignored: 0,
        }
    }
}

impl DroppedFileList {
    fn contains(&self, p: &Path) -> bool {
        let k = path_key(p);
        self.files.iter().any(|f| path_key(f) == k)
    }

    /// Add files and, for folders, their image and video files.
    /// `include_subfolders` applies only when a dropped path is a folder.
    pub fn add_paths(
        &mut self,
        paths: &[PathBuf],
        include_subfolders: bool,
        blacklist: &crate::blacklist::Blacklist,
    ) -> AddListSummary {
        let mut sum = AddListSummary::default();
        let filter = photo_video_filter();
        let cancel = AtomicBool::new(false);
        for p in paths {
            if p.is_dir() {
                if blacklist.is_blocked(p) {
                    continue;
                }
                let res = crate::scan::scan_filtered(
                    p,
                    include_subfolders,
                    &filter,
                    blacklist,
                    &cancel,
                    &mut |_, _| {},
                );
                // Count non-media files in the same scope so the note is meaningful.
                sum.skipped_not_media += count_non_media_files(p, include_subfolders, blacklist);
                for f in res.files {
                    self.push_file(f, &mut sum);
                }
            } else if p.is_file() {
                let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                if is_skipped_name(&name) || !is_photo_or_video_name(&name) {
                    sum.skipped_not_media += 1;
                    continue;
                }
                self.push_file(p.clone(), &mut sum);
            } else {
                // Missing path: treat as skipped, not a crash.
                sum.skipped_not_media += 1;
            }
        }
        self.skipped_not_media += sum.skipped_not_media;
        self.duplicates_ignored += sum.duplicates_ignored;
        if self.order == ListOrder::Name || self.order == ListOrder::Date {
            self.apply_sort(self.order);
        }
        sum
    }

    fn push_file(&mut self, f: PathBuf, sum: &mut AddListSummary) {
        if self.contains(&f) {
            sum.duplicates_ignored += 1;
            return;
        }
        self.files.push(f.clone());
        self.added_order.push(f);
        sum.added += 1;
    }

    pub fn clear(&mut self) {
        self.files.clear();
        self.added_order.clear();
        self.skipped_not_media = 0;
        self.duplicates_ignored = 0;
        self.order = ListOrder::Dropped;
    }

    pub fn remove_keys(&mut self, keys: &HashSet<String>) {
        self.files.retain(|f| !keys.contains(&path_key(f)));
        self.added_order.retain(|f| !keys.contains(&path_key(f)));
    }

    pub fn apply_sort(&mut self, order: ListOrder) {
        self.order = order;
        match order {
            ListOrder::Dropped => {
                let present: HashSet<String> = self.files.iter().map(|f| path_key(f)).collect();
                self.files = self
                    .added_order
                    .iter()
                    .filter(|f| present.contains(&path_key(f)))
                    .cloned()
                    .collect();
            }
            ListOrder::Name => {
                self.files.sort_by(|a, b| {
                    let an = a.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
                    let bn = b.file_name().map(|n| n.to_string_lossy().to_lowercase()).unwrap_or_default();
                    an.cmp(&bn).then_with(|| path_key(a).cmp(&path_key(b)))
                });
            }
            ListOrder::Date => {
                self.files.sort_by(|a, b| {
                    let at = modified_secs(a);
                    let bt = modified_secs(b);
                    at.cmp(&bt).then_with(|| path_key(a).cmp(&path_key(b)))
                });
            }
            ListOrder::Manual => {}
        }
    }

    /// Move selected rows up (`delta < 0`) or down (`delta > 0`), keeping
    /// their relative order. Returns true if anything moved.
    pub fn move_selected(&mut self, selected: &HashSet<String>, delta: isize) -> bool {
        if delta == 0 || selected.is_empty() || self.files.len() < 2 {
            return false;
        }
        let mut moved = false;
        if delta < 0 {
            for i in 1..self.files.len() {
                if selected.contains(&path_key(&self.files[i])) && !selected.contains(&path_key(&self.files[i - 1])) {
                    self.files.swap(i, i - 1);
                    moved = true;
                }
            }
        } else {
            for i in (0..self.files.len() - 1).rev() {
                if selected.contains(&path_key(&self.files[i])) && !selected.contains(&path_key(&self.files[i + 1])) {
                    self.files.swap(i, i + 1);
                    moved = true;
                }
            }
        }
        if moved {
            self.order = ListOrder::Manual;
        }
        moved
    }

    /// After Apply or Undo, rewrite stored paths using `from -> to` pairs.
    pub fn rewrite_paths(&mut self, moves: &[(PathBuf, PathBuf)]) {
        let map: HashMap<String, PathBuf> = moves.iter().map(|(a, b)| (path_key(a), b.clone())).collect();
        let rewrite = |p: &PathBuf| map.get(&path_key(p)).cloned().unwrap_or_else(|| p.clone());
        self.files = self.files.iter().map(rewrite).collect();
        self.added_order = self.added_order.iter().map(rewrite).collect();
    }
}

fn modified_secs(p: &Path) -> u64 {
    std::fs::metadata(p)
        .and_then(|m| m.modified())
        .ok()
        .and_then(|t| t.duration_since(std::time::UNIX_EPOCH).ok())
        .map(|d| d.as_secs())
        .unwrap_or(0)
}

fn photo_video_filter() -> Filter {
    let mut exts: Vec<String> = IMAGE_EXTS.iter().chain(VIDEO_EXTS.iter()).map(|e| (*e).to_string()).collect();
    exts.sort();
    exts.dedup();
    Filter::Exts(exts)
}

/// Count files in `root` (and subfolders when recursive) that are not photos or videos.
fn count_non_media_files(root: &Path, recursive: bool, blacklist: &crate::blacklist::Blacklist) -> usize {
    let mut n = 0usize;
    let mut stack = vec![root.to_path_buf()];
    while let Some(dir) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&dir) else { continue };
        for entry in rd.flatten() {
            let path = entry.path();
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if ft.is_dir() {
                if !recursive {
                    continue;
                }
                if crate::filetypes::is_protected_dir_name(&name) || blacklist.is_blocked(&path) {
                    continue;
                }
                stack.push(path);
            } else if ft.is_file() {
                if is_skipped_name(&name) {
                    continue;
                }
                if !is_photo_or_video_name(&name) {
                    n += 1;
                }
            }
        }
    }
    n
}

pub fn list_path_key(p: &Path) -> String {
    path_key(p)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::date_source::{DateMode, SourceKind};
    use crate::filename_date::DateOrder;
    use std::fs;
    use std::time::{Duration, SystemTime};

    fn taken(y: i32, m: u32, d: u32) -> NaiveDateTime {
        NaiveDate::from_ymd_opt(y, m, d).unwrap().and_hms_opt(15, 30, 45).unwrap()
    }

    fn ctx<'a>(name: &'a str, kind: &'a str, ext: &'a str, n: u32) -> RenderCtx<'a> {
        RenderCtx { taken: taken(2025, 7, 30), n, name, kind, ext }
    }

    fn touch(p: &Path, unix: u64) {
        if let Some(d) = p.parent() {
            fs::create_dir_all(d).unwrap();
        }
        fs::write(p, p.to_string_lossy().as_bytes()).unwrap();
        let t = SystemTime::UNIX_EPOCH + Duration::from_secs(unix);
        fs::File::options().write(true).open(p).unwrap().set_modified(t).unwrap();
    }

    // 2025-07-30 12:00 UTC — same calendar date in every typical TZ.
    const JUL_30: u64 = 1_753_876_800;
    // 2025-07-31 12:00 UTC
    const JUL_31: u64 = 1_753_963_200;

    fn date_only_modified() -> DateConfig {
        DateConfig {
            mode: DateMode::Only(SourceKind::Modified),
            auto_order: SourceKind::ALL.to_vec(),
            fallback: Fallback::Skip,
            order: DateOrder::Us,
        }
    }

    fn empty_bl() -> crate::blacklist::Blacklist {
        crate::blacklist::Blacklist { entries: vec![] }
    }

    fn plan_in(dir: &Path, s: &QuickSettings) -> Plan {
        let filter = file_filter(s);
        let files = if s.selects_files() {
            crate::scan::scan_filtered(
                dir,
                s.include_subfolders,
                &filter,
                &empty_bl(),
                &AtomicBool::new(false),
                &mut |_, _| {},
            )
            .files
        } else {
            Vec::new()
        };
        let dirs = if s.folders {
            collect_folders(dir, s.include_subfolders, &empty_bl(), &AtomicBool::new(false))
        } else {
            Vec::new()
        };
        build_plan(dir, &files, &dirs, s, &date_only_modified(), false, &AtomicBool::new(false), &mut |_, _| {})
    }

    fn finals(plan: &Plan) -> Vec<(String, String, Status)> {
        let mut v: Vec<_> = plan.items.iter().map(|i| (i.original_name(), i.final_name(), i.status.clone())).collect();
        v.sort_by(|a, b| a.0.to_ascii_lowercase().cmp(&b.0.to_ascii_lowercase()));
        v
    }

    #[test]
    fn default_prefix_and_template() {
        let (name, warns) = render_filename("My Crap From_", DEFAULT_TEMPLATE, &ctx("KX3D5", "photo", "jpg", 1));
        assert_eq!(name, "My Crap From_20250730 001.jpg");
        assert!(warns.is_empty());
        assert_eq!(example_name("My Crap From_", DEFAULT_TEMPLATE), "My Crap From_20250730 001.jpg");
        assert_eq!(example_name("", DEFAULT_TEMPLATE), "20250730 001.jpg");
    }

    #[test]
    fn prefix_and_template_tokens() {
        let c = ctx("KX3D5", "photo", "JPG", 7);
        let (name, _) = render_filename("Trip_", "{name}_{type}_{YYYY}-{MM}-{DD} {n:3}", &c);
        assert_eq!(name, "Trip_KX3D5_photo_2025-07-30 007.JPG");
        let (name, _) = render_filename("", "{YYYY}{MM}{DD}.{ext}", &c);
        assert_eq!(name, "20250730.JPG");
        let (name, _) = render_filename("", "{name}.{ext}", &c);
        assert_eq!(name, "KX3D5.JPG");
    }

    #[test]
    fn sanitizes_illegal_prefix_and_literals() {
        let (name, warns) = render_filename(r#"My Crap: From_"#, DEFAULT_TEMPLATE, &ctx("image", "photo", "jpg", 1));
        assert_eq!(name, "My Crap_ From_20250730 001.jpg");
        assert!(warns.iter().any(|w| w.contains("replaced with _")));
        let (name, warns) = render_filename("", r#"{YYYY}{MM}{DD} *{n:3}"#, &ctx("image", "photo", "jpg", 2));
        assert_eq!(name, "20250730 _002.jpg");
        assert!(warns.iter().any(|w| w.contains("replaced with _")));
    }

    #[test]
    fn counter_width_grows_past_999() {
        let (name, _) = render_filename("", DEFAULT_TEMPLATE, &ctx("image", "photo", "jpg", 1000));
        assert_eq!(name, "20250730 1000.jpg");
        let (name, _) = render_filename("", "{n:3}", &ctx("image", "photo", "jpg", 10000));
        assert_eq!(name, "10000.jpg");
        assert_eq!(format_seq(1, 3), "001");
        assert_eq!(format_seq(999, 3), "999");
        assert_eq!(format_seq(1000, 3), "1000");
    }

    #[test]
    fn check_template_reports_unknown_and_empty() {
        let w = check_template("");
        assert!(w.iter().any(|s| s.contains(DEFAULT_TEMPLATE)));
        let w = check_template("{YYYY}{foo}{n}");
        assert!(w.iter().any(|s| s.contains("{foo}")));
        let w = check_template("{YYYY}{n}{n:4}");
        assert!(w.iter().any(|s| s.contains("More than one {n}")));
        assert!(check_template(DEFAULT_TEMPLATE).is_empty());
    }

    #[test]
    fn folder_counter_sorts_by_date_then_name() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        touch(&root.join("image.jpg"), JUL_30);
        touch(&root.join("KX3D5.jpg"), JUL_30);
        touch(&root.join("clip.mp4"), JUL_31);
        touch(&root.join("notes.txt"), JUL_30);
        let mut s = QuickSettings::default();
        s.prefix = "My Crap From_".into();
        s.audio = false;
        let plan = plan_in(root, &s);
        let out = finals(&plan);
        // notes.txt is not media — never in the plan
        assert!(out.iter().all(|(o, _, _)| o != "notes.txt"));
        assert_eq!(out.len(), 3);
        let map: HashMap<_, _> = out.into_iter().map(|(o, n, st)| (o, (n, st))).collect();
        // Same day: case-insensitive name order (image before KX3D5)
        assert_eq!(map["image.jpg"].0, "My Crap From_20250730 001.jpg");
        assert_eq!(map["KX3D5.jpg"].0, "My Crap From_20250730 002.jpg");
        assert_eq!(map["clip.mp4"].0, "My Crap From_20250731 003.jpg".replace(".jpg", ".mp4"));
        assert_eq!(map["clip.mp4"].0, "My Crap From_20250731 003.mp4");
        assert!(matches!(map["KX3D5.jpg"].1, Status::Move));
    }

    #[test]
    fn per_day_counter_restarts() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        touch(&root.join("a.jpg"), JUL_30);
        touch(&root.join("b.jpg"), JUL_30);
        touch(&root.join("c.jpg"), JUL_31);
        let mut s = QuickSettings::default();
        s.prefix = "Day_".into();
        s.counter = CounterMode::PerDay;
        let plan = plan_in(root, &s);
        let map: HashMap<_, _> = finals(&plan).into_iter().map(|(o, n, _)| (o, n)).collect();
        assert_eq!(map["a.jpg"], "Day_20250730 001.jpg");
        assert_eq!(map["b.jpg"], "Day_20250730 002.jpg");
        assert_eq!(map["c.jpg"], "Day_20250731 001.jpg");
    }

    #[test]
    fn audio_is_opt_in_and_non_media_is_never_touched() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        touch(&root.join("KX3D5.jpg"), JUL_30);
        touch(&root.join("clip.mp4"), JUL_30);
        touch(&root.join("clone_voice_1.wav"), JUL_30);
        touch(&root.join("clone_voice_2.mp3"), JUL_30);
        touch(&root.join("readme.txt"), JUL_30);
        touch(&root.join("doc.pdf"), JUL_30);
        let mut s = QuickSettings::default();
        // audio off (default)
        let plan = plan_in(root, &s);
        let names: Vec<_> = plan.items.iter().map(|i| i.original_name()).collect();
        assert!(names.iter().any(|n| n == "KX3D5.jpg"));
        assert!(names.iter().any(|n| n == "clip.mp4"));
        assert!(!names.iter().any(|n| n.ends_with(".wav") || n.ends_with(".mp3")));
        assert!(!names.iter().any(|n| n.ends_with(".txt") || n.ends_with(".pdf")));

        s.audio = true;
        s.images = false;
        s.videos = false;
        let plan = plan_in(root, &s);
        let mut names: Vec<_> = plan.items.iter().map(|i| i.original_name()).collect();
        names.sort();
        assert_eq!(names, vec!["clone_voice_1.wav", "clone_voice_2.mp3"]);
        assert!(plan.items.iter().all(|i| i.final_name().ends_with(".wav") || i.final_name().ends_with(".mp3")));
    }

    #[test]
    fn collisions_get_space_n_suffix_and_never_overwrite() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        touch(&root.join("KX3D5.jpg"), JUL_30);
        touch(&root.join("image.jpg"), JUL_30);
        // Occupies the name the first file would take.
        touch(&root.join("My Crap From_20250730 001.jpg"), JUL_31);
        let mut s = QuickSettings::default();
        s.prefix = "My Crap From_".into();
        let plan = plan_in(root, &s);
        let map: HashMap<_, _> = finals(&plan).into_iter().map(|(o, n, _)| (o, n)).collect();
        // Same-day name order: image wants 001, which is already on disk
        // (the occupant is a later date and itself becomes 003).
        assert_eq!(map["image.jpg"], "My Crap From_20250730 001 (1).jpg");
        assert_eq!(map["KX3D5.jpg"], "My Crap From_20250730 002.jpg");
        assert_eq!(map["My Crap From_20250730 001.jpg"], "My Crap From_20250731 003.jpg");
        // The occupant stays on disk under its current name until Apply; the
        // planned dests are unique.
        let dests: HashSet<_> = plan.items.iter().map(|i| i.final_name()).collect();
        assert_eq!(dests.len(), plan.items.len());
        assert!(plan.items.iter().any(|i| i.renamed_for_collision));
    }

    #[test]
    fn media_filter_matches_built_in_lists() {
        let f = media_filter(true, false, false);
        assert!(f.accepts("x.jpg"));
        assert!(!f.accepts("x.mp4"));
        assert!(!f.accepts("x.wav"));
        let f = media_filter(false, true, true);
        assert!(!f.accepts("x.jpg"));
        assert!(f.accepts("x.mp4"));
        assert!(f.accepts("clone_voice_1.wav"));
        assert!(f.accepts("track.flac"));
        assert!(!f.accepts("notes.txt"));
        assert_eq!(media_kind("JPG"), Some("photo"));
        assert_eq!(media_kind("mp4"), Some("video"));
        assert_eq!(media_kind("mp3"), Some("audio"));
        assert_eq!(media_kind("txt"), None);
        let empty = media_filter(false, false, false);
        assert!(!empty.accepts("x.jpg"));
    }

    fn types_only(mut s: QuickSettings) -> QuickSettings {
        s.images = false;
        s.videos = false;
        s.audio = false;
        s.everything = false;
        s.folders = false;
        s.documents = false;
        s.custom = false;
        s
    }

    #[test]
    fn documents_are_opt_in_and_use_the_short_list() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        touch(&root.join("notes.txt"), JUL_30);
        touch(&root.join("letter.doc"), JUL_30);
        touch(&root.join("report.pdf"), JUL_30);
        touch(&root.join("readme.md"), JUL_30);
        touch(&root.join("sheet.xlsx"), JUL_30); // Organize Documents, not Quick Documents
        touch(&root.join("pic.jpg"), JUL_30);
        let mut s = types_only(QuickSettings::default());
        s.documents = true;
        s.prefix = "Doc_".into();
        let plan = plan_in(root, &s);
        let mut names: Vec<_> = plan.items.iter().map(|i| i.original_name()).collect();
        names.sort();
        assert_eq!(names, vec!["letter.doc", "notes.txt", "readme.md", "report.pdf"]);
        assert!(plan.items.iter().all(|i| file_kind(&orig_stem_ext(&i.source).1) == "document"));
        assert!(!plan.items.iter().any(|i| i.original_name().ends_with(".xlsx") || i.original_name().ends_with(".jpg")));
    }

    #[test]
    fn everything_includes_all_files_but_not_folders_or_protected() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        touch(&root.join("notes.txt"), JUL_30);
        touch(&root.join("pic.jpg"), JUL_30);
        touch(&root.join("archive.zip"), JUL_30);
        touch(&root.join("setup.exe"), JUL_30);
        touch(&root.join("desktop.ini"), JUL_30);
        touch(&root.join("Thumbs.db"), JUL_30);
        touch(&root.join("Organimizer.ini"), JUL_30);
        touch(&root.join("steam-games.json"), JUL_30);
        touch(&root.join("Organimizer-undo-20250730.json"), JUL_30);
        fs::create_dir(root.join("Sub")).unwrap();
        let mut s = types_only(QuickSettings::default());
        s.everything = true;
        let plan = plan_in(root, &s);
        let mut names: Vec<_> = plan.items.iter().map(|i| i.original_name()).collect();
        names.sort();
        assert_eq!(names, vec!["archive.zip", "notes.txt", "pic.jpg"]);
        assert!(plan.items.iter().all(|i| !i.is_dir));
        assert_eq!(file_kind("zip"), "file");
    }

    #[test]
    fn custom_list_is_local_to_quick_rename() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        touch(&root.join("a.zip"), JUL_30);
        touch(&root.join("b.rar"), JUL_30);
        touch(&root.join("c.jpg"), JUL_30);
        touch(&root.join("d.exe"), JUL_30);
        let mut s = types_only(QuickSettings::default());
        s.custom = true;
        s.custom_extensions = "zip, rar, exe".into();
        s.prefix = "C_".into();
        let plan = plan_in(root, &s);
        let mut names: Vec<_> = plan.items.iter().map(|i| i.original_name()).collect();
        names.sort();
        assert_eq!(names, vec!["a.zip", "b.rar"]); // exe is protected
        assert!(!plan.items.iter().any(|i| i.original_name().ends_with(".jpg")));
    }

    #[test]
    fn skip_list_covers_app_files_and_system_names() {
        assert!(is_skipped_name("desktop.ini"));
        assert!(is_skipped_name("Thumbs.db"));
        assert!(is_skipped_name("Organimizer.ini"));
        assert!(is_skipped_name("Organimizer.exe"));
        assert!(is_skipped_name("Organimizer-undo-20250730.json"));
        assert!(is_skipped_name("steam-games.json"));
        assert!(is_skipped_name("STEAM-GAMES.JSON"));
        assert!(!is_skipped_name("notes.txt"));
        assert!(!is_skipped_name("pic.jpg"));

        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        // App docs folder: sibling of Organimizer.ini
        fs::write(root.join("Organimizer.ini"), b"x").unwrap();
        let docs = root.join("docs");
        fs::create_dir(&docs).unwrap();
        fs::create_dir(docs.join("guide")).unwrap();
        fs::create_dir(root.join("My Photos")).unwrap();
        assert!(is_app_docs_folder(&docs));
        assert!(!is_app_docs_folder(&root.join("My Photos")));
        let found = collect_folders(root, false, &empty_bl(), &AtomicBool::new(false));
        let names: Vec<_> = found.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect();
        assert!(names.iter().any(|n| n == "My Photos"));
        assert!(!names.iter().any(|n| n.eq_ignore_ascii_case("docs")));
    }

    #[test]
    fn folders_rename_direct_children_and_share_the_counter() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let a = root.join("Alpha");
        let b = root.join("Beta");
        fs::create_dir(&a).unwrap();
        fs::create_dir(&b).unwrap();
        let t = SystemTime::UNIX_EPOCH + Duration::from_secs(JUL_30);
        fs::File::open(&a).unwrap().set_modified(t).unwrap();
        fs::File::open(&b).unwrap().set_modified(t).unwrap();
        touch(&root.join("pic.jpg"), JUL_30);
        let mut s = types_only(QuickSettings::default());
        s.folders = true;
        s.images = true;
        s.prefix = "Day_".into();
        let plan = plan_in(root, &s);
        // files first, then folders
        assert!(plan.items.iter().any(|i| !i.is_dir));
        let first_dir = plan.items.iter().position(|i| i.is_dir).unwrap();
        assert!(plan.items[..first_dir].iter().all(|i| !i.is_dir));
        assert!(plan.items[first_dir..].iter().all(|i| i.is_dir));
        let map: HashMap<_, _> = finals(&plan).into_iter().map(|(o, n, _)| (o, n)).collect();
        // siblings share date-then-name order: Alpha, Beta, pic.jpg
        assert_eq!(map["Alpha"], "Day_20250730 001");
        assert_eq!(map["Beta"], "Day_20250730 002");
        assert_eq!(map["pic.jpg"], "Day_20250730 003.jpg");
    }

    #[test]
    fn folders_recursive_are_deepest_first_and_undo_restores() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let trip = root.join("Trip");
        let inner = trip.join("Raw");
        fs::create_dir_all(&inner).unwrap();
        let t = SystemTime::UNIX_EPOCH + Duration::from_secs(JUL_30);
        fs::File::open(&trip).unwrap().set_modified(t).unwrap();
        fs::File::open(&inner).unwrap().set_modified(t).unwrap();
        touch(&inner.join("pic.jpg"), JUL_30);
        touch(&root.join("notes.txt"), JUL_30);
        let mut s = types_only(QuickSettings::default());
        s.folders = true;
        s.images = true;
        s.documents = true;
        s.include_subfolders = true;
        s.prefix = "X_".into();
        let plan = plan_in(root, &s);
        let files: Vec<_> = plan.items.iter().filter(|i| !i.is_dir).map(|i| i.original_name()).collect();
        assert!(files.iter().any(|n| n == "pic.jpg"));
        assert!(files.iter().any(|n| n == "notes.txt"));
        let dirs: Vec<_> = plan.items.iter().filter(|i| i.is_dir).map(|i| i.source.clone()).collect();
        assert_eq!(dirs.len(), 2);
        // deepest first: Raw before Trip
        assert!(dirs[0].ends_with("Raw"), "{dirs:?}");
        assert!(dirs[1].ends_with("Trip"), "{dirs:?}");

        let cancel = AtomicBool::new(false);
        let rep = crate::ops::execute_with(&plan, &cancel, &mut |_, _, _| {}, true);
        assert!(rep.errors.is_empty(), "{:?}", rep.errors);
        assert!(!trip.exists());
        assert!(!inner.exists());
        // A file and both folders were renamed
        assert!(rep.moved >= 3);
        let log = rep.undo_log.expect("undo log");
        let undone = crate::ops::undo_with(&log, &mut |_, _| {}, true);
        assert!(undone.errors.is_empty(), "{:?}", undone.errors);
        assert!(trip.is_dir(), "Trip folder should be restored");
        assert!(inner.is_dir(), "Raw folder should be restored");
        assert!(inner.join("pic.jpg").is_file(), "file inside should be restored");
        assert!(root.join("notes.txt").is_file());
    }

    #[test]
    fn default_settings_are_opt_in_safe() {
        let s = QuickSettings::default();
        assert!(s.prefix.is_empty());
        assert_eq!(s.template, DEFAULT_TEMPLATE);
        assert_eq!(s.counter, CounterMode::Folder);
        assert!(s.images && s.videos && !s.audio);
        assert!(!s.everything && !s.folders && !s.documents && !s.custom);
        assert!(!s.include_subfolders);
        assert_eq!(s.fallback, Fallback::Modified);
    }

    fn names_of(list: &DroppedFileList) -> Vec<String> {
        list.files.iter().map(|p| p.file_name().unwrap().to_string_lossy().into_owned()).collect()
    }

    #[test]
    fn dropped_list_filters_non_media_and_ignores_duplicates() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        touch(&root.join("b.jpg"), JUL_31);
        touch(&root.join("a.png"), JUL_30);
        touch(&root.join("notes.txt"), JUL_30);
        touch(&root.join("song.mp3"), JUL_30);
        let sub = root.join("sub");
        fs::create_dir(&sub).unwrap();
        touch(&sub.join("c.mp4"), JUL_30);

        let mut list = DroppedFileList::default();
        let sum = list.add_paths(
            &[root.join("b.jpg"), root.join("notes.txt"), root.join("song.mp3"), root.join("b.jpg")],
            false,
            &empty_bl(),
        );
        assert_eq!(sum.added, 1);
        assert_eq!(sum.skipped_not_media, 2);
        assert_eq!(sum.duplicates_ignored, 1);
        assert_eq!(names_of(&list), vec!["b.jpg"]);
        assert_eq!(sum.note().as_deref(), Some("2 skipped (not photo/video), 1 duplicate ignored"));

        // Dropping the folder adds its photos/videos. Subfolders only when asked.
        let mut list = DroppedFileList::default();
        let sum = list.add_paths(&[root.to_path_buf()], false, &empty_bl());
        let mut got = names_of(&list);
        got.sort();
        assert_eq!(got, vec!["a.png", "b.jpg"]);
        assert!(sum.skipped_not_media >= 2, "{sum:?}");

        let mut list = DroppedFileList::default();
        list.add_paths(&[root.to_path_buf()], true, &empty_bl());
        let mut got = names_of(&list);
        got.sort();
        assert_eq!(got, vec!["a.png", "b.jpg", "c.mp4"]);
    }

    #[test]
    fn dropped_list_sort_and_manual_reorder() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let z = root.join("zeta.jpg");
        let a = root.join("alpha.jpg");
        let m = root.join("mid.jpg");
        touch(&z, JUL_30);
        touch(&a, JUL_31);
        touch(&m, JUL_30 + 100);
        let mut list = DroppedFileList::default();
        list.add_paths(&[z.clone(), a.clone(), m.clone()], false, &empty_bl());
        assert_eq!(names_of(&list), vec!["zeta.jpg", "alpha.jpg", "mid.jpg"]);

        list.apply_sort(ListOrder::Name);
        assert_eq!(names_of(&list), vec!["alpha.jpg", "mid.jpg", "zeta.jpg"]);

        list.apply_sort(ListOrder::Date);
        assert_eq!(names_of(&list), vec!["zeta.jpg", "mid.jpg", "alpha.jpg"]);

        list.apply_sort(ListOrder::Dropped);
        assert_eq!(names_of(&list), vec!["zeta.jpg", "alpha.jpg", "mid.jpg"]);

        let sel: HashSet<String> = [list_path_key(&a)].into_iter().collect();
        assert!(list.move_selected(&sel, -1));
        assert_eq!(names_of(&list), vec!["alpha.jpg", "zeta.jpg", "mid.jpg"]);
        assert_eq!(list.order, ListOrder::Manual);
    }

    #[test]
    fn list_order_counters_and_multi_folder_rename_undo() {
        let dir = tempfile::tempdir().unwrap();
        let left = dir.path().join("Left");
        let right = dir.path().join("Right");
        fs::create_dir(&left).unwrap();
        fs::create_dir(&right).unwrap();
        let l1 = left.join("one.jpg");
        let r1 = right.join("two.jpg");
        let l2 = left.join("three.jpg");
        touch(&l1, JUL_31); // later date, but first in the list
        touch(&r1, JUL_30);
        touch(&l2, JUL_30);

        let mut settings = QuickSettings::default();
        settings.prefix = "P_".into();
        settings.counter = CounterMode::Folder;
        let date = date_only_modified();
        let cancel = AtomicBool::new(false);
        // List order: l1, r1, l2. Per containing folder, numbers follow list order,
        // not date: Left 001 then Left 002; Right 001.
        let plan = build_plan_for_list(
            &[l1.clone(), r1.clone(), l2.clone()],
            &settings,
            &date,
            false,
            &cancel,
            &mut |_, _| {},
        );
        let by_src: HashMap<_, _> = plan.items.iter().map(|i| (i.source.clone(), i.final_name())).collect();
        assert!(by_src[&l1].contains("001"), "{}", by_src[&l1]);
        assert!(by_src[&r1].contains("001"), "{}", by_src[&r1]);
        assert!(by_src[&l2].contains("002"), "{}", by_src[&l2]);
        // preview order is list order
        let order: Vec<_> = plan.items.iter().map(|i| i.source.clone()).collect();
        assert_eq!(order, vec![l1.clone(), r1.clone(), l2.clone()]);

        let rep = crate::ops::execute_with(&plan, &cancel, &mut |_, _, _| {}, true);
        assert!(rep.errors.is_empty(), "{:?}", rep.errors);
        assert_eq!(rep.moved, 3);
        assert!(!l1.exists() && !r1.exists() && !l2.exists());
        assert!(left.join(&by_src[&l1]).is_file());
        assert!(right.join(&by_src[&r1]).is_file());
        assert!(left.join(&by_src[&l2]).is_file());
        let log = rep.undo_log.expect("undo log");
        let u = crate::ops::undo(&log, &mut |_, _| {});
        assert!(u.errors.is_empty(), "{:?}", u.errors);
        assert!(l1.is_file() && r1.is_file() && l2.is_file());
    }

    #[test]
    fn missing_list_file_is_skipped_not_applied() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let ok = root.join("ok.jpg");
        let gone = root.join("gone.jpg");
        touch(&ok, JUL_30);
        let settings = QuickSettings::default();
        let plan = build_plan_for_list(
            &[ok.clone(), gone.clone()],
            &settings,
            &date_only_modified(),
            false,
            &AtomicBool::new(false),
            &mut |_, _| {},
        );
        let missing = plan.items.iter().find(|i| i.source == gone).expect("missing row kept");
        match &missing.status {
            Status::Error(msg) => assert!(msg.contains("Missing or moved"), "{msg}"),
            other => panic!("expected skipped missing file, got {other:?}"),
        }
        let cancel = AtomicBool::new(false);
        let rep = crate::ops::execute_with(&plan, &cancel, &mut |_, _, _| {}, true);
        assert!(rep.errors.is_empty(), "{:?}", rep.errors);
        assert_eq!(rep.moved, 1);
        assert!(ok.exists() || plan.items.iter().any(|i| i.source == ok && i.dest_path.is_file()));
    }

    #[test]
    fn dropped_list_rewrite_paths_after_apply_and_undo() {
        let dir = tempfile::tempdir().unwrap();
        let root = dir.path();
        let a = root.join("a.jpg");
        let b = root.join("b.jpg");
        touch(&a, JUL_30);
        touch(&b, JUL_31);
        let mut list = DroppedFileList::default();
        list.add_paths(&[b.clone(), a.clone()], false, &empty_bl());
        // Apply renamed b -> B_new.jpg, a -> A_new.jpg
        let bn = root.join("B_new.jpg");
        let an = root.join("A_new.jpg");
        list.rewrite_paths(&[(b.clone(), bn.clone()), (a.clone(), an.clone())]);
        assert_eq!(names_of(&list), vec!["B_new.jpg", "A_new.jpg"]);
        // Undo moves them back; "As dropped" still knows the original order.
        list.rewrite_paths(&[(bn.clone(), b.clone()), (an.clone(), a.clone())]);
        list.apply_sort(ListOrder::Dropped);
        assert_eq!(names_of(&list), vec!["b.jpg", "a.jpg"]);
        // Removing by key works on rewritten paths.
        let keys: HashSet<String> = [list_path_key(&a)].into_iter().collect();
        list.remove_keys(&keys);
        assert_eq!(names_of(&list), vec!["b.jpg"]);
    }
}

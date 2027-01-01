//! 3.2.0 Private Library wizard: turn personal videos (game captures, phone
//! clips, family events) into a Plex / Jellyfin-friendly TV-style show:
//!
//! `<Show>\Season YYYY\<Show> - SYYYYEnn - YYYY-MM-DD Title.ext`
//!
//! Pure logic (no GUI) so every stage is unit-tested on any platform.
//! Apply and Undo reuse [`crate::plan::Plan`] and [`crate::ops`].

use std::collections::{BTreeMap, HashMap};
use std::fs;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicBool, Ordering};

use chrono::{DateTime, Datelike, Local, NaiveDate};

use crate::date_source::{ResolvedDate, SourceKind};
use crate::duplicates::{self, PREFIX_BYTES};
use crate::duration;
use crate::filetypes::{self, Filter};
use crate::plan::{Plan, PlanItem, Status, key, same_file};
use crate::scan;

pub const DEFAULT_FALLBACK_TITLE: &str = "Episode";

/// Settings saved in `Organimizer.ini` under `[PrivateLibrary]`.
#[derive(Debug, Clone, PartialEq)]
pub struct PrivateSettings {
    pub source: String,
    pub include_subfolders: bool,
    pub fallback_title: String,
    /// Whole-word, case-insensitive replacements applied to suggested titles
    /// (e.g. `("AB", "Alex Carter")`).
    pub aliases: Vec<(String, String)>,
    /// Flag exact duplicate video files (same size and SHA-256). Flag only;
    /// never deletes.
    pub flag_duplicates: bool,
    /// Recent source folders (max 4).
    pub recent: Vec<String>,
    /// Height of the setup panel chosen by dragging the divider, in points.
    pub setup_height: Option<f32>,
}

impl Default for PrivateSettings {
    fn default() -> Self {
        PrivateSettings {
            source: String::new(),
            include_subfolders: true,
            fallback_title: DEFAULT_FALLBACK_TITLE.into(),
            aliases: Vec::new(),
            flag_duplicates: false,
            recent: Vec::new(),
            setup_height: None,
        }
    }
}

impl PrivateSettings {
    pub fn source_trimmed(&self) -> &str {
        self.source.trim()
    }

    pub fn fallback_or_default(&self) -> &str {
        let t = self.fallback_title.trim();
        if t.is_empty() { DEFAULT_FALLBACK_TITLE } else { t }
    }
}

/// Where a row's date came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum DateOrigin {
    Filename,
    Container,
    Modified,
    Edited,
}

impl DateOrigin {
    pub fn label(self) -> &'static str {
        match self {
            DateOrigin::Filename => "Filename",
            DateOrigin::Container => "Video tag",
            DateOrigin::Modified => "Modified",
            DateOrigin::Edited => "Edited",
        }
    }

    fn source_kind(self) -> SourceKind {
        match self {
            DateOrigin::Filename => SourceKind::Filename,
            DateOrigin::Container => SourceKind::Exif,
            DateOrigin::Modified => SourceKind::Modified,
            DateOrigin::Edited => SourceKind::Filename,
        }
    }
}

/// One video file in the Private Library review grid.
#[derive(Debug, Clone)]
pub struct PrivateRow {
    pub source: PathBuf,
    pub orig_name: String,
    /// Original extension including the leading dot (e.g. `.mp4`).
    pub ext: String,
    pub include: bool,
    pub suggested_date: NaiveDate,
    pub suggested_origin: DateOrigin,
    /// Editable date string (`YYYY-MM-DD`).
    pub date_text: String,
    pub date_origin: DateOrigin,
    pub date_edited: bool,
    pub suggested_title: String,
    /// Editable title (everything after the locked prefix).
    pub title: String,
    pub title_edited: bool,
    /// Non-blocking informational flag when an earlier file has identical bytes.
    pub duplicate_of: Option<String>,
    // --- Computed by `recompute` ---
    pub parsed_date: Option<NaiveDate>,
    pub season: Option<i32>,
    pub episode: Option<u32>,
    /// Read-only prefix: `<Show> - SYYYYEnn - YYYY-MM-DD `.
    pub locked_prefix: String,
    /// Relative destination preview: `Season YYYY\<Show> - SYYYYEnn - YYYY-MM-DD <Title><ext>`.
    pub final_rel_path: String,
    pub dest_path: Option<PathBuf>,
    /// Blocking problems. Rows with any warning are not applied.
    pub warnings: Vec<String>,
    pub is_unchanged: bool,
}

impl PrivateRow {
    /// Restore both date and title to the automatic suggestion.
    pub fn reset_to_suggestion(&mut self) {
        self.date_text = self.suggested_date.format("%Y-%m-%d").to_string();
        self.date_origin = self.suggested_origin;
        self.date_edited = false;
        self.title = self.suggested_title.clone();
        self.title_edited = false;
    }

    /// True if the user changed date or title from the suggestion.
    pub fn is_modified(&self) -> bool {
        self.date_edited || self.title_edited
    }

    /// True when the row is included, has no blocking warnings, and will move.
    pub fn will_move(&self) -> bool {
        self.include && self.warnings.is_empty() && !self.is_unchanged && self.dest_path.is_some()
    }
}

/// Filter matching only the app's existing video extensions.
pub fn video_filter() -> Filter {
    Filter::Exts(filetypes::VIDEO_EXTS.iter().map(|s| (*s).to_string()).collect())
}

/// Scan one or more source folders for video files (deduplicated, sorted).
pub fn scan_video_folders(
    folders: &[PathBuf],
    include_subfolders: bool,
    blacklist: &crate::blacklist::Blacklist,
    cancel: &AtomicBool,
    on_progress: &mut dyn FnMut(usize, &Path),
) -> (Vec<PathBuf>, usize, Vec<(PathBuf, String)>) {
    let filter = video_filter();
    let mut files = Vec::new();
    let mut seen = std::collections::HashSet::new();
    let mut skipped_dirs = 0usize;
    let mut errors = Vec::new();
    for folder in folders {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let res = scan::scan_filtered(folder, include_subfolders, &filter, blacklist, cancel, &mut |n, p| {
            on_progress(files.len() + n, p);
        });
        skipped_dirs += res.skipped_dirs.len();
        errors.extend(res.errors);
        for f in res.files {
            if seen.insert(key(&f)) {
                files.push(f);
            }
        }
    }
    (files, skipped_dirs, errors)
}

fn valid_ymd(y: i32, m: u32, d: u32) -> Option<NaiveDate> {
    if y < 1970 || y > crate::max_year() {
        return None;
    }
    NaiveDate::from_ymd_opt(y, m, d)
}

/// Extract a date from a filename stem, returning `(date, start_byte, end_byte)`.
///
/// Handles `YYYY-MM-DD`, `YYYY-M-D`, `YYYY_MM_DD`, `YYYY.MM.DD`, and compact
/// `YYYYMMDD` at the start, middle, or end of the stem.
pub fn extract_filename_date(stem: &str) -> Option<(NaiveDate, usize, usize)> {
    let b = stem.as_bytes();
    let n = b.len();
    let mut i = 0;
    while i < n {
        if !b[i].is_ascii_digit() {
            i += 1;
            continue;
        }
        // Must not be preceded by another digit.
        if i > 0 && b[i - 1].is_ascii_digit() {
            i += 1;
            continue;
        }
        // Try separated YYYY[-_.]M[M][-_.]D[D]
        if i + 4 <= n
            && b[i..i + 4].iter().all(u8::is_ascii_digit)
            && i + 4 < n
            && matches!(b[i + 4], b'-' | b'_' | b'.')
        {
            let sep1 = b[i + 4];
            let m_start = i + 5;
            let mut m_end = m_start;
            while m_end < n && m_end < m_start + 2 && b[m_end].is_ascii_digit() {
                m_end += 1;
            }
            if m_end > m_start && m_end < n && b[m_end] == sep1 {
                let d_start = m_end + 1;
                let mut d_end = d_start;
                while d_end < n && d_end < d_start + 2 && b[d_end].is_ascii_digit() {
                    d_end += 1;
                }
                let next_is_digit = d_end < n && b[d_end].is_ascii_digit();
                if d_end > d_start && !next_is_digit {
                    let y: i32 = stem[i..i + 4].parse().ok()?;
                    let m: u32 = stem[m_start..m_end].parse().ok()?;
                    let d: u32 = stem[d_start..d_end].parse().ok()?;
                    if let Some(date) = valid_ymd(y, m, d) {
                        return Some((date, i, d_end));
                    }
                }
            }
        }
        // Try compact YYYYMMDD (not part of a longer digit run unless 14-digit YYYYMMDDHHMMSS)
        let mut run_end = i;
        while run_end < n && b[run_end].is_ascii_digit() {
            run_end += 1;
        }
        let run_len = run_end - i;
        if run_len == 8 || run_len == 14 {
            let y: i32 = stem[i..i + 4].parse().ok()?;
            let m: u32 = stem[i + 4..i + 6].parse().ok()?;
            let d: u32 = stem[i + 6..i + 8].parse().ok()?;
            if let Some(date) = valid_ymd(y, m, d) {
                return Some((date, i, run_end));
            }
        }
        i = run_end;
    }
    None
}

/// Resolve the date of a video file: filename first, then MP4/MOV container
/// creation time, then file modified time.
pub fn resolve_video_date(path: &Path) -> (NaiveDate, DateOrigin, Option<(usize, usize)>) {
    let stem = path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    if let Some((date, start, end)) = extract_filename_date(&stem) {
        return (date, DateOrigin::Filename, Some((start, end)));
    }
    if let Some(date) = duration::mp4_creation_date(path) {
        return (date, DateOrigin::Container, None);
    }
    let mtime = fs::metadata(path)
        .ok()
        .and_then(|m| m.modified().ok())
        .map(|st| DateTime::<Local>::from(st).date_naive())
        .unwrap_or_else(|| Local::now().date_naive());
    (mtime, DateOrigin::Modified, None)
}

/// Strip `needle` (case-insensitive, whole-word/phrase) from `text`.
fn strip_phrase_ci(text: &str, needle: &str) -> String {
    let needle = needle.trim();
    if needle.is_empty() {
        return text.to_string();
    }
    let text_chars: Vec<char> = text.chars().collect();
    let lower_text: Vec<char> = text.to_lowercase().chars().collect();
    let lower_needle: Vec<char> = needle.to_lowercase().chars().collect();
    if lower_text.len() != text_chars.len() || lower_needle.is_empty() || lower_needle.len() > lower_text.len() {
        return text.to_string();
    }
    let mut out = String::with_capacity(text.len());
    let mut i = 0;
    while i < text_chars.len() {
        let matches = i + lower_needle.len() <= lower_text.len()
            && lower_text[i..i + lower_needle.len()] == lower_needle[..];
        if matches {
            let before_ok = i == 0 || !text_chars[i - 1].is_alphanumeric();
            let after_i = i + lower_needle.len();
            let after_ok = after_i == text_chars.len() || !text_chars[after_i].is_alphanumeric();
            if before_ok && after_ok {
                out.push(' ');
                i = after_i;
                continue;
            }
        }
        out.push(text_chars[i]);
        i += 1;
    }
    out
}

/// Replace whole-word, case-insensitive aliases in `text`.
pub fn apply_aliases(text: &str, aliases: &[(String, String)]) -> String {
    let mut cur = text.to_string();
    for (from, to) in aliases {
        let from = from.trim();
        let to = to.trim();
        if from.is_empty() || to.is_empty() {
            continue;
        }
        let chars: Vec<char> = cur.chars().collect();
        let lower_chars: Vec<char> = cur.to_lowercase().chars().collect();
        let lower_from: Vec<char> = from.to_lowercase().chars().collect();
        if lower_chars.len() != chars.len() || lower_from.len() > lower_chars.len() {
            continue;
        }
        let mut out = String::with_capacity(cur.len());
        let mut i = 0;
        while i < chars.len() {
            let matches = i + lower_from.len() <= lower_chars.len()
                && lower_chars[i..i + lower_from.len()] == lower_from[..];
            if matches {
                let before_ok = i == 0 || !chars[i - 1].is_alphanumeric();
                let after_i = i + lower_from.len();
                let after_ok = after_i == chars.len() || !chars[after_i].is_alphanumeric();
                if before_ok && after_ok {
                    out.push_str(to);
                    i = after_i;
                    continue;
                }
            }
            out.push(chars[i]);
            i += 1;
        }
        cur = out;
    }
    cur
}

const SMALL_WORDS: &[&str] =
    &["a", "an", "and", "as", "at", "but", "by", "for", "from", "in", "of", "on", "or", "the", "to", "vs", "with"];

fn capitalize_word(w: &str, force_cap: bool) -> String {
    // Preserve words that already contain uppercase letters (e.g. Tee2Greens, NT, HD).
    if w.chars().any(char::is_uppercase) {
        return w.to_string();
    }
    if !force_cap && SMALL_WORDS.contains(&w) {
        return w.to_string();
    }
    let mut out = String::with_capacity(w.len());
    let mut done = false;
    for c in w.chars() {
        if !done && c.is_alphabetic() {
            for u in c.to_uppercase() {
                out.push(u);
            }
            done = true;
        } else {
            out.push(c);
        }
    }
    out
}

/// Suggest a cleaned episode title from a filename stem.
///
/// Strips the matched date span, underscores/separators, the show name,
/// applies whole-word aliases, removes trailing junk punctuation, collapses
/// spaces, and applies sensible capitalization. Falls back to `fallback`
/// (default `"Episode"`) if nothing remains.
pub fn clean_title(
    stem: &str,
    show_name: &str,
    date_span: Option<(usize, usize)>,
    aliases: &[(String, String)],
    fallback: &str,
) -> String {
    // 1. Remove date span (replace with space so neighboring words stay separate).
    let mut s = if let Some((start, end)) = date_span {
        if start <= end && end <= stem.len() && stem.is_char_boundary(start) && stem.is_char_boundary(end) {
            format!("{} {}", &stem[..start], &stem[end..])
        } else {
            stem.to_string()
        }
    } else {
        stem.to_string()
    };

    // 2. Replace underscores with spaces, normalize whitespace.
    s = s.replace('_', " ");
    s = s.split_whitespace().collect::<Vec<_>>().join(" ");

    // 3. Strip show name (whole-word, case-insensitive).
    if !show_name.trim().is_empty() {
        s = strip_phrase_ci(&s, show_name);
    }

    // 4. Trim leading/trailing junk punctuation and separators.
    let junk: &[char] = &[' ', '-', '_', '.', ',', ';', ':', '~', '|'];
    s = s.trim_matches(junk).to_string();
    // Collapse double spaces before alias matching.
    s = s.split_whitespace().collect::<Vec<_>>().join(" ");

    // 5. Apply whole-word, case-insensitive aliases.
    if !aliases.is_empty() {
        s = apply_aliases(&s, aliases);
    }

    // 6. Clean up trailing/leading junk punctuation again and collapse spaces.
    s = s.trim_matches(junk).to_string();
    let words: Vec<&str> = s.split_whitespace().collect();
    if words.is_empty() {
        let fb = fallback.trim();
        return if fb.is_empty() { DEFAULT_FALLBACK_TITLE.into() } else { fb.to_string() };
    }

    // 7. Sensible capitalization (preserve existing uppercase/CamelCase/acronyms).
    let last = words.len() - 1;
    let titled: Vec<String> = words
        .iter()
        .enumerate()
        .map(|(i, w)| capitalize_word(w, i == 0 || i == last))
        .collect();
    titled.join(" ")
}

/// Parse an editable date field (`YYYY-MM-DD` or `YYYY-M-D`).
pub fn parse_date_input(s: &str) -> Result<NaiveDate, String> {
    let t = s.trim();
    let parts: Vec<&str> = t.split('-').collect();
    if parts.len() != 3 {
        return Err("Date must be YYYY-MM-DD".into());
    }
    if parts[0].len() != 4 || !parts[0].chars().all(|c| c.is_ascii_digit()) {
        return Err("Year must be 4 digits (YYYY-MM-DD)".into());
    }
    let y: i32 = parts[0].parse().map_err(|_| "Invalid year".to_string())?;
    let m: u32 = parts[1].parse().map_err(|_| "Invalid month".to_string())?;
    let d: u32 = parts[2].parse().map_err(|_| "Invalid day".to_string())?;
    valid_ymd(y, m, d).ok_or_else(|| format!("Not a valid date (1970–{})", crate::max_year()))
}

const RESERVED_WIN_NAMES: &[&str] = &[
    "CON", "PRN", "AUX", "NUL", "COM1", "COM2", "COM3", "COM4", "COM5", "COM6", "COM7", "COM8", "COM9", "LPT1",
    "LPT2", "LPT3", "LPT4", "LPT5", "LPT6", "LPT7", "LPT8", "LPT9",
];

/// Validate a Windows filename component (show name or episode title).
/// Returns `Some(warning)` if invalid, `None` if safe.
pub fn check_filename_component(s: &str, field: &str) -> Option<String> {
    let trimmed = s.trim();
    if trimmed.is_empty() {
        return Some(format!("{field} is empty"));
    }
    let bad: Vec<char> = s
        .chars()
        .filter(|&c| matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || (c as u32) < 0x20)
        .collect();
    if !bad.is_empty() {
        let shown: String = bad
            .iter()
            .map(|c| if (*c as u32) < 0x20 { "control char".to_string() } else { c.to_string() })
            .collect::<Vec<_>>()
            .join(" ");
        return Some(format!("{field} has illegal Windows character(s): {shown}"));
    }
    if s.ends_with('.') || s.ends_with(' ') {
        return Some(format!("{field} cannot end with a dot or space on Windows"));
    }
    let head = trimmed.split('.').next().unwrap_or(trimmed).to_ascii_uppercase();
    if RESERVED_WIN_NAMES.contains(&head.as_str()) {
        return Some(format!("{field} uses a reserved Windows name ({head})"));
    }
    None
}

/// Build initial review rows from scanned video paths.
pub fn build_rows(
    files: &[PathBuf],
    show_name: &str,
    dest_root: &Path,
    aliases: &[(String, String)],
    fallback: &str,
) -> Vec<PrivateRow> {
    let mut rows = Vec::with_capacity(files.len());
    for f in files {
        let orig_name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let stem = f.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let ext = f
            .extension()
            .map(|e| format!(".{}", e.to_string_lossy()))
            .unwrap_or_default();
        let (date, origin, date_span) = resolve_video_date(f);
        let suggested_title = clean_title(&stem, show_name, date_span, aliases, fallback);
        let date_text = date.format("%Y-%m-%d").to_string();
        rows.push(PrivateRow {
            source: f.clone(),
            orig_name,
            ext,
            include: true,
            suggested_date: date,
            suggested_origin: origin,
            date_text,
            date_origin: origin,
            date_edited: false,
            suggested_title: suggested_title.clone(),
            title: suggested_title,
            title_edited: false,
            duplicate_of: None,
            parsed_date: Some(date),
            season: None,
            episode: None,
            locked_prefix: String::new(),
            final_rel_path: String::new(),
            dest_path: None,
            warnings: Vec::new(),
            is_unchanged: false,
        });
    }
    recompute(&mut rows, show_name, dest_root);
    rows
}

/// Refresh suggested titles (e.g. when show name, aliases, or fallback changes).
/// Only updates `title` on rows whose title has not been hand-edited.
pub fn refresh_suggestions(
    rows: &mut [PrivateRow],
    show_name: &str,
    dest_root: &Path,
    aliases: &[(String, String)],
    fallback: &str,
) {
    for r in rows.iter_mut() {
        let stem = r.source.file_stem().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let span = extract_filename_date(&stem).map(|(_, a, b)| (a, b));
        r.suggested_title = clean_title(&stem, show_name, span, aliases, fallback);
        if !r.title_edited {
            r.title = r.suggested_title.clone();
        }
    }
    recompute(rows, show_name, dest_root);
}

/// Re-sort rows by date (ties: stable order by original filename), renumber
/// episodes within each year (`SYYYYEnn`), rebuild the locked prefix and live
/// final-name preview, and check all warnings (illegal chars, duplicate final
/// names, existing-file collisions).
pub fn recompute(rows: &mut [PrivateRow], show_name: &str, dest_root: &Path) {
    // 1. Parse dates.
    for r in rows.iter_mut() {
        r.warnings.clear();
        r.parsed_date = match parse_date_input(&r.date_text) {
            Ok(d) => Some(d),
            Err(e) => {
                r.warnings.push(e);
                None
            }
        };
    }

    // 2. Sort by date ascending, then original filename (case-insensitive), then full path.
    rows.sort_by(|a, b| {
        (a.parsed_date.is_none(), a.parsed_date, a.orig_name.to_lowercase(), &a.orig_name, &a.source).cmp(&(
            b.parsed_date.is_none(),
            b.parsed_date,
            b.orig_name.to_lowercase(),
            &b.orig_name,
            &b.source,
        ))
    });

    // 3. Validate show name once.
    let show = show_name.trim();
    let show_err = check_filename_component(show, "Show name");

    // 4. Number episodes within each year for included rows with a valid date.
    let mut year_counts: BTreeMap<i32, u32> = BTreeMap::new();
    for r in rows.iter_mut() {
        r.season = None;
        r.episode = None;
        r.locked_prefix.clear();
        r.final_rel_path.clear();
        r.dest_path = None;
        r.is_unchanged = false;

        if let Some(err) = &show_err {
            r.warnings.push(err.clone());
        }
        if let Some(err) = check_filename_component(&r.title, "Title") {
            r.warnings.push(err);
        }

        let Some(date) = r.parsed_date else { continue };
        let year = date.year();
        r.season = Some(year);
        let ep = if r.include {
            let c = year_counts.entry(year).or_insert(0);
            *c += 1;
            *c
        } else {
            // Preview next number without consuming it for excluded rows.
            year_counts.get(&year).copied().unwrap_or(0) + 1
        };
        r.episode = Some(ep);

        let date_str = date.format("%Y-%m-%d").to_string();
        r.locked_prefix = format!("{show} - S{year:04}E{ep:02} - {date_str} ");
        let final_name = format!("{}{}{}", r.locked_prefix, r.title.trim(), r.ext);
        let season_folder = format!("Season {year:04}");
        r.final_rel_path = format!("{season_folder}\\{final_name}");
        let dest = dest_root.join(&season_folder).join(&final_name);
        r.is_unchanged = same_file(&r.source, &dest);
        if !r.is_unchanged && dest.exists() {
            r.warnings.push("Destination file already exists on disk".into());
        }
        r.dest_path = Some(dest);
    }

    // 5. Detect duplicate final names among included rows.
    let mut by_dest: HashMap<String, Vec<usize>> = HashMap::new();
    for (i, r) in rows.iter().enumerate() {
        if r.include
            && let Some(dest) = &r.dest_path
        {
            by_dest.entry(key(dest)).or_default().push(i);
        }
    }
    for indices in by_dest.values() {
        if indices.len() > 1 {
            for &i in indices {
                rows[i].warnings.push("Duplicate final name in this batch".into());
            }
        }
    }
}

/// Build a standard [`Plan`] for [`crate::ops::execute_with`].
/// Rows with problems are marked `Status::Error` and never moved.
pub fn build_plan(rows: &[PrivateRow], dest_root: &Path) -> Plan {
    let mut items = Vec::with_capacity(rows.len());
    for r in rows {
        let current_dir = r.source.parent().map(Path::to_path_buf).unwrap_or_default();
        let resolved_date = r.parsed_date.map(|d| ResolvedDate {
            date: d,
            source: r.date_origin.source_kind(),
            datetime: None,
            via_fallback: false,
        });
        let (status, dest_folder_name, dest_dir, dest_path, new_name) = if !r.include {
            (
                Status::Unchanged,
                String::new(),
                current_dir.clone(),
                r.source.clone(),
                r.orig_name.clone(),
            )
        } else if !r.warnings.is_empty() {
            (
                Status::Error(r.warnings.join("; ")),
                r.season.map(|y| format!("Season {y:04}")).unwrap_or_default(),
                current_dir.clone(),
                r.source.clone(),
                r.orig_name.clone(),
            )
        } else if let Some(dest) = &r.dest_path {
            let folder = r.season.map(|y| format!("Season {y:04}")).unwrap_or_default();
            let dir = dest.parent().map(Path::to_path_buf).unwrap_or_else(|| dest_root.to_path_buf());
            let name = dest.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_else(|| r.orig_name.clone());
            let st = if r.is_unchanged { Status::AlreadySorted } else { Status::Move };
            (st, folder, dir, dest.clone(), name)
        } else {
            (
                Status::Error("Missing destination".into()),
                String::new(),
                current_dir.clone(),
                r.source.clone(),
                r.orig_name.clone(),
            )
        };
        let mut item_warnings = r.warnings.clone();
        if let Some(d) = &r.duplicate_of {
            item_warnings.push(format!("Possible duplicate of {d}"));
        }
        items.push(PlanItem {
            source: r.source.clone(),
            current_dir,
            base_dir: dest_root.to_path_buf(),
            date: resolved_date,
            new_name,
            dest_folder_name,
            dest_dir,
            dest_path,
            renamed_for_collision: false,
            status,
            warnings: item_warnings,
            is_dir: false,
            remove_if_empty: false,
            include: r.include && r.warnings.is_empty(),
            duplicate: None,
        });
    }
    Plan { root: dest_root.to_path_buf(), items }
}

/// Flag exact content duplicates (same size, same 64 KB prefix, same SHA-256).
/// Flag only — never deletes or moves files.
pub fn flag_exact_duplicates(rows: &mut [PrivateRow], cancel: &AtomicBool) {
    for r in rows.iter_mut() {
        r.duplicate_of = None;
    }
    let mut by_size: HashMap<u64, Vec<usize>> = HashMap::new();
    for (i, r) in rows.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            return;
        }
        if let Ok(m) = fs::metadata(&r.source)
            && m.len() > 0
        {
            by_size.entry(m.len()).or_default().push(i);
        }
    }
    for indices in by_size.into_values().filter(|v| v.len() > 1) {
        let mut by_prefix: HashMap<String, Vec<usize>> = HashMap::new();
        for i in indices {
            if cancel.load(Ordering::Relaxed) {
                return;
            }
            if let Ok((h, _)) = duplicates::hash_file(&rows[i].source, Some(PREFIX_BYTES), cancel) {
                by_prefix.entry(h).or_default().push(i);
            }
        }
        for p_indices in by_prefix.into_values().filter(|v| v.len() > 1) {
            let mut by_full: HashMap<String, Vec<usize>> = HashMap::new();
            for i in p_indices {
                if cancel.load(Ordering::Relaxed) {
                    return;
                }
                if let Ok((h, _)) = duplicates::hash_file(&rows[i].source, None, cancel) {
                    by_full.entry(h).or_default().push(i);
                }
            }
            for f_indices in by_full.into_values().filter(|v| v.len() > 1) {
                let keeper = rows[f_indices[0]].orig_name.clone();
                for &i in &f_indices[1..] {
                    rows[i].duplicate_of = Some(keeper.clone());
                }
            }
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum PosterOutcome {
    Copied,
    SkippedExists,
    AlreadyThere,
}

/// Copy a chosen image as `poster.jpg` into the show folder.
/// Never overwrites an existing `poster.jpg` unless `replace` is true.
pub fn copy_poster(src: &Path, dest_root: &Path, replace: bool) -> Result<PosterOutcome, String> {
    if !src.is_file() {
        return Err(format!("Poster image not found: {}", src.display()));
    }
    let target = dest_root.join("poster.jpg");
    if target.exists() {
        if same_file(src, &target) {
            return Ok(PosterOutcome::AlreadyThere);
        }
        if !replace {
            return Ok(PosterOutcome::SkippedExists);
        }
    }
    fs::create_dir_all(dest_root).map_err(|e| format!("Cannot create show folder: {e}"))?;
    fs::copy(src, &target).map_err(|e| format!("Cannot copy poster.jpg: {e}"))?;
    Ok(PosterOutcome::Copied)
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::ops;

    #[test]
    fn date_parser_handles_all_formats_and_positions() {
        // Start: YYYYMMDD
        let (d, a, b) = extract_filename_date("20230416_Golf with Alex").unwrap();
        assert_eq!(d, NaiveDate::from_ymd_opt(2023, 4, 16).unwrap());
        assert_eq!(&"20230416_Golf with Alex"[a..b], "20230416");

        // Middle: YYYY-M-D (single-digit month)
        let (d, a, b) = extract_filename_date("Golf 2022-8-10 Tee2Greens").unwrap();
        assert_eq!(d, NaiveDate::from_ymd_opt(2022, 8, 10).unwrap());
        assert_eq!(&"Golf 2022-8-10 Tee2Greens"[a..b], "2022-8-10");

        // End: YYYYMMDD
        let (d, a, b) = extract_filename_date("NT Golf with AB_20250421").unwrap();
        assert_eq!(d, NaiveDate::from_ymd_opt(2025, 4, 21).unwrap());
        assert_eq!(&"NT Golf with AB_20250421"[a..b], "20250421");

        // Underscore-separated YYYY_MM_DD
        let (d, _, _) = extract_filename_date("Family_2024_07_04_Fireworks").unwrap();
        assert_eq!(d, NaiveDate::from_ymd_opt(2024, 7, 4).unwrap());

        // Hyphen-separated YYYY-MM-DD
        let (d, _, _) = extract_filename_date("2021-12-25 Morning").unwrap();
        assert_eq!(d, NaiveDate::from_ymd_opt(2021, 12, 25).unwrap());

        // Invalid calendar date rejected
        assert_eq!(extract_filename_date("Clip 2023-02-30 test"), None);
        assert_eq!(extract_filename_date("Great putt.."), None);
    }

    #[test]
    fn title_cleaner_strips_show_date_junk_and_applies_aliases() {
        let aliases = vec![("AB".into(), "Alex Carter".into()), ("Sammy".into(), "Sam".into())];

        // Trailing junk punctuation & capitalization
        assert_eq!(clean_title("Great putt..", "Golf", None, &[], "Episode"), "Great Putt");

        // Trailing underscore + show name stripped + alias applied
        assert_eq!(clean_title("AB Golf_", "Golf", None, &aliases, "Episode"), "Alex Carter");

        // Start date + show name + small word capitalization
        let (_, a, b) = extract_filename_date("20230416_Golf with Sammy").unwrap();
        assert_eq!(
            clean_title("20230416_Golf with Sammy", "Golf", Some((a, b)), &aliases, "Episode"),
            "With Sam"
        );
        // When show name is different, "Golf" is kept
        assert_eq!(
            clean_title("20230416_Golf with Sammy", "Weekend Clips", Some((a, b)), &aliases, "Episode"),
            "Golf with Sam"
        );

        // Middle date + CamelCase preserved
        let (_, a, b) = extract_filename_date("Golf 2022-8-10 Tee2Greens").unwrap();
        assert_eq!(
            clean_title("Golf 2022-8-10 Tee2Greens", "Golf", Some((a, b)), &aliases, "Episode"),
            "Tee2Greens"
        );

        // End date + acronym preserved + whole-word alias
        let (_, a, b) = extract_filename_date("NT Golf with AB_20250421").unwrap();
        assert_eq!(
            clean_title("NT Golf with AB_20250421", "Golf", Some((a, b)), &aliases, "Episode"),
            "NT with Alex Carter"
        );

        // Whole-word check: "AB" must not match inside "CAB"
        assert_eq!(clean_title("CAB ride", "Golf", None, &aliases, "Episode"), "CAB Ride");

        // Empty after cleaning -> fallback word
        let (_, a, b) = extract_filename_date("Golf_20240101").unwrap();
        assert_eq!(clean_title("Golf_20240101", "Golf", Some((a, b)), &[], "Gameplay"), "Gameplay");
        assert_eq!(clean_title("Golf_20240101", "Golf", Some((a, b)), &[], ""), "Episode");
    }

    #[test]
    fn numbering_per_year_tie_breaking_and_resort_on_date_edit() {
        let dir = tempfile::tempdir().unwrap();
        let names = [
            "20230416_Beta.mp4",
            "20230416_Alpha.mp4",
            "Golf 2022-8-10 Tee2Greens.mp4",
            "NT Golf with AB_20250421.mp4",
        ];
        let files: Vec<PathBuf> = names
            .iter()
            .map(|n| {
                let p = dir.path().join(n);
                fs::write(&p, b"video").unwrap();
                p
            })
            .collect();

        let mut rows = build_rows(&files, "Golf", dir.path(), &[], "Episode");
        let got: Vec<&str> = rows.iter().map(|r| r.final_rel_path.as_str()).collect();
        assert_eq!(
            got,
            vec![
                "Season 2022\\Golf - S2022E01 - 2022-08-10 Tee2Greens.mp4",
                "Season 2023\\Golf - S2023E01 - 2023-04-16 Alpha.mp4",
                "Season 2023\\Golf - S2023E02 - 2023-04-16 Beta.mp4",
                "Season 2025\\Golf - S2025E01 - 2025-04-21 NT with AB.mp4",
            ]
        );
        assert_eq!(rows[0].locked_prefix, "Golf - S2022E01 - 2022-08-10 ");
        assert_eq!(rows[0].date_origin, DateOrigin::Filename);

        // Edit 2025 row's date to 2023-01-01 -> it moves ahead of Alpha/Beta and renumbers 2023
        rows[3].date_text = "2023-01-01".into();
        rows[3].date_origin = DateOrigin::Edited;
        rows[3].date_edited = true;
        recompute(&mut rows, "Golf", dir.path());
        let got2: Vec<&str> = rows.iter().map(|r| r.final_rel_path.as_str()).collect();
        assert_eq!(
            got2,
            vec![
                "Season 2022\\Golf - S2022E01 - 2022-08-10 Tee2Greens.mp4",
                "Season 2023\\Golf - S2023E01 - 2023-01-01 NT with AB.mp4",
                "Season 2023\\Golf - S2023E02 - 2023-04-16 Alpha.mp4",
                "Season 2023\\Golf - S2023E03 - 2023-04-16 Beta.mp4",
            ]
        );

        // Reset restores the original date and order
        rows[1].reset_to_suggestion();
        recompute(&mut rows, "Golf", dir.path());
        assert_eq!(rows[3].final_rel_path, "Season 2025\\Golf - S2025E01 - 2025-04-21 NT with AB.mp4");
    }

    #[test]
    fn illegal_chars_collisions_and_problem_rows_blocked() {
        let dir = tempfile::tempdir().unwrap();
        let f1 = dir.path().join("20240501_ClipA.mp4");
        let f2 = dir.path().join("20240502_ClipB.mp4");
        fs::write(&f1, b"a").unwrap();
        fs::write(&f2, b"b").unwrap();

        // Pre-create an existing destination file to test collision
        let s2024 = dir.path().join("Season 2024");
        fs::create_dir_all(&s2024).unwrap();
        fs::write(s2024.join("Home Clips - S2024E02 - 2024-05-02 ClipB.mp4"), b"existing").unwrap();

        let mut rows = build_rows(&[f1, f2], "Home Clips", dir.path(), &[], "Episode");
        // Row 0: put illegal char in title
        rows[0].title = "Bad:Title?".into();
        recompute(&mut rows, "Home Clips", dir.path());

        assert!(rows[0].warnings.iter().any(|w| w.contains("illegal Windows")), "{:?}", rows[0].warnings);
        assert!(rows[1].warnings.iter().any(|w| w.contains("already exists")), "{:?}", rows[1].warnings);

        let plan = build_plan(&rows, dir.path());
        assert!(matches!(plan.items[0].status, Status::Error(_)));
        assert!(matches!(plan.items[1].status, Status::Error(_)));

        // Also test reserved Windows name and trailing dot
        assert!(check_filename_component("CON", "Title").is_some());
        assert!(check_filename_component("Clip.", "Title").is_some());
        assert!(check_filename_component("Good Title", "Title").is_none());
    }

    #[test]
    fn exact_duplicates_flagged_and_poster_respects_replace() {
        let dir = tempfile::tempdir().unwrap();
        let f1 = dir.path().join("20240101_First.mp4");
        let f2 = dir.path().join("20240102_Second.mp4");
        let f3 = dir.path().join("20240103_Unique.mp4");
        fs::write(&f1, b"identical video bytes").unwrap();
        fs::write(&f2, b"identical video bytes").unwrap();
        fs::write(&f3, b"different video bytes").unwrap();

        let mut rows = build_rows(&[f1, f2, f3], "Family", dir.path(), &[], "Episode");
        flag_exact_duplicates(&mut rows, &AtomicBool::new(false));
        assert_eq!(rows[0].duplicate_of, None);
        assert_eq!(rows[1].duplicate_of.as_deref(), Some("20240101_First.mp4"));
        assert_eq!(rows[2].duplicate_of, None);

        // Poster copy without overwrite, then with replace
        let img = dir.path().join("pick.jpg");
        fs::write(&img, b"img1").unwrap();
        assert_eq!(copy_poster(&img, dir.path(), false).unwrap(), PosterOutcome::Copied);
        assert_eq!(fs::read(dir.path().join("poster.jpg")).unwrap(), b"img1");

        let img2 = dir.path().join("pick2.jpg");
        fs::write(&img2, b"img2").unwrap();
        assert_eq!(copy_poster(&img2, dir.path(), false).unwrap(), PosterOutcome::SkippedExists);
        assert_eq!(fs::read(dir.path().join("poster.jpg")).unwrap(), b"img1");
        assert_eq!(copy_poster(&img2, dir.path(), true).unwrap(), PosterOutcome::Copied);
        assert_eq!(fs::read(dir.path().join("poster.jpg")).unwrap(), b"img2");
    }

    #[test]
    fn apply_and_undo_round_trip() {
        let dir = tempfile::tempdir().unwrap();
        let f1 = dir.path().join("20230416_Golf with Alex.mp4");
        let txt = dir.path().join("notes.txt");
        fs::write(&f1, b"video data").unwrap();
        fs::write(&txt, b"leave me alone").unwrap();

        let (files, _, _) = scan_video_folders(
            &[dir.path().to_path_buf()],
            true,
            &crate::blacklist::Blacklist::default(),
            &AtomicBool::new(false),
            &mut |_, _| {},
        );
        // Non-video ignored
        assert_eq!(files.len(), 1);

        let rows = build_rows(&files, "Weekend Golf", dir.path(), &[], "Episode");
        let plan = build_plan(&rows, dir.path());
        let report = ops::execute_with(&plan, &AtomicBool::new(false), &mut |_, _, _| {}, false);
        assert_eq!(report.moved, 1);
        assert!(report.errors.is_empty());
        let expected = dir.path().join("Season 2023").join("Weekend Golf - S2023E01 - 2023-04-16 Golf with Alex.mp4");
        assert!(expected.exists());
        assert!(txt.exists());

        let log = report.undo_log.expect("undo log written");
        let u = ops::undo_with(&log, &mut |_, _| {}, false);
        assert_eq!(u.restored, 1);
        assert!(f1.exists());
        assert!(!expected.exists());
    }
}

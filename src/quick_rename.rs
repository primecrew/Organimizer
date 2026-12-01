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
· the original extension is kept if {ext} is omitted  · {mm} is minutes, {MM} is month";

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
    /// Used when Auto finds no date.
    pub fallback: Fallback,
    pub recent: Vec<String>,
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
            fallback: Fallback::Modified,
            recent: Vec::new(),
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

/// Extension filter for the selected media types. Empty when nothing is ticked
/// (the scan then finds no files). Protected / non-media names never pass.
pub fn media_filter(images: bool, videos: bool, audio: bool) -> Filter {
    let mut exts = Vec::new();
    if images {
        exts.extend(IMAGE_EXTS.iter().map(|s| (*s).to_string()));
    }
    if videos {
        exts.extend(VIDEO_EXTS.iter().map(|s| (*s).to_string()));
    }
    if audio {
        exts.extend(AUDIO_EXTS.iter().map(|s| (*s).to_string()));
    }
    Filter::Exts(exts)
}

/// `photo`, `video` or `audio` from the extension; `None` for anything else.
pub fn media_kind(ext: &str) -> Option<&'static str> {
    let e = ext.trim_start_matches('.').to_ascii_lowercase();
    if IMAGE_EXTS.iter().any(|x| *x == e) {
        Some("photo")
    } else if VIDEO_EXTS.iter().any(|x| *x == e) {
        Some("video")
    } else if AUDIO_EXTS.iter().any(|x| *x == e) {
        Some("audio")
    } else {
        None
    }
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

/// Build an in-place rename plan. Non-media files in `files` are skipped.
/// Counters are per containing folder (or per folder+day), files sorted by
/// date then original name. Collisions within the run and on disk get a
/// ` (n)` suffix; existing files are never overwritten.
pub fn build_plan(
    root: &Path,
    files: &[PathBuf],
    settings: &QuickSettings,
    date: &DateConfig,
    cancel: &AtomicBool,
    progress: &mut dyn FnMut(usize, usize),
) -> Plan {
    let filter = media_filter(settings.images, settings.videos, settings.audio);
    struct Row {
        path: PathBuf,
        date: Option<ResolvedDate>,
        err: Option<String>,
    }
    let mut rows = Vec::new();
    for (i, f) in files.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        if i % 64 == 0 {
            progress(i, files.len());
        }
        let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if !filter.accepts(&name) {
            continue;
        }
        match std::fs::metadata(f) {
            Ok(meta) => {
                let d = resolve_date(f, Some(&meta), date);
                if d.is_none() {
                    rows.push(Row { path: f.clone(), date: None, err: None });
                } else {
                    rows.push(Row { path: f.clone(), date: d, err: None });
                }
            }
            Err(e) => rows.push(Row { path: f.clone(), date: None, err: Some(format!("Cannot read metadata: {e}")) }),
        }
    }

    // Sort dated files by (date, time, name); undated / errors stay after,
    // in name order, and get no counter.
    let mut dated: Vec<(usize, NaiveDate, NaiveDateTime, String)> = Vec::new();
    for (i, r) in rows.iter().enumerate() {
        if let Some(d) = r.date {
            let name = r.path.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
            dated.push((i, d.date, taken_of(&d), name.to_ascii_lowercase()));
        }
    }
    dated.sort_by(|a, b| a.1.cmp(&b.1).then(a.2.cmp(&b.2)).then(a.3.cmp(&b.3)).then(a.0.cmp(&b.0)));

    // Counter per folder, or per folder+day.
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
        let mut item = PlanItem::new(r.path);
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
        let (stem, ext) = orig_stem_ext(&item.source);
        let kind = media_kind(&ext).unwrap_or("photo");
        let ctx = RenderCtx { taken: taken_of(&date), n, name: &stem, kind, ext: &ext };
        let (new_name, mut warns) = render_filename(&settings.prefix, &settings.template, &ctx);
        item.warnings.append(&mut warns);
        item.new_name = new_name;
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
            // Same path (possibly case-identical). Nothing to do.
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
    progress(files.len(), files.len());
    Plan { root: root.to_path_buf(), items }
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

    fn plan_in(dir: &Path, s: &QuickSettings) -> Plan {
        let filter = media_filter(s.images, s.videos, s.audio);
        let files = crate::scan::scan_filtered(
            dir,
            s.include_subfolders,
            &filter,
            &crate::blacklist::Blacklist { entries: vec![] },
            &AtomicBool::new(false),
            &mut |_, _| {},
        )
        .files;
        build_plan(dir, &files, s, &date_only_modified(), &AtomicBool::new(false), &mut |_, _| {})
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

    #[test]
    fn default_settings_are_opt_in_safe() {
        let s = QuickSettings::default();
        assert!(s.prefix.is_empty());
        assert_eq!(s.template, DEFAULT_TEMPLATE);
        assert_eq!(s.counter, CounterMode::Folder);
        assert!(s.images && s.videos && !s.audio);
        assert!(!s.include_subfolders);
        assert_eq!(s.fallback, Fallback::Modified);
    }
}

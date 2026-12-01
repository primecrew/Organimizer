//! Filename and folder templates for the Game Screenshots tab (3.1.1).
//!
//! Token style matches the Organize tab's folder templates ([`crate::template`]):
//! `{YYYY}`, `{MMMM}`, `{MM}`, `{DD}` and `{/}` for a subfolder. Minutes use
//! `{mm}` so they do not clash with `{MM}` (month). The default filename
//! `{game} {YYYY}{MM}{DD} {n}` produces the same `GameName yyyymmdd nnn.ext`
//! names as 3.1.0. The extension is always appended; it is not a token.
//!
//! A typed `\` in a folder template is treated as `{/}`.

use crate::rename::{MAX_NAME_UTF16, is_reserved_device_name, sanitize_file_name, utf16_len};
use crate::template::{MONTHS, SUBFOLDER, sanitize_component};
use chrono::{Datelike, NaiveDateTime, Timelike};
use regex::Regex;
use std::path::{Path, PathBuf};

/// Default filename template. Must produce `GameName yyyymmdd nnn.ext`.
pub const DEFAULT_FILENAME_TEMPLATE: &str = "{game} {YYYY}{MM}{DD} {n}";

/// Default folder template (Game folder on, Year and Month off).
pub const DEFAULT_FOLDER_TEMPLATE: &str = "{YYYY}_{MM} {game}";

/// Sample used for the live preview under each field (and in the user guide).
pub const EXAMPLE_GAME: &str = "American Truck Simulator";
pub const EXAMPLE_APP_ID: u32 = 270880;
pub const EXAMPLE_EXT: &str = "png";

pub fn example_taken() -> NaiveDateTime {
    NaiveDateTime::parse_from_str("20261121133319", "%Y%m%d%H%M%S").expect("sample timestamp")
}

/// Values substituted into a template.
#[derive(Debug, Clone, Copy)]
pub struct Ctx<'a> {
    pub game: &'a str,
    pub app_id: u32,
    pub taken: NaiveDateTime,
    pub n: u32,
    pub ext: &'a str,
}

impl Ctx<'static> {
    pub fn example() -> Self {
        Ctx { game: EXAMPLE_GAME, app_id: EXAMPLE_APP_ID, taken: example_taken(), n: 1, ext: EXAMPLE_EXT }
    }
}

/// One token or literal run from a template string.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Piece {
    Lit(String),
    Tok(Token),
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Token {
    Game,
    AppId,
    Year4,
    Year2,
    MonthName,
    MonthShort,
    Month2,
    Month1,
    Day2,
    Hour,
    Minute,
    Second,
    /// Per-game counter, padded to `pad` and growing past that width.
    N {
        pad: usize,
    },
    /// Subfolder separator (`{/}`), folder templates only.
    Sep,
}

impl Token {
    pub(crate) fn parse(name: &str) -> Option<Self> {
        Some(match name {
            "game" => Token::Game,
            "appid" => Token::AppId,
            "YYYY" => Token::Year4,
            "YY" => Token::Year2,
            "MMMM" => Token::MonthName,
            "MMM" => Token::MonthShort,
            "MM" => Token::Month2,
            "M" => Token::Month1,
            "DD" => Token::Day2,
            "HH" => Token::Hour,
            "mm" => Token::Minute,
            "ss" | "SS" => Token::Second,
            "/" => Token::Sep,
            "n" => Token::N { pad: 3 },
            other if other.starts_with("n:") => {
                let rest = &other[2..];
                let pad: usize = rest.parse().ok()?;
                if pad == 0 || pad > 18 || rest.chars().any(|c| !c.is_ascii_digit()) {
                    return None;
                }
                Token::N { pad }
            }
            _ => return None,
        })
    }

    fn is_time(&self) -> bool {
        matches!(self, Token::Hour | Token::Minute | Token::Second)
    }

    fn is_n(&self) -> bool {
        matches!(self, Token::N { .. })
    }
}

/// Split a template into literals and known / unknown `{...}` runs.
/// Unknown `{...}` is kept as a literal (including the braces), like Organize.
pub fn tokenize(template: &str) -> (Vec<Piece>, Vec<String>) {
    let mut pieces = Vec::new();
    let mut unknown = Vec::new();
    let mut rest = template;
    while let Some(start) = rest.find('{') {
        if start > 0 {
            pieces.push(Piece::Lit(rest[..start].to_string()));
        }
        let after = &rest[start..];
        match after.find('}') {
            Some(end) => {
                let name = &after[1..end];
                if let Some(tok) = Token::parse(name) {
                    pieces.push(Piece::Tok(tok));
                } else {
                    unknown.push(name.to_string());
                    pieces.push(Piece::Lit(after[..=end].to_string()));
                }
                rest = &after[end + 1..];
            }
            None => {
                unknown.push(String::new());
                pieces.push(Piece::Lit(after.to_string()));
                rest = "";
            }
        }
    }
    if !rest.is_empty() {
        pieces.push(Piece::Lit(rest.to_string()));
    }
    (pieces, unknown)
}

/// Treat `\` as a subfolder separator, same as `{/}`.
pub fn normalize_folder_template(s: &str) -> String {
    s.replace('\\', SUBFOLDER)
}

/// 3.1.0 nested Game / Year / Month folders (INI upgrades and tests).
pub fn legacy_nested_folder_template(game: bool, year: bool, month: bool) -> String {
    let mut parts: Vec<&str> = Vec::new();
    if game {
        parts.push("{game}");
    }
    if year {
        parts.push("{YYYY}");
    }
    if month {
        parts.push("{MMMM} {YYYY}");
    }
    parts.join(SUBFOLDER)
}

/// Folder template for the Game folder / Date prefix checkboxes.
/// Both on (the default) is a single date-sortable folder: `{YYYY}_{MM} {game}`.
pub fn folder_template_from_flags(game: bool, date_prefix: bool) -> String {
    match (date_prefix, game) {
        (true, true) => "{YYYY}_{MM} {game}".to_string(),
        (false, true) => "{game}".to_string(),
        (true, false) => "{YYYY}_{MM}".to_string(),
        (false, false) => String::new(),
    }
}

/// Game folder and Date prefix as expressed by a folder template, when it
/// matches (or is clearly made of) those checkboxes.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub struct FolderFlagState {
    pub game: bool,
    pub date_prefix: bool,
}

/// If the folder template is one of the checkbox layouts (or a single level
/// clearly built from them), return the matching flags. `None` means a custom
/// layout the checkboxes cannot fully express.
pub fn flags_from_folder_template(s: &str) -> Option<FolderFlagState> {
    let n = normalize_folder_template(s.trim());
    for game in [false, true] {
        for date_prefix in [false, true] {
            if folder_template_from_flags(game, date_prefix) == n {
                return Some(FolderFlagState { game, date_prefix });
            }
        }
    }
    let parts: Vec<&str> = n.split(SUBFOLDER).map(str::trim).filter(|p| !p.is_empty()).collect();
    if parts.is_empty() {
        return Some(FolderFlagState { game: false, date_prefix: false });
    }
    if parts.len() == 1 {
        let p = parts[0];
        let date_prefix = p.contains("{YYYY}_{MM}");
        let game = p.contains("{game}");
        if date_prefix || game {
            return Some(FolderFlagState { game, date_prefix });
        }
    }
    None
}

/// Template actually used to name a file: empty becomes the default; if there
/// is no `{n}` and no time token, ` {n}` is appended so names stay unique.
pub fn effective_filename_template(template: &str) -> (String, bool) {
    let t = template.trim();
    if t.is_empty() {
        return (DEFAULT_FILENAME_TEMPLATE.to_string(), false);
    }
    let (pieces, _) = tokenize(t);
    let has_n = pieces.iter().any(|p| matches!(p, Piece::Tok(tok) if tok.is_n()));
    let has_time = pieces.iter().any(|p| matches!(p, Piece::Tok(tok) if tok.is_time()));
    if has_n || has_time { (t.to_string(), false) } else { (format!("{t} {{n}}"), true) }
}

/// `001` … then unpadded once the number grows past the width (`{n:4}` → `0001`, `10000`).
pub fn format_seq(n: u32, pad: usize) -> String {
    let pad = pad.clamp(1, 18);
    format!("{n:0pad$}")
}

fn month_name(taken: NaiveDateTime) -> &'static str {
    MONTHS[(taken.month().saturating_sub(1) as usize).min(11)]
}

fn expand_token(tok: &Token, ctx: &Ctx<'_>) -> String {
    let d = ctx.taken;
    match tok {
        Token::Game => crate::steam::sanitize_game_name(ctx.game),
        Token::AppId => ctx.app_id.to_string(),
        Token::Year4 => format!("{:04}", d.year()),
        Token::Year2 => format!("{:02}", d.year() % 100),
        Token::MonthName => month_name(d).to_string(),
        Token::MonthShort => month_name(d)[..3].to_string(),
        Token::Month2 => format!("{:02}", d.month()),
        Token::Month1 => d.month().to_string(),
        Token::Day2 => format!("{:02}", d.day()),
        Token::Hour => format!("{:02}", d.hour()),
        Token::Minute => format!("{:02}", d.minute()),
        Token::Second => format!("{:02}", d.second()),
        Token::N { pad } => format_seq(ctx.n, *pad),
        Token::Sep => String::new(),
    }
}

fn expand_pieces(pieces: &[Piece], ctx: &Ctx<'_>) -> String {
    let mut out = String::new();
    for p in pieces {
        match p {
            Piece::Lit(s) => out.push_str(s),
            Piece::Tok(Token::Sep) => {}
            Piece::Tok(t) => out.push_str(&expand_token(t, ctx)),
        }
    }
    out
}

/// Windows-illegal in a file or folder *component*: `< > : " / \ | ? *` and
/// control characters (tab, newline, DEL, and other Unicode Cc). A typed `\`
/// in a folder template is a separator and is consumed before this check.
fn disallowed_in_name(c: char) -> bool {
    matches!(c, '<' | '>' | ':' | '"' | '/' | '\\' | '|' | '?' | '*') || c.is_control()
}

fn replace_disallowed(s: &str) -> String {
    s.chars().map(|c| if disallowed_in_name(c) { '_' } else { c }).collect()
}

fn fit_utf16(s: &str, max: usize) -> String {
    if utf16_len(s) <= max {
        return s.to_string();
    }
    let mut st: Vec<char> = s.chars().collect();
    while !st.is_empty() && utf16_len(&st.iter().collect::<String>()) > max {
        st.pop();
    }
    let t: String = st.into_iter().collect();
    let t = t.trim_end_matches(['.', ' ']).trim().to_string();
    if t.is_empty() { "_".into() } else { t }
}

fn sanitize_stem(raw: &str) -> String {
    let cleaned = replace_disallowed(raw.trim());
    let (stem, _) = sanitize_file_name(&cleaned, "", "screenshot");
    let stem = stem.trim_end_matches(['.', ' ']).trim().to_string();
    if stem.is_empty() { "screenshot".into() } else { stem }
}

fn fit_file_name(stem: &str, ext: &str) -> String {
    let name = if ext.is_empty() { stem.to_string() } else { format!("{stem}.{ext}") };
    if utf16_len(&name) <= MAX_NAME_UTF16 {
        return name;
    }
    let budget = MAX_NAME_UTF16.saturating_sub(if ext.is_empty() { 0 } else { utf16_len(ext) + 1 });
    let stem = fit_utf16(stem, budget);
    if ext.is_empty() { stem } else { format!("{stem}.{ext}") }
}

fn ext_of(ext: &str) -> String {
    ext.trim_start_matches('.').to_ascii_lowercase()
}

/// Render a file name (extension included) from a filename template.
pub fn render_filename(template: &str, ctx: &Ctx<'_>) -> String {
    let (eff, _) = effective_filename_template(template);
    let (pieces, _) = tokenize(&eff);
    let stem = sanitize_stem(&expand_pieces(&pieces, ctx));
    let ext = ext_of(ctx.ext);
    fit_file_name(&stem, &ext)
}

/// Destination folder parts (no root), empty if the template has no levels.
pub fn render_folder_parts(template: &str, ctx: &Ctx<'_>) -> Vec<String> {
    let n = normalize_folder_template(template);
    if n.trim().is_empty() {
        return Vec::new();
    }
    let (pieces, _) = tokenize(&n);
    // split on Sep tokens
    let mut levels: Vec<Vec<Piece>> = vec![Vec::new()];
    for p in pieces {
        if matches!(p, Piece::Tok(Token::Sep)) {
            levels.push(Vec::new());
        } else {
            levels.last_mut().unwrap().push(p);
        }
    }
    let parts: Vec<String> = levels
        .into_iter()
        .map(|lev| expand_pieces(&lev, ctx))
        .filter(|s| !s.trim().is_empty())
        .map(|s| {
            let c = sanitize_component(&s);
            let c = if is_reserved_device_name(&c) { format!("{c}_") } else { c };
            fit_utf16(&c, MAX_NAME_UTF16)
        })
        .filter(|s| !s.is_empty())
        .collect();
    parts
}

/// Root + folder-template parts. Rename-only returns the file's current folder.
pub fn dest_dir(
    root: &Path,
    source: &Path,
    rename_only: bool,
    in_place: bool,
    dest: &Path,
    folder_template: &str,
    ctx: &Ctx<'_>,
) -> PathBuf {
    if rename_only {
        return source.parent().unwrap_or(root).to_path_buf();
    }
    let mut dir = if in_place || dest.as_os_str().is_empty() { root.to_path_buf() } else { dest.to_path_buf() };
    for part in render_folder_parts(folder_template, ctx) {
        dir.push(part);
    }
    dir
}

/// Live preview of the filename (with extension).
pub fn filename_example(template: &str) -> String {
    render_filename(template, &Ctx::example())
}

/// Live preview of the folder path, using `\` between levels (Windows style).
pub fn folder_example(template: &str) -> String {
    let parts = render_folder_parts(template, &Ctx::example());
    if parts.is_empty() { "(no subfolder — files go in the destination)".into() } else { parts.join(" \\ ") }
}

/// Extracted fields from an already-renamed file that matches `template`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ParsedOutput {
    pub game: Option<String>,
    pub n: Option<u32>,
    pub ext: String,
}

/// Parse an existing file name against a filename template (extension required).
pub fn parse_filename(template: &str, file_name: &str) -> Option<ParsedOutput> {
    let name = file_name.trim();
    let (stem, ext) = split_ext(name);
    if ext.is_empty() || !crate::steam::is_image_ext(ext) {
        return None;
    }
    let (eff, _) = effective_filename_template(template);
    parse_stem(&eff, stem).map(|mut p| {
        p.ext = ext.to_ascii_lowercase();
        p
    })
}

fn split_ext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 && i + 1 < name.len() => (&name[..i], &name[i + 1..]),
        _ => (name, ""),
    }
}

fn parse_stem(template: &str, stem: &str) -> Option<ParsedOutput> {
    let (pieces, _) = tokenize(template);
    let re = regex_for(&pieces)?;
    let caps = re.captures(stem)?;
    let game = caps.name("game").map(|m| m.as_str().trim().to_string()).filter(|s| !s.is_empty());
    let n = caps.name("n").and_then(|m| m.as_str().parse::<u32>().ok()).filter(|n| *n > 0);
    Some(ParsedOutput { game, n, ext: String::new() })
}

fn regex_for(pieces: &[Piece]) -> Option<Regex> {
    let mut pat = String::from("^");
    let mut saw_n = false;
    let mut saw_game = false;
    for (i, p) in pieces.iter().enumerate() {
        match p {
            Piece::Lit(s) => pat.push_str(&regex::escape(s)),
            Piece::Tok(Token::Sep) => {}
            Piece::Tok(Token::Game) => {
                if saw_game {
                    return None;
                }
                saw_game = true;
                let last = pieces[i + 1..].iter().all(|q| matches!(q, Piece::Tok(Token::Sep)));
                if last {
                    pat.push_str("(?P<game>.+)");
                } else {
                    pat.push_str("(?P<game>.+?)");
                }
            }
            Piece::Tok(Token::N { .. }) => {
                if saw_n {
                    return None;
                }
                saw_n = true;
                pat.push_str(r"(?P<n>\d+)");
            }
            Piece::Tok(Token::AppId) => pat.push_str(r"\d+"),
            Piece::Tok(Token::Year4) => pat.push_str(r"\d{4}"),
            Piece::Tok(Token::Year2 | Token::Month2 | Token::Day2 | Token::Hour | Token::Minute | Token::Second) => {
                pat.push_str(r"\d{2}")
            }
            Piece::Tok(Token::Month1) => pat.push_str(r"\d{1,2}"),
            Piece::Tok(Token::MonthName) => {
                pat.push('(');
                pat.push_str(&MONTHS.join("|"));
                pat.push(')');
            }
            Piece::Tok(Token::MonthShort) => {
                let shorts: Vec<&str> = MONTHS.iter().map(|m| &m[..3]).collect();
                pat.push('(');
                pat.push_str(&shorts.join("|"));
                pat.push(')');
            }
        }
    }
    pat.push('$');
    Regex::new(&pat).ok()
}

/// True if the effective filename template contains a `{n}` / `{n:N}` token.
pub fn has_n_token(template: &str) -> bool {
    let (eff, _) = effective_filename_template(template);
    let (pieces, _) = tokenize(&eff);
    pieces.iter().any(|p| matches!(p, Piece::Tok(tok) if tok.is_n()))
}

/// Highest `n` already used for `game` among files matching `template` in `dirs`.
///
/// If the template has no `{game}`, files in a folder named after the game
/// (when `game` is a path segment) still count; otherwise every matching
/// file shares the counter.
pub fn highest_existing_number(game: &str, dirs: &[&Path], filename_template: &str) -> u32 {
    let key = crate::steam::game_key(game);
    if key.is_empty() {
        return 0;
    }
    let (eff, _) = effective_filename_template(filename_template);
    if !has_n_token(&eff) {
        return 0;
    }
    let has_game = {
        let (pieces, _) = tokenize(&eff);
        pieces.iter().any(|p| matches!(p, Piece::Tok(Token::Game)))
    };
    let mut max = 0u32;
    for d in dirs {
        walk_existing(d, &key, &eff, has_game, &mut max);
    }
    max
}

fn walk_existing(dir: &Path, key: &str, template: &str, has_game: bool, max: &mut u32) {
    let Ok(rd) = std::fs::read_dir(dir) else { return };
    for ent in rd.flatten() {
        let p = ent.path();
        let Ok(meta) = ent.metadata() else { continue };
        if meta.is_dir() {
            if let Some(n) = p.file_name().and_then(|n| n.to_str())
                && (n.starts_with('.') || n.eq_ignore_ascii_case("System Volume Information"))
            {
                continue;
            }
            walk_existing(&p, key, template, has_game, max);
            continue;
        }
        if !meta.is_file() {
            continue;
        }
        let Some(name) = p.file_name().and_then(|n| n.to_str()) else { continue };
        let Some(out) = parse_filename(template, name) else { continue };
        let Some(n) = out.n else { continue };
        let matches_game = if has_game {
            out.game.as_deref().is_some_and(|g| crate::steam::game_key(g) == key)
        } else {
            // no {game} in the name: every matching file shares the counter
            // (they would otherwise collide in the same destination).
            true
        };
        if matches_game {
            *max = (*max).max(n);
        }
    }
}

/// Warnings for the filename template field. Auto-append of `{n}` is a warning,
/// not an error; rendering still uses the effective template.
pub fn check_filename_template(template: &str) -> Vec<String> {
    let mut out = Vec::new();
    let trimmed = template.trim();
    if trimmed.is_empty() {
        out.push(format!("Empty — the default {DEFAULT_FILENAME_TEMPLATE} is used."));
        return out;
    }
    let (pieces, unknown) = tokenize(trimmed);
    for u in &unknown {
        if u.is_empty() {
            out.push("“{” without a closing “}” is kept as text.".into());
        } else {
            out.push(format!("{{{u}}} is not a token and is kept as text."));
        }
    }
    let has_n = pieces.iter().any(|p| matches!(p, Piece::Tok(tok) if tok.is_n()));
    let has_time = pieces.iter().any(|p| matches!(p, Piece::Tok(tok) if tok.is_time()));
    if !has_n && !has_time {
        out.push("No {n} or time token ({HH}, {mm}, {ss}) — {n} is appended so names stay unique.".into());
    }
    let n_count = pieces.iter().filter(|p| matches!(p, Piece::Tok(tok) if tok.is_n())).count();
    if n_count > 1 {
        out.push("More than one {n} token — only one counter is supported.".into());
    }
    let game_count = pieces.iter().filter(|p| matches!(p, Piece::Tok(Token::Game))).count();
    if game_count > 1 {
        out.push("More than one {game} token — kept, but existing files may not parse.".into());
    }
    // illegal characters in literals (filename, not folder)
    let mut bad: Vec<char> = Vec::new();
    for p in &pieces {
        if let Piece::Lit(s) = p {
            for c in s.chars() {
                if disallowed_in_name(c) && !bad.contains(&c) {
                    bad.push(c);
                }
            }
        }
    }
    if !bad.is_empty() {
        let list: Vec<String> =
            bad.iter().map(|c| if c.is_control() { "control character".into() } else { format!("“{c}”") }).collect();
        out.push(format!("{} not allowed in Windows file names — replaced with “_”.", list.join(" ")));
    }
    let (eff, _) = effective_filename_template(trimmed);
    let (pcs, _) = tokenize(&eff);
    let raw = expand_pieces(&pcs, &Ctx::example());
    if raw != raw.trim() || raw.trim_end().ends_with('.') || raw.ends_with(' ') {
        out.push("Leading/trailing spaces and trailing dots are removed (Windows rule).".into());
    }
    if is_reserved_device_name(raw.trim()) {
        out.push("A Windows device name (CON, NUL, COM1 …) gets a “_” appended.".into());
    }
    let sample = render_filename(trimmed, &Ctx::example());
    let naive = {
        let stem = replace_disallowed(raw.trim());
        if stem.is_empty() { sample.clone() } else { format!("{stem}.png") }
    };
    if utf16_len(&naive) > MAX_NAME_UTF16 {
        out.push(format!("A file name longer than {MAX_NAME_UTF16} characters is shortened."));
    }
    let (stem, _) = split_ext(&sample);
    if (stem.is_empty() || (stem == "screenshot" && !trimmed.to_ascii_lowercase().contains("screenshot")))
        && raw.trim().is_empty()
    {
        out.push("This template produces an empty name.".into());
    }
    out
}

/// Warnings for the folder template field.
pub fn check_folder_template(template: &str) -> Vec<String> {
    let mut out = Vec::new();
    let n = normalize_folder_template(template);
    if n.trim().is_empty() {
        // empty = no subfolders, which is valid (all folder checkboxes off)
        return out;
    }
    let (pieces, unknown) = tokenize(&n);
    for u in &unknown {
        if u.is_empty() {
            out.push("“{” without a closing “}” is kept as text.".into());
        } else {
            out.push(format!("{{{u}}} is not a token and is kept as text."));
        }
    }
    if pieces.iter().any(|p| matches!(p, Piece::Tok(tok) if tok.is_n())) {
        out.push("{n} in a folder name would put each file in a different folder.".into());
    }
    let mut bad: Vec<char> = Vec::new();
    for p in &pieces {
        if let Piece::Lit(s) = p {
            for c in s.chars() {
                // `\` has already been turned into {/}; a leftover / is illegal
                if disallowed_in_name(c) && !bad.contains(&c) {
                    bad.push(c);
                }
            }
        }
    }
    if !bad.is_empty() {
        let list: Vec<String> =
            bad.iter().map(|c| if c.is_control() { "control character".into() } else { format!("“{c}”") }).collect();
        let mut msg = format!("{} not allowed in Windows folder names — replaced with “_”.", list.join(" "));
        if bad.contains(&'/') {
            msg.push_str(" Use {/} or \\ for a subfolder.");
        }
        out.push(msg);
    }
    // trailing dots/spaces in expanded parts (before sanitize)
    let parts_raw: Vec<String> = {
        let mut levels: Vec<Vec<Piece>> = vec![Vec::new()];
        for p in pieces.clone() {
            if matches!(p, Piece::Tok(Token::Sep)) {
                levels.push(Vec::new());
            } else {
                levels.last_mut().unwrap().push(p);
            }
        }
        levels.into_iter().map(|lev| expand_pieces(&lev, &Ctx::example())).filter(|s| !s.trim().is_empty()).collect()
    };
    if parts_raw.iter().any(|e| e != e.trim() || e.trim_end().ends_with('.') || e.ends_with(' ')) {
        out.push("Leading/trailing spaces and trailing dots are removed (Windows rule).".into());
    }
    if parts_raw.iter().any(|e| is_reserved_device_name(e.trim())) {
        out.push("A Windows device name (CON, NUL, COM1 …) gets a “_” appended.".into());
    }
    if parts_raw.iter().any(|e| utf16_len(&replace_disallowed(e)) > MAX_NAME_UTF16) {
        out.push(format!("A folder name longer than {MAX_NAME_UTF16} characters is shortened."));
    }
    let parts = render_folder_parts(&n, &Ctx::example());
    if parts.len() > 4 {
        out.push("More than 4 folder levels — is that intended?".into());
    }
    out
}

/// Token legend shown under the filename field.
pub const FILENAME_TOKEN_LEGEND: &str = "{game}  {appid}  {YYYY} 2026  {MM} 11  {DD} 21  {MMMM} November  {HH}:{mm}:{ss}  {n} 001  {n:4} 0001  · extension is added automatically";

/// Token legend shown under the folder field.
pub const FOLDER_TOKEN_LEGEND: &str = "{YYYY}_{MM} {game}  {/} or \\ between folder levels";

#[cfg(test)]
mod tests {
    use super::*;
    use chrono::NaiveDate;
    use std::fs;

    fn ctx<'a>(game: &'a str, taken: &'a str, n: u32, ext: &'a str) -> Ctx<'a> {
        Ctx { game, app_id: 570, taken: NaiveDateTime::parse_from_str(taken, "%Y%m%d%H%M%S").unwrap(), n, ext }
    }

    #[test]
    fn default_filename_matches_3_1_0_output() {
        let c = ctx("American Truck Simulator", "20261121133319", 7, "PNG");
        assert_eq!(render_filename(DEFAULT_FILENAME_TEMPLATE, &c), "American Truck Simulator 20261121 007.png");
        assert_eq!(render_filename("", &c), "American Truck Simulator 20261121 007.png");
        let o = parse_filename(DEFAULT_FILENAME_TEMPLATE, "American Truck Simulator 20261121 007.png").unwrap();
        assert_eq!(o.game.as_deref(), Some("American Truck Simulator"));
        assert_eq!(o.n, Some(7));
        assert_eq!(o.ext, "png");
        let o = parse_filename(DEFAULT_FILENAME_TEMPLATE, "Call of Duty 2024 20261121 1000.JPEG").unwrap();
        assert_eq!(o.game.as_deref(), Some("Call of Duty 2024"));
        assert_eq!(o.n, Some(1000));
        assert!(parse_filename(DEFAULT_FILENAME_TEMPLATE, "270880_20261121133319_1.png").is_none());
    }

    #[test]
    fn format_seq_padding_grows_past_width() {
        assert_eq!(format_seq(1, 3), "001");
        assert_eq!(format_seq(999, 3), "999");
        assert_eq!(format_seq(1000, 3), "1000");
        assert_eq!(format_seq(1, 4), "0001");
        assert_eq!(format_seq(99, 4), "0099");
        assert_eq!(format_seq(10000, 4), "10000");
    }

    #[test]
    fn custom_tokens_and_n_padding() {
        let c = ctx("Dota 2", "20261005120000", 12, "png");
        assert_eq!(render_filename("{game} {n:4}", &c), "Dota 2 0012.png");
        assert_eq!(render_filename("{appid}_{YYYY}-{MM}-{DD}_{HH}{mm}{ss}_{n}", &c), "570_2026-10-05_120000_012.png");
        assert_eq!(render_filename("{game} {MMMM} {YYYY} {n}", &c), "Dota 2 October 2026 012.png");
        let o = parse_filename("{game} {n:4}", "Dota 2 0012.png").unwrap();
        assert_eq!(o.game.as_deref(), Some("Dota 2"));
        assert_eq!(o.n, Some(12));
        let o = parse_filename("{game} {n:4}", "Dota 2 10000.png").unwrap();
        assert_eq!(o.n, Some(10000));
    }

    #[test]
    fn mm_is_minutes_not_month() {
        let taken = NaiveDate::from_ymd_opt(2026, 3, 5).unwrap().and_hms_opt(13, 7, 9).unwrap();
        let c = Ctx { game: "X", app_id: 1, taken, n: 1, ext: "png" };
        assert_eq!(render_filename("{YYYY}{MM}{DD} {HH}{mm}{ss} {n}", &c), "20260305 130709 001.png");
        assert_eq!(render_filename("{MMMM} {mm} {n}", &c), "March 07 001.png");
    }

    #[test]
    fn folder_flags_roundtrip_and_backslash() {
        assert_eq!(DEFAULT_FOLDER_TEMPLATE, "{YYYY}_{MM} {game}");
        assert_eq!(folder_template_from_flags(true, true), "{YYYY}_{MM} {game}");
        assert_eq!(folder_template_from_flags(true, false), "{game}");
        assert_eq!(folder_template_from_flags(false, true), "{YYYY}_{MM}");
        assert_eq!(folder_template_from_flags(false, false), "");
        assert_eq!(
            flags_from_folder_template("{YYYY}_{MM} {game}"),
            Some(FolderFlagState { game: true, date_prefix: true })
        );
        assert_eq!(flags_from_folder_template("{game}"), Some(FolderFlagState { game: true, date_prefix: false }));
        assert_eq!(flags_from_folder_template("{YYYY}_{MM}"), Some(FolderFlagState { game: false, date_prefix: true }));
        assert_eq!(flags_from_folder_template(""), Some(FolderFlagState { game: false, date_prefix: false }));
        // Nested 3.1.0 layouts are custom now (type them, or use the template box).
        assert!(flags_from_folder_template(r"{game}\{YYYY}\{MMMM} {YYYY}").is_none());
        assert!(flags_from_folder_template("{appid}{/}{game}").is_none());
        assert_eq!(
            flags_from_folder_template("{YYYY}_{MM} {game} extra"),
            Some(FolderFlagState { game: true, date_prefix: true })
        );
        assert_eq!(legacy_nested_folder_template(true, true, true), "{game}{/}{YYYY}{/}{MMMM} {YYYY}");
        let c = Ctx::example();
        let parts = render_folder_parts(r"{game}\{YYYY}\{MMMM} {YYYY}", &c);
        assert_eq!(parts, vec!["American Truck Simulator", "2026", "November 2026"]);
        assert_eq!(folder_example("{YYYY}_{MM} {game}"), "2026_11 American Truck Simulator");
        assert_eq!(folder_example("{game}"), "American Truck Simulator");
        assert_eq!(folder_example(r"{game}\{YYYY}\{MMMM} {YYYY}"), "American Truck Simulator \\ 2026 \\ November 2026");
    }

    #[test]
    fn auto_append_n_and_validation() {
        let (eff, appended) = effective_filename_template("{game} {YYYY}");
        assert_eq!(eff, "{game} {YYYY} {n}");
        assert!(appended);
        let c = ctx("Dota 2", "20261005120000", 3, "png");
        assert_eq!(render_filename("{game} {YYYY}", &c), "Dota 2 2026 003.png");
        let warns = check_filename_template("{game} {YYYY}");
        assert!(warns.iter().any(|w| w.contains("{n}")));
        assert!(check_filename_template("{game} {FOO} {n}").iter().any(|w| w.contains("{FOO}")));
        assert!(check_filename_template("{game}/{n}").iter().any(|w| w.contains("“/”")));
        assert!(check_filename_template("").iter().any(|w| w.contains("default")));
        // time token is enough: no auto-append
        let (eff, appended) = effective_filename_template("{game} {HH}{mm}{ss}");
        assert_eq!(eff, "{game} {HH}{mm}{ss}");
        assert!(!appended);
        assert!(check_filename_template("{game} {HH}{mm}{ss}").is_empty());
        assert!(check_folder_template(r"{game}\{YYYY}").is_empty());
        assert!(check_folder_template("{game}/{YYYY}").iter().any(|w| w.contains("{/}")));
    }

    #[test]
    fn counter_continues_with_custom_template() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        fs::write(root.join("Dota 2 0007.png"), b"x").unwrap();
        fs::write(root.join("Dota 2 0008.png"), b"x").unwrap();
        fs::write(root.join("American Truck Simulator 0003.png"), b"x").unwrap();
        fs::write(root.join("notes.txt"), b"x").unwrap();
        let n = highest_existing_number("Dota 2", &[root], "{game} {n:4}");
        assert_eq!(n, 8);
        let n = highest_existing_number("American Truck Simulator", &[root], "{game} {n:4}");
        assert_eq!(n, 3);
        // default template still sees 3.1.0 names
        fs::write(root.join("Dota 2 20261005 015.png"), b"x").unwrap();
        assert_eq!(highest_existing_number("Dota 2", &[root], DEFAULT_FILENAME_TEMPLATE), 15);
    }

    #[test]
    fn sanitize_literals_and_game() {
        let c = ctx("Foo:Bar", "20261121133319", 1, "png");
        assert_eq!(render_filename("{game} {n}", &c), "Foo_Bar 001.png");
        let parts = render_folder_parts(r"{game}\CON", &c);
        assert_eq!(parts[0], "Foo_Bar");
        assert_eq!(parts[1], "CON_");
    }

    #[test]
    fn filename_example_is_the_3_1_0_default() {
        assert_eq!(filename_example(DEFAULT_FILENAME_TEMPLATE), "American Truck Simulator 20261121 001.png");
        assert_eq!(filename_example("{game} {n:4}"), "American Truck Simulator 0001.png");
    }

    #[test]
    fn character_checks_match_documented_rules() {
        let c = ctx("Game", "20261121133319", 1, "png");
        assert_eq!(render_filename("a:b {n}", &c), "a_b 001.png");
        assert_eq!(render_filename(r"a/b\c {n}", &c), "a_b_c 001.png");
        assert_eq!(render_filename("a*b?c {n}", &c), "a_b_c 001.png");
        assert_eq!(render_filename("a<>\"| {n}", &c), "a____ 001.png");
        assert_eq!(render_filename("a\tb {n}", &c), "a_b 001.png");
        // trailing dots/spaces are stripped from the stem; the extension is then added
        assert_eq!(render_filename("Game {n}...", &c), "Game 001.png");
        // folder: `\` separates levels; `/` and `:` are replaced
        assert_eq!(render_folder_parts(r"{game}\sub:dir", &c), vec!["Game".to_string(), "sub_dir".into()]);
        assert_eq!(render_folder_parts("{game}{/}sub/dir", &c), vec!["Game".to_string(), "sub_dir".into()]);
        assert_eq!(render_folder_parts("CON", &c), vec!["CON_".to_string()]);
        assert_eq!(render_folder_parts("NUL", &c), vec!["NUL_".to_string()]);
        assert_eq!(render_folder_parts("COM1", &c), vec!["COM1_".to_string()]);
        assert_eq!(render_folder_parts("LPT1", &c), vec!["LPT1_".to_string()]);
        assert_eq!(render_folder_parts("COM0", &c), vec!["COM0_".to_string()]);
        assert_eq!(render_folder_parts("Name. ", &c), vec!["Name".to_string()]);
        // validation wording (quoted in the packaged help)
        let w = check_filename_template("a:b {n}");
        assert!(w.iter().any(|m| m.contains("“:”") && m.contains("replaced with “_”")), "{w:?}");
        let w = check_filename_template("{game} {YYYY}");
        assert!(w.iter().any(|m| m.contains("No {n} or time token")), "{w:?}");
        let w = check_filename_template("Game {n}...");
        assert!(w.iter().any(|m| m.contains("trailing")), "{w:?}");
        let w = check_folder_template("Game/Year");
        assert!(w.iter().any(|m| m.contains("“/”") && m.contains("{/}")), "{w:?}");
        let w = check_folder_template("Game:Year");
        assert!(w.iter().any(|m| m.contains("“:”") && m.contains("replaced with “_”")), "{w:?}");
        let w = check_folder_template("CON");
        assert!(w.iter().any(|m| m.contains("device name")), "{w:?}");
        let w = check_folder_template("Name. ");
        assert!(w.iter().any(|m| m.contains("trailing")), "{w:?}");
        // long file name (stem + .png) is shortened to 255 UTF-16 units
        let long_t = format!("{} {{n}}", "x".repeat(300));
        let rendered = render_filename(&long_t, &c);
        assert_eq!(utf16_len(&rendered), MAX_NAME_UTF16);
        assert!(rendered.ends_with(".png"));
        let w = check_filename_template(&long_t);
        assert!(w.iter().any(|m| m.contains("255") && m.contains("shortened")), "{w:?}");
        let long_f = "y".repeat(300);
        let parts = render_folder_parts(&long_f, &c);
        assert_eq!(parts.len(), 1);
        assert_eq!(utf16_len(&parts[0]), MAX_NAME_UTF16);
        let w = check_folder_template(&long_f);
        assert!(w.iter().any(|m| m.contains("255") && m.contains("shortened")), "{w:?}");
    }
}

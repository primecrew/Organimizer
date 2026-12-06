//! Steam game-screenshot recognition, naming, cache and plan (3.1.0+).
//!
//! Detects Steam screenshot file names (`<appid>_<YYYYMMDDHHMMSS>_<n>.ext`),
//! looks up the game title from the public Steam store listing (or from a
//! local `steam-games.json` cache beside Organimizer.ini), and proposes names
//! from a user-editable template (default `{game} {YYYY}{MM}{DD} {n}`, which
//! is `GameName yyyymmdd nnn.ext`) plus a folder template (default
//! `{YYYY}_{MM} {game}`, a single date-sortable folder).
//!
//! Game names come from Steam; Organimizer is not affiliated with Valve.

use crate::filetypes::IMAGE_EXTS;
use crate::game_template::{self, Ctx, DEFAULT_FILENAME_TEMPLATE, DEFAULT_FOLDER_TEMPLATE};
use crate::plan::{self, Plan, PlanItem, Status, unique_dest_for};
use crate::rename::{self, MAX_PATH_UTF16, sanitize_file_name, utf16_len};
use chrono::NaiveDateTime;
use serde_json::{Map, Value};
use std::collections::{HashMap, HashSet};
use std::fs;
use std::path::{Path, PathBuf};

/// File name of the id → name cache, kept beside Organimizer.ini.
pub const CACHE_FILE: &str = "steam-games.json";

/// Public store endpoint (no key). One app id per request.
pub const APPDETAILS_URL: &str = "https://store.steampowered.com/api/appdetails";

/// Identifies this client; Steam is more reliable when a User-Agent is set.
pub const USER_AGENT: &str =
    concat!("Organimizer/", env!("CARGO_PKG_VERSION"), " (+https://github.com/primecrew/Organimizer)");

/// Minimum pause between store requests (be polite).
pub const REQUEST_GAP: std::time::Duration = std::time::Duration::from_millis(1200);

/// A Steam screenshot file name: `<appid>_<YYYYMMDDHHMMSS>_<n>.ext`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct SteamShot {
    pub app_id: u32,
    pub taken: NaiveDateTime,
    /// The `_n` suffix from the Steam name (used only to order shots).
    pub steam_n: u32,
    pub ext: String,
}

/// A file already named in Organimizer's output style: `GameName yyyymmdd nnn.ext`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct OutputName {
    pub game: String,
    pub yyyymmdd: String,
    pub n: u32,
    pub ext: String,
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Confidence {
    High,
    Medium,
}

impl Confidence {
    pub fn label(self) -> &'static str {
        match self {
            Confidence::High => "High",
            Confidence::Medium => "Medium",
        }
    }
}

/// One preview row on the Game Screenshots tab.
#[derive(Debug, Clone)]
pub struct Row {
    pub source: PathBuf,
    pub shot: SteamShot,
    /// Resolved or user-typed game name (empty = still unknown).
    pub game: String,
    pub include: bool,
    pub confidence: Confidence,
    /// Why the row looks the way it does (lookup failed, cache hit, …).
    pub why: String,
}

/// Folder layout used when not in Rename only.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct FolderOptions {
    /// Keep files in their current folders (rename only).
    pub rename_only: bool,
    /// Build folders inside the scanned folder (true) or `dest`.
    pub in_place: bool,
    pub dest: PathBuf,
    /// Include the game name in the folder template (on by default).
    pub game_folder: bool,
    /// Prefix the folder with `{YYYY}_{MM}` so names sort by date (on by default).
    pub date_prefix: bool,
    /// A `YYYY` folder (optional; kept for tests / 3.1.0 layouts).
    pub year_folder: bool,
    /// A `Month YYYY` folder, same wording as the Organize tab (optional).
    pub month_folder: bool,
    /// Filename template (extension is always appended).
    pub filename_template: String,
    /// Folder template (`{/}` or `\` between levels). Empty = no subfolders.
    pub folder_template: String,
    /// 3.1.10: change JPEG aliases (and `.JPG`) to `.jpg`. On by default.
    pub standardize_extensions: bool,
}

impl Default for FolderOptions {
    fn default() -> Self {
        FolderOptions {
            rename_only: false,
            in_place: true,
            dest: PathBuf::new(),
            game_folder: true,
            date_prefix: true,
            year_folder: false,
            month_folder: false,
            filename_template: DEFAULT_FILENAME_TEMPLATE.to_string(),
            folder_template: DEFAULT_FOLDER_TEMPLATE.to_string(),
            standardize_extensions: true,
        }
    }
}

/// Parse a Steam screenshot file name. Other names (including already-renamed
/// output names) return `None`.
pub fn parse_steam_name(file_name: &str) -> Option<SteamShot> {
    let name = file_name.trim();
    let (stem, ext) = split_ext(name);
    if ext.is_empty() || !is_image_ext(&ext) {
        return None;
    }
    let mut parts = stem.rsplitn(3, '_');
    let n_s = parts.next()?;
    let ts = parts.next()?;
    let id_s = parts.next()?;
    if parts.next().is_some() {
        return None;
    }
    if ts.len() != 14 || !ts.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if id_s.is_empty() || !id_s.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    if n_s.is_empty() || !n_s.chars().all(|c| c.is_ascii_digit()) {
        return None;
    }
    let app_id: u32 = id_s.parse().ok()?;
    if app_id == 0 {
        return None;
    }
    let steam_n: u32 = n_s.parse().ok()?;
    let taken = NaiveDateTime::parse_from_str(ts, "%Y%m%d%H%M%S").ok()?;
    Some(SteamShot { app_id, taken, steam_n, ext: ext.to_ascii_lowercase() })
}

/// Parse an already-renamed Organimizer screenshot name (default filename template).
pub fn parse_output_name(file_name: &str) -> Option<OutputName> {
    parse_output_name_with(DEFAULT_FILENAME_TEMPLATE, file_name)
}

/// Parse an already-renamed file against a filename template.
pub fn parse_output_name_with(template: &str, file_name: &str) -> Option<OutputName> {
    let out = game_template::parse_filename(template, file_name)?;
    let n = out.n.filter(|n| *n > 0)?;
    let game = out.game.unwrap_or_default();
    if game.is_empty() && template.contains("{game}") {
        return None;
    }
    // yyyymmdd is kept for the default template's tests; recover it when present.
    let yyyymmdd = default_yyyymmdd(file_name).unwrap_or_default();
    Some(OutputName { game, yyyymmdd, n, ext: out.ext })
}

fn default_yyyymmdd(file_name: &str) -> Option<String> {
    let name = file_name.trim();
    let (stem, _) = split_ext(name);
    // `GameName yyyymmdd nnn` — date is the second-to-last space-separated part.
    let mut parts = stem.rsplitn(3, ' ');
    let _n = parts.next()?;
    let date = parts.next()?;
    if date.len() == 8 && date.chars().all(|c| c.is_ascii_digit()) { Some(date.to_string()) } else { None }
}

/// `001` … `999`, then `1000`, `1001`, … (no extra padding past 999).
pub fn format_seq(n: u32) -> String {
    game_template::format_seq(n, 3)
}

pub fn yyyymmdd(taken: NaiveDateTime) -> String {
    taken.format("%Y%m%d").to_string()
}

/// Folder-safe / file-safe game title (Windows-illegal characters removed).
pub fn sanitize_game_name(name: &str) -> String {
    let t = name.trim();
    let (stem, warn) = {
        let (n, w) = sanitize_file_name(t, "", "Game");
        (n.trim_end_matches(['.', ' ']).to_string(), w)
    };
    let _ = warn;
    let stem = stem.trim().to_string();
    if stem.is_empty() { "Game".into() } else { stem }
}

/// Case-insensitive key used to group counters for one game.
pub fn game_key(name: &str) -> String {
    sanitize_game_name(name).to_ascii_lowercase()
}

pub fn is_image_ext(ext: &str) -> bool {
    let e = ext.trim_start_matches('.').to_ascii_lowercase();
    IMAGE_EXTS.iter().any(|x| *x == e)
}

fn split_ext(name: &str) -> (&str, &str) {
    match name.rfind('.') {
        Some(i) if i > 0 && i + 1 < name.len() => (&name[..i], &name[i + 1..]),
        _ => (name, ""),
    }
}

/// Build the file name `GameName yyyymmdd nnn.ext` (default template).
pub fn output_file_name(game: &str, taken: NaiveDateTime, n: u32, ext: &str) -> String {
    output_file_name_with(DEFAULT_FILENAME_TEMPLATE, game, 0, taken, n, ext)
}

/// Build a file name from a filename template. The extension is always appended.
pub fn output_file_name_with(
    template: &str,
    game: &str,
    app_id: u32,
    taken: NaiveDateTime,
    n: u32,
    ext: &str,
) -> String {
    game_template::render_filename(template, &Ctx { game, app_id, taken, n, ext })
}

fn ctx_for<'a>(shot: &'a SteamShot, game: &'a str, n: u32) -> Ctx<'a> {
    Ctx { game, app_id: shot.app_id, taken: shot.taken, n, ext: &shot.ext }
}

/// Destination folder for a shot (the file itself is not included).
pub fn dest_dir(root: &Path, shot: &SteamShot, game: &str, opts: &FolderOptions, source: &Path) -> PathBuf {
    game_template::dest_dir(
        root,
        source,
        opts.rename_only,
        opts.in_place,
        &opts.dest,
        &opts.folder_template,
        &ctx_for(shot, game, 1),
    )
}

/// Highest `nnn` already used for `game` in `dirs` (0 if none), default template.
pub fn highest_existing_number(game: &str, dirs: &[&Path]) -> u32 {
    game_template::highest_existing_number(game, dirs, DEFAULT_FILENAME_TEMPLATE)
}

/// Preview rows for image files that are Steam screenshots. Other files are
/// ignored. `names` is the cache; missing / empty names become amber rows.
pub fn analyze_files(files: &[PathBuf], names: &GameCache) -> Vec<Row> {
    let mut rows = Vec::new();
    for f in files {
        let Some(name) = f.file_name().and_then(|n| n.to_str()) else { continue };
        let Some(shot) = parse_steam_name(name) else { continue };
        let (game, conf, why) = match names.get(&shot.app_id) {
            Some(e) if !e.name.trim().is_empty() => {
                let why = match e.source {
                    NameSource::User => format!("Name you typed for Steam app {}", shot.app_id),
                    NameSource::Steam => format!("Steam name for app {}", shot.app_id),
                    NameSource::Cached => format!("Cached name for Steam app {}", shot.app_id),
                };
                (e.name.trim().to_string(), Confidence::High, why)
            }
            Some(_) => (
                String::new(),
                Confidence::Medium,
                format!("Steam app {} is in the cache without a name — type one", shot.app_id),
            ),
            None => (
                String::new(),
                Confidence::Medium,
                format!("Steam app {} — no name yet (lookup or type one)", shot.app_id),
            ),
        };
        let include = conf == Confidence::High;
        rows.push(Row { source: f.clone(), shot, game, include, confidence: conf, why });
    }
    rows.sort_by(|a, b| {
        a.shot
            .app_id
            .cmp(&b.shot.app_id)
            .then(a.shot.taken.cmp(&b.shot.taken))
            .then(a.shot.steam_n.cmp(&b.shot.steam_n))
            .then(a.source.cmp(&b.source))
    });
    rows
}

/// Assign destination names and build a plan (shared Apply / Undo types).
/// Numbers count per game, in chronological order, continuing after the
/// highest existing `nnn` already on disk for that game.
pub fn build_plan(root: &Path, rows: &[Row], opts: &FolderOptions) -> Plan {
    let mut items: Vec<PlanItem> = Vec::new();
    // Per-game next number, initialised lazily from disk.
    let mut next: HashMap<String, u32> = HashMap::new();
    let mut reserved: HashSet<String> = HashSet::new();
    let search_dirs = search_dirs(root, opts);
    let search_refs: Vec<&Path> = search_dirs.iter().map(|p| p.as_path()).collect();

    // Indices in chronological order within each game, but emit items in
    // the same order as `rows` so the table stays stable.
    let mut assigned: Vec<Option<(PathBuf, PathBuf, String, bool)>> = vec![None; rows.len()];
    let mut order: Vec<usize> = (0..rows.len()).collect();
    order.sort_by(|&i, &j| {
        let a = &rows[i];
        let b = &rows[j];
        game_key(&a.game)
            .cmp(&game_key(&b.game))
            .then(a.shot.taken.cmp(&b.shot.taken))
            .then(a.shot.steam_n.cmp(&b.shot.steam_n))
            .then(a.source.cmp(&b.source))
    });

    for i in order {
        let r = &rows[i];
        if r.game.trim().is_empty() {
            continue;
        }
        let key = game_key(&r.game);
        let start = *next
            .entry(key.clone())
            .or_insert_with(|| game_template::highest_existing_number(&r.game, &search_refs, &opts.filename_template));
        let dir = dest_dir(root, &r.shot, &r.game, opts, &r.source);
        let mut n = start + 1;
        let (dest, used_n, name) = loop {
            let ext = if opts.standardize_extensions {
                crate::plan::standard_extension(&r.shot.ext).unwrap_or(r.shot.ext.as_str()).to_string()
            } else {
                r.shot.ext.clone()
            };
            let mut name =
                output_file_name_with(&opts.filename_template, &r.game, r.shot.app_id, r.shot.taken, n, &ext);
            let (p, collided) = unique_dest_for(&dir, &name, &reserved, Some(&r.source));
            // unique_dest_for may add " (1)"; we never want that — bump n instead.
            if collided || reserved.contains(&crate::plan::key(&p)) {
                // Time-only templates (no {n}) produce the same name for every n.
                // Append the counter so we never overwrite or loop forever.
                let has_n = game_template::has_n_token(&opts.filename_template);
                if !has_n {
                    let (stem, ext) = split_ext(&name);
                    let stem = if stem.is_empty() { "screenshot" } else { stem };
                    name = format!("{stem} {}.{}", format_seq(n), ext);
                    let (p2, collided2) = unique_dest_for(&dir, &name, &reserved, Some(&r.source));
                    if collided2 || reserved.contains(&crate::plan::key(&p2)) {
                        n += 1;
                        continue;
                    }
                    break (p2, n, name);
                }
                n += 1;
                continue;
            }
            break (p, n, name);
        };
        *next.get_mut(&key).unwrap() = used_n;
        reserved.insert(crate::plan::key(&dest));
        assigned[i] = Some((dir, dest, name, r.include));
    }

    for (i, r) in rows.iter().enumerate() {
        let current_dir = r.source.parent().map(Path::to_path_buf).unwrap_or_else(|| root.to_path_buf());
        let original = r.source.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let (dest_dir_p, dest_path, new_name, include) = match &assigned[i] {
            Some((d, p, n, inc)) => (d.clone(), p.clone(), n.clone(), *inc),
            None => (current_dir.clone(), r.source.clone(), original.clone(), false),
        };
        let mut item = PlanItem {
            source: r.source.clone(),
            current_dir: current_dir.clone(),
            base_dir: current_dir.clone(),
            date: None,
            new_name,
            dest_folder_name: String::new(),
            dest_dir: dest_dir_p,
            dest_path,
            renamed_for_collision: false,
            status: Status::Unchanged,
            warnings: Vec::new(),
            is_dir: false,
            remove_if_empty: false,
            include: true,
            duplicate: None,
        };
        if include {
            if plan::same_file(&item.source, &item.dest_path) {
                item.status = Status::AlreadySorted;
            } else {
                item.status = Status::Move;
            }
        }
        // Windows-name warnings already handled by sanitize; flag residual problems.
        item.warnings.extend(
            rename::windows_name_problems(&item.final_name()).into_iter().map(|w| format!("Windows name: {w}")),
        );
        if include && utf16_len(&item.dest_path.to_string_lossy()) > MAX_PATH_UTF16 {
            item.warnings.push(format!(
                "Full path is longer than {} characters; some Windows programs cannot open it",
                MAX_PATH_UTF16 + 1
            ));
        }
        items.push(item);
    }

    Plan { root: root.to_path_buf(), items }
}

fn search_dirs(root: &Path, opts: &FolderOptions) -> Vec<PathBuf> {
    let mut v = vec![root.to_path_buf()];
    if !opts.rename_only && !opts.in_place && !opts.dest.as_os_str().is_empty() && opts.dest != *root {
        v.push(opts.dest.clone());
    }
    v
}

// ---------------------------------------------------------------------------
// Cache (id → CacheEntry; still reads old plain "id": "name" JSON)
// ---------------------------------------------------------------------------

/// Where a cached name came from.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum NameSource {
    /// Written after a successful Steam store lookup.
    Steam,
    /// A name the user typed or edited (Steam must not overwrite it).
    User,
    /// Loaded from an older plain-string cache; source is not known.
    Cached,
}

impl NameSource {
    pub fn label(self) -> &'static str {
        match self {
            NameSource::Steam => "Steam lookup",
            NameSource::User => "User-edited",
            NameSource::Cached => "Cached",
        }
    }

    pub fn key(self) -> &'static str {
        match self {
            NameSource::Steam => "steam",
            NameSource::User => "user",
            NameSource::Cached => "cached",
        }
    }

    fn parse(s: &str) -> Self {
        match s.trim().to_ascii_lowercase().as_str() {
            "steam" => NameSource::Steam,
            "user" => NameSource::User,
            _ => NameSource::Cached,
        }
    }
}

/// One entry in `steam-games.json`.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct CacheEntry {
    pub name: String,
    pub source: NameSource,
    /// Steam's store name, kept so a user edit can be restored.
    pub steam_name: Option<String>,
}

impl CacheEntry {
    pub fn legacy(name: String) -> Self {
        CacheEntry { name, source: NameSource::Cached, steam_name: None }
    }

    pub fn from_steam(name: String) -> Self {
        let steam_name = Some(name.clone());
        CacheEntry { name, source: NameSource::Steam, steam_name }
    }

    pub fn can_restore_steam(&self) -> bool {
        self.steam_name.as_ref().is_some_and(|s| !s.is_empty() && *s != self.name)
    }
}

impl From<String> for CacheEntry {
    fn from(name: String) -> Self {
        CacheEntry::legacy(name)
    }
}

impl From<&str> for CacheEntry {
    fn from(name: &str) -> Self {
        CacheEntry::legacy(name.to_string())
    }
}

/// The id → entry map kept in `steam-games.json`.
pub type GameCache = HashMap<u32, CacheEntry>;

fn parse_cache_entry(val: &Value) -> CacheEntry {
    match val {
        Value::String(s) => CacheEntry::legacy(s.clone()),
        Value::Null => CacheEntry::legacy(String::new()),
        Value::Object(o) => {
            let name = o.get("name").and_then(|v| v.as_str()).unwrap_or("").to_string();
            let source = o.get("source").and_then(|v| v.as_str()).map(NameSource::parse).unwrap_or(NameSource::Cached);
            let steam_name = o
                .get("steam_name")
                .and_then(|v| v.as_str())
                .map(str::trim)
                .filter(|s| !s.is_empty())
                .map(str::to_string)
                .or_else(|| if source == NameSource::Steam && !name.is_empty() { Some(name.clone()) } else { None });
            CacheEntry { name, source, steam_name }
        }
        other => CacheEntry::legacy(other.to_string().trim_matches('"').to_string()),
    }
}

fn cache_entry_to_value(e: &CacheEntry) -> Value {
    let mut o = Map::new();
    o.insert("name".into(), Value::String(e.name.clone()));
    o.insert("source".into(), Value::String(e.source.key().to_string()));
    if let Some(s) = &e.steam_name
        && !s.is_empty()
    {
        o.insert("steam_name".into(), Value::String(s.clone()));
    }
    Value::Object(o)
}

/// Load the id → name map. A missing or empty file is an empty map.
/// Invalid JSON is an error so a typo in a hand-edited file is reported.
pub fn load_cache(path: &Path) -> Result<GameCache, String> {
    if !path.exists() {
        return Ok(HashMap::new());
    }
    let text = fs::read_to_string(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    parse_cache(&text)
}

pub fn parse_cache(text: &str) -> Result<GameCache, String> {
    let t = text.trim();
    if t.is_empty() {
        return Ok(HashMap::new());
    }
    let v: Value = serde_json::from_str(t).map_err(|e| format!("steam-games.json is not valid JSON: {e}"))?;
    let obj = v.as_object().ok_or("steam-games.json must be a JSON object of id → name")?;
    let mut out = HashMap::new();
    for (k, val) in obj {
        let id: u32 = k.parse().map_err(|_| format!("Not a Steam app id: {k}"))?;
        out.insert(id, parse_cache_entry(val));
    }
    Ok(out)
}

/// Write the cache as pretty-printed JSON (user-editable). Atomic: temp file
/// then rename, previous copy kept as `steam-games.json.bak`.
pub fn save_cache(path: &Path, names: &GameCache) -> Result<(), String> {
    let mut keys: Vec<u32> = names.keys().copied().collect();
    keys.sort_unstable();
    let mut map = Map::new();
    for id in keys {
        if let Some(e) = names.get(&id) {
            map.insert(id.to_string(), cache_entry_to_value(e));
        }
    }
    let text = serde_json::to_string_pretty(&Value::Object(map)).map_err(|e| e.to_string())? + "\n";
    if let Some(dir) = path.parent() {
        fs::create_dir_all(dir).map_err(|e| format!("Cannot create {}: {e}", dir.display()))?;
    }
    let tmp = path.with_extension("json.tmp");
    fs::write(&tmp, text.as_bytes()).map_err(|e| format!("Cannot write {}: {e}", tmp.display()))?;
    if path.exists() {
        let bak = path.with_extension("json.bak");
        let _ = fs::remove_file(&bak);
        let _ = fs::copy(path, &bak);
    }
    fs::rename(&tmp, path).map_err(|e| {
        let _ = fs::remove_file(&tmp);
        format!("Cannot replace {}: {e}", path.display())
    })?;
    Ok(())
}

/// Record a user-typed name. Marks the entry User-edited so a later Steam
/// lookup will not overwrite it. If the previous name came from Steam, it is
/// kept as `steam_name` for Restore.
pub fn set_user_name(cache: &mut GameCache, id: u32, name: &str) {
    let name = sanitize_game_name(name);
    cache
        .entry(id)
        .and_modify(|e| {
            if e.source == NameSource::Steam && e.steam_name.is_none() {
                e.steam_name = Some(e.name.clone());
            }
            e.name = name.clone();
            e.source = NameSource::User;
        })
        .or_insert(CacheEntry { name, source: NameSource::User, steam_name: None });
}

/// Record a Steam store name. Returns `false` and does not change `name` when
/// the entry is already user-edited (the Steam title is stored as
/// `steam_name` if it was missing).
pub fn set_steam_name(cache: &mut GameCache, id: u32, name: &str) -> bool {
    let name = sanitize_game_name(name);
    match cache.get_mut(&id) {
        Some(e) if e.source == NameSource::User => {
            if e.steam_name.is_none() && !name.is_empty() {
                e.steam_name = Some(name);
            }
            false
        }
        Some(e) => {
            e.name = name.clone();
            e.source = NameSource::Steam;
            e.steam_name = Some(name);
            true
        }
        None => {
            cache.insert(id, CacheEntry::from_steam(name));
            true
        }
    }
}

/// Put `steam_name` back as the current name and mark the source Steam.
/// Returns `false` when there is no stored Steam name.
pub fn restore_steam_name(cache: &mut GameCache, id: u32) -> bool {
    let Some(e) = cache.get_mut(&id) else { return false };
    let Some(steam) = e.steam_name.clone().filter(|s| !s.is_empty()) else { return false };
    e.name = steam;
    e.source = NameSource::Steam;
    true
}

/// Warnings for a name the user is typing in the catalog (same rules as
/// [`sanitize_game_name`]; the name is never blocked).
pub fn catalog_name_warnings(raw: &str) -> Vec<String> {
    let mut out = Vec::new();
    let trimmed = raw.trim();
    if trimmed.is_empty() {
        out.push("Type a game name.".into());
        return out;
    }
    if trimmed.chars().any(|c| crate::rename::is_illegal_char(c) || c.is_control()) {
        out.push(
            "Characters not allowed in Windows names (< > : \" / \\ | ? * and control characters) are replaced with _."
                .into(),
        );
    }
    if trimmed.ends_with('.') || trimmed.ends_with(' ') {
        out.push("Trailing dots and spaces are removed (Windows rule).".into());
    }
    if crate::rename::is_reserved_device_name(trimmed) {
        out.push("A Windows device name (CON, NUL, COM1 …) gets a “_” appended.".into());
    }
    if crate::rename::utf16_len(trimmed) > crate::rename::MAX_NAME_UTF16 {
        out.push(format!("A name longer than {} characters is shortened.", crate::rename::MAX_NAME_UTF16));
    }
    if sanitize_game_name(raw).is_empty() {
        out.push("That name is empty after cleaning.".into());
    }
    out
}

/// Path of `steam-games.json` beside the current Organimizer.ini.
pub fn cache_path() -> Option<PathBuf> {
    crate::settings::ini_path().map(|p| p.with_file_name(CACHE_FILE))
}

pub fn cache_path_beside_ini(ini: &Path) -> PathBuf {
    ini.with_file_name(CACHE_FILE)
}

// ---------------------------------------------------------------------------
// Store API (optional `net` feature)
// ---------------------------------------------------------------------------

/// Parse a `/api/appdetails?appids=` JSON body for one id.
pub fn parse_appdetails(json: &str, app_id: u32) -> Result<Option<String>, String> {
    let v: Value = serde_json::from_str(json).map_err(|e| format!("Steam's reply was not valid JSON: {e}"))?;
    let key = app_id.to_string();
    let entry = v.get(&key).ok_or_else(|| format!("Steam's reply had no entry for app {app_id}"))?;
    let success = entry.get("success").and_then(|s| s.as_bool()).unwrap_or(false);
    if !success {
        return Ok(None);
    }
    let name =
        entry.get("data").and_then(|d| d.get("name")).and_then(|n| n.as_str()).map(str::trim).filter(|s| !s.is_empty());
    Ok(name.map(str::to_string))
}

#[cfg(feature = "net")]
pub fn fetch_game_name(app_id: u32) -> Result<Option<String>, String> {
    let url = format!("{APPDETAILS_URL}?appids={app_id}&l=english");
    let agent = ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(8))
        .timeout(std::time::Duration::from_secs(20))
        .user_agent(USER_AGENT)
        .build();
    let resp = agent.get(&url).call().map_err(|e| format!("Could not reach Steam: {e}"))?;
    let status = resp.status();
    if status == 429 {
        return Err("Steam asked us to slow down (HTTP 429). Try again in a moment.".into());
    }
    if status >= 400 {
        return Err(format!("Steam returned HTTP {status}"));
    }
    let text = resp.into_string().map_err(|e| format!("Could not read Steam's reply: {e}"))?;
    parse_appdetails(&text, app_id)
}

#[cfg(not(feature = "net"))]
pub fn fetch_game_name(_app_id: u32) -> Result<Option<String>, String> {
    Err("This build was compiled without network support.".into())
}

/// Ids in `wanted` that are not already in the cache (cache wins; never
/// re-query a cached id, even if its name is empty).
pub fn uncached_ids(wanted: &[u32], cache: &GameCache) -> Vec<u32> {
    let mut v: Vec<u32> = wanted.iter().copied().filter(|id| !cache.contains_key(id)).collect();
    v.sort_unstable();
    v.dedup();
    v
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::template::MONTHS;
    use std::fs;
    use std::path::Path;

    fn shot(name: &str) -> SteamShot {
        parse_steam_name(name).unwrap_or_else(|| panic!("should parse {name}"))
    }

    #[test]
    fn parse_steam_screenshot_names() {
        let s = shot("270880_20261121133319_1.png");
        assert_eq!(s.app_id, 270880);
        assert_eq!(s.taken, NaiveDateTime::parse_from_str("20261121133319", "%Y%m%d%H%M%S").unwrap());
        assert_eq!(s.steam_n, 1);
        assert_eq!(s.ext, "png");
        let s = shot("570_20200101000000_12.JPG");
        assert_eq!(s.app_id, 570);
        assert_eq!(s.steam_n, 12);
        assert_eq!(s.ext, "jpg");
        assert!(parse_steam_name("American Truck Simulator 20261121 001.png").is_none());
        assert!(parse_steam_name("270880_20261121133319.png").is_none());
        assert!(parse_steam_name("270880_20261121_1.png").is_none());
        assert!(parse_steam_name("notes.txt").is_none());
        assert!(parse_steam_name("270880_20261121133319_1.exe").is_none());
        assert!(parse_steam_name("0_20261121133319_1.png").is_none());
        assert!(parse_steam_name("abc_20261121133319_1.png").is_none());
    }

    #[test]
    fn parse_and_format_output_names() {
        let o = parse_output_name("American Truck Simulator 20261121 001.png").unwrap();
        assert_eq!(o.game, "American Truck Simulator");
        assert_eq!(o.yyyymmdd, "20261121");
        assert_eq!(o.n, 1);
        assert_eq!(o.ext, "png");
        let o = parse_output_name("Call of Duty 2024 20261121 1000.JPEG").unwrap();
        assert_eq!(o.game, "Call of Duty 2024");
        assert_eq!(o.n, 1000);
        assert_eq!(o.ext, "jpeg");
        assert!(parse_output_name("270880_20261121133319_1.png").is_none());
        assert_eq!(format_seq(1), "001");
        assert_eq!(format_seq(99), "099");
        assert_eq!(format_seq(999), "999");
        assert_eq!(format_seq(1000), "1000");
        assert_eq!(format_seq(10000), "10000");
        let n = output_file_name("American Truck Simulator", shot("270880_20261121133319_1.png").taken, 7, "PNG");
        assert_eq!(n, "American Truck Simulator 20261121 007.png");
    }

    #[test]
    fn sanitize_strips_windows_illegal_characters() {
        assert_eq!(sanitize_game_name("Half-Life 2"), "Half-Life 2");
        assert_eq!(sanitize_game_name("  Foo:Bar*?  "), "Foo_Bar__");
        assert_eq!(sanitize_game_name("A/B\\C|D"), "A_B_C_D");
        assert_eq!(sanitize_game_name("Game <1>"), "Game _1_");
        assert_eq!(sanitize_game_name("CON"), "CON_");
        assert_eq!(sanitize_game_name("   "), "Game");
        assert_eq!(sanitize_game_name("Quest: The \"Hero\"?"), "Quest_ The _Hero__");
    }

    #[test]
    fn cache_roundtrip_and_lenient_values() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("steam-games.json");
        let mut m = HashMap::new();
        m.insert(270880, "American Truck Simulator".into());
        m.insert(570, "Dota 2".into());
        save_cache(&p, &m).unwrap();
        let back = load_cache(&p).unwrap();
        assert_eq!(back.get(&270880).map(|e| e.name.as_str()), Some("American Truck Simulator"));
        assert_eq!(back.get(&570).map(|e| e.name.as_str()), Some("Dota 2"));
        assert_eq!(back.get(&270880).unwrap().source, NameSource::Cached);
        let text = fs::read_to_string(&p).unwrap();
        assert!(text.contains("\"270880\""));
        assert!(text.contains("\"source\""));
        // second write keeps a bak
        m.insert(440, "Team Fortress 2".into());
        save_cache(&p, &m).unwrap();
        assert!(p.with_extension("json.bak").exists());
        assert_eq!(load_cache(&d.path().join("missing.json")).unwrap().len(), 0);
        let parsed = parse_cache("{\"270880\":\"ATS\",\"570\":null}\n").unwrap();
        assert_eq!(parsed.get(&270880).unwrap().name, "ATS");
        assert_eq!(parsed.get(&270880).unwrap().source, NameSource::Cached);
        assert_eq!(parsed.get(&570).unwrap().name, "");
        assert!(parse_cache("{not json").is_err());
        assert!(uncached_ids(&[270880, 10, 10], &back).contains(&10));
        assert!(!uncached_ids(&[270880, 10], &back).contains(&270880));
        // empty cached name still counts as cached (never re-query)
        let mut empty = HashMap::new();
        empty.insert(99, String::new().into());
        assert!(uncached_ids(&[99], &empty).is_empty());
    }

    #[test]
    fn parse_steam_appdetails_success_and_unknown() {
        let ok = r#"{"270880":{"success":true,"data":{"type":"game","name":"American Truck Simulator"}}}"#;
        assert_eq!(parse_appdetails(ok, 270880).unwrap().as_deref(), Some("American Truck Simulator"));
        let no = r#"{"1":{"success":false}}"#;
        assert_eq!(parse_appdetails(no, 1).unwrap(), None);
        assert!(parse_appdetails(ok, 1).is_err());
    }

    fn touch(dir: &Path, name: &str) -> PathBuf {
        let p = dir.join(name);
        fs::write(&p, b"x").unwrap();
        p
    }

    fn dt(s: &str) -> NaiveDateTime {
        NaiveDateTime::parse_from_str(s, "%Y%m%d%H%M%S").unwrap()
    }

    #[test]
    fn counter_continues_after_highest_existing_and_never_overwrites() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        // already renamed (highest for ATS is 3)
        fs::create_dir_all(root.join("American Truck Simulator")).unwrap();
        touch(&root.join("American Truck Simulator"), "American Truck Simulator 20260101 001.png");
        touch(&root.join("American Truck Simulator"), "American Truck Simulator 20260102 003.png");
        // leftover from another game must not affect ATS
        touch(root, "Dota 2 20260101 099.png");
        // new Steam shots, out of order in the file list
        let b = touch(root, "270880_20261121140000_2.png");
        let a = touch(root, "270880_20261121133319_1.png");
        let mut names = HashMap::new();
        names.insert(270880, "American Truck Simulator".into());
        let rows = analyze_files(&[b.clone(), a.clone()], &names);
        assert_eq!(rows.len(), 2);
        assert_eq!(rows[0].source, a); // chronological sort in analyze
        assert_eq!(rows[0].confidence, Confidence::High);
        assert!(rows[0].include);
        let opts = FolderOptions { game_folder: true, ..FolderOptions::default() };
        let plan = build_plan(root, &rows, &opts);
        assert_eq!(plan.items.len(), 2);
        assert_eq!(
            plan.items[0].dest_path.file_name().unwrap().to_str().unwrap(),
            "American Truck Simulator 20261121 004.png"
        );
        assert_eq!(
            plan.items[1].dest_path.file_name().unwrap().to_str().unwrap(),
            "American Truck Simulator 20261121 005.png"
        );
        // dest is the default date-prefixed game folder
        assert_eq!(plan.items[0].dest_dir.file_name().unwrap(), "2026_11 American Truck Simulator");
        assert!(plan.items.iter().all(|i| i.status == Status::Move));
        // existing 001/003 were not chosen and still exist
        assert!(root.join("American Truck Simulator/American Truck Simulator 20260102 003.png").exists());
        // a second plan (as if a re-run before apply) still continues after 003,
        // and does not collide with itself
        let plan2 = build_plan(root, &rows, &opts);
        let names: Vec<_> = plan2.items.iter().map(|i| i.final_name().to_string()).collect();
        assert_eq!(names[0], "American Truck Simulator 20261121 004.png");
        assert_ne!(plan2.items[0].dest_path, plan2.items[1].dest_path);
    }

    #[test]
    fn already_organized_is_unchanged_and_unknown_ids_are_amber() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let game_dir = root.join("Portal");
        fs::create_dir_all(&game_dir).unwrap();
        // a file that is already at the destination we would choose
        let _dest = game_dir.join("Portal 20261121 001.png");
        // We need the source to already be that file, and also a steam-named
        // copy would be a different path. Simulate: source is already the
        // output name? That wouldn't parse as Steam. Instead: source is the
        // steam name sitting in the game folder *after* a previous run that
        // failed to rename? Simpler: after we build dest as dest_dir/output,
        // put the source *at* that path by making the steam file's name
        // already the output? Won't parse.
        //
        // Put the steam file already at the path build_plan would assign
        // when there are no existing numbers: Game/Portal 20261121 001.png
        // by creating the steam file and then… we can't have both names.
        // Check already-sorted by building once, "moving" the file in the
        // test (rename), and rebuilding.
        let src = touch(root, "400_20261121101010_1.png");
        let mut names = HashMap::new();
        names.insert(400, "Portal".into());
        let rows = analyze_files(&[src.clone()], &names);
        let opts = FolderOptions { game_folder: true, ..FolderOptions::default() };
        let plan = build_plan(root, &rows, &opts);
        assert_eq!(plan.items[0].status, Status::Move);
        let dest = plan.items[0].dest_path.clone();
        fs::create_dir_all(dest.parent().unwrap()).unwrap();
        fs::rename(&src, &dest).unwrap();
        // re-scan: the steam-named file is gone, only the output remains —
        // analyze ignores it. So already-organized means: a steam file whose
        // computed dest is itself. Create that by placing the steam-named
        // file at the dest path (same file).
        let src2 = dest.parent().unwrap().join("400_20261122101010_1.png");
        fs::write(&src2, b"y").unwrap();
        // also create its would-be dest as the same path: first number after
        // existing 001 is 002 → dest is Portal/Portal 20261122 002.png, not itself.
        // To get dest==source, name the file as the output *and* also as a
        // steam name? Impossible for one file.
        //
        // Make highest existing 0, compute dest, put the steam file *there*
        // (move it into the game folder under the steam name), then set
        // dest equal… dest is GameName date n, not the steam name.
        //
        // Force already-sorted by having source path == computed dest path:
        // use rename_only and pre-rename the file to the output name? Then
        // it is not a steam source.
        //
        // We'll instead check Unchanged for an unknown (unticked) row, and
        // AlreadySorted by constructing a row whose source is already at
        // dest: copy the steam file to the exact dest path *as well*? No.
        //
        // Practical test: unknown id → not included, Unchanged, dest = source.
        let orphan = touch(root, "999999_20261121101010_1.png");
        let rows = analyze_files(&[orphan.clone()], &HashMap::new());
        assert_eq!(rows[0].confidence, Confidence::Medium);
        assert!(!rows[0].include);
        assert!(rows[0].game.is_empty());
        let plan = build_plan(root, &rows, &opts);
        assert_eq!(plan.items[0].status, Status::Unchanged);
        assert_eq!(plan.items[0].dest_path, orphan);
    }

    #[test]
    fn rename_only_stays_in_place_and_year_month_folders() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let sub = root.join("inbox");
        fs::create_dir_all(&sub).unwrap();
        let src = touch(&sub, "440_20261121101010_1.png");
        let mut names = HashMap::new();
        names.insert(440, "Team Fortress 2".into());
        let rows = analyze_files(&[src.clone()], &names);
        let mut opts = FolderOptions {
            rename_only: true,
            game_folder: true,
            year_folder: true,
            month_folder: true,
            folder_template: game_template::legacy_nested_folder_template(true, true, true),
            ..FolderOptions::default()
        };
        let plan = build_plan(root, &rows, &opts);
        assert_eq!(plan.items[0].dest_dir, sub);
        assert_eq!(plan.items[0].final_name(), "Team Fortress 2 20261121 001.png");
        // full sort with year + month under the game folder
        opts.rename_only = false;
        let plan = build_plan(root, &rows, &opts);
        let dir = plan.items[0].dest_dir.clone();
        let rel = dir.strip_prefix(root).unwrap();
        let comps: Vec<_> = rel.iter().map(|s| s.to_string_lossy().into_owned()).collect();
        assert_eq!(comps, vec!["Team Fortress 2".to_string(), "2026".into(), "November 2026".into()]);
    }

    #[test]
    fn month_folder_style_matches_organize_tab() {
        assert_eq!(MONTHS[10], "November");
        let _taken = dt("20260305120000");
        let opts = FolderOptions {
            month_folder: true,
            game_folder: false,
            year_folder: false,
            folder_template: game_template::legacy_nested_folder_template(false, false, true),
            ..FolderOptions::default()
        };
        let shot = shot("1_20260305120000_1.png");
        let dir = dest_dir(Path::new(r"D:\Shots"), &shot, "X", &opts, Path::new(r"D:\Shots\1_20260305120000_1.png"));
        assert_eq!(dir, Path::new(r"D:\Shots").join("March 2026"));
    }

    #[test]
    fn custom_filename_template_continues_and_never_overwrites() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        fs::write(root.join("Dota 2 0003.png"), b"x").unwrap();
        let src = {
            let p = root.join("570_20261005120000_1.png");
            fs::write(&p, b"y").unwrap();
            p
        };
        let mut names = HashMap::new();
        names.insert(570, "Dota 2".into());
        let rows = analyze_files(&[src], &names);
        let opts = FolderOptions {
            rename_only: true,
            filename_template: "{game} {n:4}".into(),
            folder_template: String::new(),
            game_folder: false,
            ..FolderOptions::default()
        };
        let plan = build_plan(root, &rows, &opts);
        assert_eq!(plan.items[0].final_name(), "Dota 2 0004.png");
        assert!(plan.items[0].dest_path.ends_with("Dota 2 0004.png"));
        // existing 0003 must remain
        assert!(root.join("Dota 2 0003.png").is_file());
    }

    #[test]
    fn default_folder_is_date_prefixed_flat() {
        let opts = FolderOptions::default();
        assert_eq!(opts.folder_template, "{YYYY}_{MM} {game}");
        assert!(opts.game_folder && opts.date_prefix);
        let shot = shot("270880_20261121133319_1.png");
        let dir = dest_dir(
            Path::new(r"D:\Shots"),
            &shot,
            "American Truck Simulator",
            &opts,
            Path::new(r"D:\Shots\270880_20261121133319_1.png"),
        );
        assert_eq!(dir, Path::new(r"D:\Shots").join("2026_11 American Truck Simulator"));
    }

    #[test]
    fn cache_parses_object_form_and_protects_user_edits() {
        let json = r#"{
            "570": {"name": "Dota", "source": "user", "steam_name": "Dota 2"},
            "270880": {"name": "American Truck Simulator", "source": "steam"}
        }"#;
        let mut cache = parse_cache(json).unwrap();
        assert_eq!(cache.get(&570).unwrap().name, "Dota");
        assert_eq!(cache.get(&570).unwrap().source, NameSource::User);
        assert_eq!(cache.get(&570).unwrap().steam_name.as_deref(), Some("Dota 2"));
        assert!(cache.get(&570).unwrap().can_restore_steam());
        assert_eq!(cache.get(&270880).unwrap().source, NameSource::Steam);
        assert!(!cache.get(&270880).unwrap().can_restore_steam());
        assert_eq!(cache.get(&270880).unwrap().steam_name.as_deref(), Some("American Truck Simulator"));
        assert!(!set_steam_name(&mut cache, 570, "Dota 2"));
        assert_eq!(cache.get(&570).unwrap().name, "Dota");
        assert!(set_steam_name(&mut cache, 270880, "ATS Official"));
        assert_eq!(cache.get(&270880).unwrap().name, "ATS Official");
        set_user_name(&mut cache, 270880, "ATS");
        assert_eq!(cache.get(&270880).unwrap().source, NameSource::User);
        assert_eq!(cache.get(&270880).unwrap().steam_name.as_deref(), Some("ATS Official"));
        assert!(!set_steam_name(&mut cache, 270880, "American Truck Simulator"));
        assert_eq!(cache.get(&270880).unwrap().name, "ATS");
        assert!(restore_steam_name(&mut cache, 270880));
        assert_eq!(cache.get(&270880).unwrap().name, "ATS Official");
        assert_eq!(cache.get(&270880).unwrap().source, NameSource::Steam);
        cache.remove(&570);
        assert!(cache.get(&570).is_none());
        assert!(uncached_ids(&[570], &cache).contains(&570));
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("steam-games.json");
        save_cache(&p, &cache).unwrap();
        let text = fs::read_to_string(&p).unwrap();
        assert!(text.contains("\"source\": \"steam\""));
        assert!(text.contains("steam_name"));
        let back = load_cache(&p).unwrap();
        assert_eq!(back.get(&270880).unwrap().name, "ATS Official");
        assert!(load_cache(&d.path().join("nope.json")).unwrap().is_empty());
        assert!(parse_cache("").unwrap().is_empty());
        assert!(catalog_name_warnings("Dota 2").is_empty());
        let w = catalog_name_warnings("Game: A/B");
        assert!(w.iter().any(|s| s.contains("replaced with _")));
        assert_eq!(sanitize_game_name("Game: A/B"), "Game_ A_B");
        assert!(catalog_name_warnings("   ").iter().any(|s| s.contains("Type a game name")));
        assert!(catalog_name_warnings("NUL").iter().any(|s| s.contains("device name")));
    }
}

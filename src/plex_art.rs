//! 3.1.14 Tools › Plex artwork export (advanced).
//!
//! Reads a Plex Media Server's movie libraries and saves each movie's
//! poster and background as `poster.jpg` / `fanart.jpg` next to the movie
//! file, so the artwork travels with the files (Jellyfin, Kodi, Emby and
//! Plex's own "local media assets" agent all read these names).
//!
//! * Plex is asked for JSON (`Accept: application/json`); an XML answer is
//!   understood too.
//! * The token is sent only in the `X-Plex-Token` request header, never in
//!   a URL, an error message or a log.
//! * Plex reports its own paths (`/mnt/pool/movie/...`); path mappings turn
//!   them into Windows paths (`\\NAS\movie\...`). Longest prefix wins.
//! * Nothing is overwritten. Existing artwork is skipped unless "replace"
//!   is chosen; then the old file is backed up first. The undo log lists the
//!   files this run created (with size and SHA-256, so a file changed since
//!   is left alone) and the backups to put back.

use serde::{Deserialize, Serialize};
use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

/// Prefix of the undo logs (in the settings folder).
pub const LOG_PREFIX: &str = "organimizer-artwork-undo-";
/// Largest image accepted from Plex.
pub const MAX_IMAGE_BYTES: usize = 40 * 1024 * 1024;

/// One Plex library (`/library/sections`).
#[derive(Debug, Clone, PartialEq)]
pub struct Section {
    pub key: String,
    /// `movie`, `show`, `artist`, `photo`.
    pub kind: String,
    pub title: String,
}

/// One movie in a library (`/library/sections/<id>/all`).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Item {
    pub rating_key: String,
    pub title: String,
    pub year: Option<u32>,
    /// Plex's own poster path (`/library/metadata/123/thumb/1700000000`).
    pub thumb: Option<String>,
    /// Plex's own background path (`/library/metadata/123/art/1700000000`).
    pub art: Option<String>,
    /// Media › Part file paths as Plex sees them.
    pub files: Vec<String>,
}

impl Item {
    pub fn label(&self) -> String {
        match self.year {
            Some(y) => format!("{} ({y})", self.title),
            None => self.title.clone(),
        }
    }
}

/// Plex path prefix -> local (Windows) path prefix.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Mapping {
    pub plex: String,
    pub local: String,
}

impl Mapping {
    /// `plex => local` as stored in the ini.
    pub fn to_ini(&self) -> String {
        format!("{} => {}", self.plex.trim(), self.local.trim())
    }
    pub fn from_ini(v: &str) -> Option<Mapping> {
        let (a, b) = v.split_once("=>")?;
        let m = Mapping { plex: a.trim().to_string(), local: b.trim().to_string() };
        (!m.plex.is_empty() && !m.local.is_empty()).then_some(m)
    }
}

// ---------------------------------------------------------------------------
// Server URL / token helpers
// ---------------------------------------------------------------------------

/// `truenas:32400` -> `http://truenas:32400`; trailing slashes removed.
/// A `?X-Plex-Token=` pasted along with the URL is dropped (the token has
/// its own field).
pub fn normalize_base_url(raw: &str) -> Result<String, String> {
    let mut u = raw.trim().trim_matches('"').to_string();
    if let Some(i) = u.find(['?', '#']) {
        u.truncate(i);
    }
    if let Some(i) = u.find("://")
        && u[i + 3..].trim_matches('/').is_empty()
    {
        return Err("The Plex address is not valid, e.g. http://truenas:32400".into());
    }
    let u = u.trim_end_matches('/').to_string();
    if u.is_empty() {
        return Err("Enter the Plex server address, e.g. http://truenas:32400".into());
    }
    let u = if u.contains("://") { u } else { format!("http://{u}") };
    let lower = u.to_ascii_lowercase();
    if !(lower.starts_with("http://") || lower.starts_with("https://")) {
        return Err("The Plex address must start with http:// or https://".into());
    }
    let host = &u[u.find("://").unwrap() + 3..];
    if host.is_empty() || host.starts_with('/') || host.contains(char::is_whitespace) {
        return Err("The Plex address is not valid, e.g. http://truenas:32400".into());
    }
    Ok(u)
}

/// Accepts the bare token or a whole pasted URL / text containing
/// `X-Plex-Token=...` and returns just the token.
pub fn clean_token(raw: &str) -> String {
    let t = raw.trim().trim_matches('"');
    let lower = t.to_ascii_lowercase();
    if let Some(i) = lower.find("x-plex-token=") {
        let rest = &t[i + "x-plex-token=".len()..];
        return rest.split(['&', '#', ' ', '"', '\'']).next().unwrap_or("").trim().to_string();
    }
    t.to_string()
}

/// Short, safe display of the token (`abcd…xyz`).
pub fn masked(token: &str) -> String {
    let k = token.trim();
    if k.chars().count() <= 8 {
        return "•".repeat(k.chars().count());
    }
    let start: String = k.chars().take(3).collect();
    let end: String = k.chars().rev().take(2).collect::<Vec<_>>().into_iter().rev().collect();
    format!("{start}…{end}")
}

/// Removes the token from any text (defence in depth for error messages).
pub fn scrub(text: &str, token: &str) -> String {
    let t = token.trim();
    if t.len() < 4 { text.to_string() } else { text.replace(t, "•••") }
}

// ---------------------------------------------------------------------------
// Parsing (JSON first, XML fallback)
// ---------------------------------------------------------------------------

fn jstr(v: &serde_json::Value, k: &str) -> Option<String> {
    match v.get(k)? {
        serde_json::Value::String(s) => Some(s.clone()),
        serde_json::Value::Number(n) => Some(n.to_string()),
        _ => None,
    }
}

fn looks_xml(body: &str) -> bool {
    body.trim_start_matches('\u{feff}').trim_start().starts_with('<')
}

/// Libraries from `/library/sections`.
pub fn parse_sections(body: &str) -> Result<Vec<Section>, String> {
    if looks_xml(body) {
        let mut out = Vec::new();
        for (tag, attrs) in xml_tags(body) {
            if tag == "Directory"
                && let (Some(key), Some(kind)) = (attrs.get("key"), attrs.get("type"))
            {
                out.push(Section {
                    key: key.clone(),
                    kind: kind.clone(),
                    title: attrs.get("title").cloned().unwrap_or_default(),
                });
            }
        }
        if out.is_empty() && !body.contains("MediaContainer") {
            return Err("The answer from Plex was not understood (no MediaContainer)".into());
        }
        return Ok(out);
    }
    let v: serde_json::Value =
        serde_json::from_str(body).map_err(|_| "The answer from Plex was not understood (not JSON or XML)".to_string())?;
    let mc = v.get("MediaContainer").ok_or("The answer from Plex was not understood (no MediaContainer)")?;
    let mut out = Vec::new();
    if let Some(arr) = mc.get("Directory").and_then(|d| d.as_array()) {
        for d in arr {
            if let (Some(key), Some(kind)) = (jstr(d, "key"), jstr(d, "type")) {
                out.push(Section { key, kind, title: jstr(d, "title").unwrap_or_default() });
            }
        }
    }
    Ok(out)
}

/// Movies from `/library/sections/<id>/all`.
pub fn parse_items(body: &str) -> Result<Vec<Item>, String> {
    if looks_xml(body) {
        let mut out: Vec<Item> = Vec::new();
        let mut cur: Option<Item> = None;
        for (tag, attrs) in xml_tags(body) {
            match tag.as_str() {
                "Video" | "Directory" => {
                    if let Some(it) = cur.take() {
                        out.push(it);
                    }
                    cur = Some(Item {
                        rating_key: attrs.get("ratingKey").cloned().unwrap_or_default(),
                        title: attrs.get("title").cloned().unwrap_or_default(),
                        year: attrs.get("year").and_then(|y| y.parse().ok()),
                        thumb: attrs.get("thumb").cloned().filter(|s| !s.is_empty()),
                        art: attrs.get("art").cloned().filter(|s| !s.is_empty()),
                        files: Vec::new(),
                    });
                }
                "Part" => {
                    if let (Some(it), Some(f)) = (cur.as_mut(), attrs.get("file")) {
                        it.files.push(f.clone());
                    }
                }
                _ => {}
            }
        }
        if let Some(it) = cur.take() {
            out.push(it);
        }
        out.retain(|i| !i.rating_key.is_empty());
        return Ok(out);
    }
    let v: serde_json::Value =
        serde_json::from_str(body).map_err(|_| "The answer from Plex was not understood (not JSON or XML)".to_string())?;
    let mc = v.get("MediaContainer").ok_or("The answer from Plex was not understood (no MediaContainer)")?;
    let mut out = Vec::new();
    if let Some(arr) = mc.get("Metadata").and_then(|d| d.as_array()) {
        for m in arr {
            let Some(rating_key) = jstr(m, "ratingKey") else { continue };
            let mut files = Vec::new();
            for media in m.get("Media").and_then(|x| x.as_array()).into_iter().flatten() {
                for part in media.get("Part").and_then(|x| x.as_array()).into_iter().flatten() {
                    if let Some(f) = jstr(part, "file") {
                        files.push(f);
                    }
                }
            }
            out.push(Item {
                rating_key,
                title: jstr(m, "title").unwrap_or_default(),
                year: m.get("year").and_then(|y| y.as_u64()).map(|y| y as u32),
                thumb: jstr(m, "thumb").filter(|s| !s.is_empty()),
                art: jstr(m, "art").filter(|s| !s.is_empty()),
                files,
            });
        }
    }
    Ok(out)
}

fn xml_unescape(s: &str) -> String {
    if !s.contains('&') {
        return s.to_string();
    }
    let mut out = String::with_capacity(s.len());
    let mut rest = s;
    while let Some(i) = rest.find('&') {
        out.push_str(&rest[..i]);
        rest = &rest[i..];
        let Some(end) = rest.find(';').filter(|&e| e <= 10) else {
            out.push('&');
            rest = &rest[1..];
            continue;
        };
        let ent = &rest[1..end];
        let ch = match ent {
            "amp" => Some('&'),
            "lt" => Some('<'),
            "gt" => Some('>'),
            "quot" => Some('"'),
            "apos" => Some('\''),
            _ if ent.starts_with("#x") || ent.starts_with("#X") => {
                u32::from_str_radix(&ent[2..], 16).ok().and_then(char::from_u32)
            }
            _ if ent.starts_with('#') => ent[1..].parse::<u32>().ok().and_then(char::from_u32),
            _ => None,
        };
        match ch {
            Some(c) => {
                out.push(c);
                rest = &rest[end + 1..];
            }
            None => {
                out.push('&');
                rest = &rest[1..];
            }
        }
    }
    out.push_str(rest);
    out
}

/// Start tags with their attributes, in document order (a tiny reader that
/// is enough for Plex's flat XML).
fn xml_tags(body: &str) -> Vec<(String, HashMap<String, String>)> {
    let mut out = Vec::new();
    let b = body.as_bytes();
    let mut i = 0;
    while let Some(off) = body[i..].find('<') {
        let start = i + off + 1;
        if start >= b.len() {
            break;
        }
        if matches!(b[start], b'/' | b'?' | b'!') {
            i = start;
            continue;
        }
        // tag name
        let mut j = start;
        while j < b.len() && !b[j].is_ascii_whitespace() && b[j] != b'>' && b[j] != b'/' {
            j += 1;
        }
        let name = body[start..j].to_string();
        let mut attrs = HashMap::new();
        // attributes until '>' (quotes may hold '>')
        loop {
            while j < b.len() && b[j].is_ascii_whitespace() {
                j += 1;
            }
            if j >= b.len() || b[j] == b'>' || b[j] == b'/' {
                break;
            }
            let ks = j;
            while j < b.len() && b[j] != b'=' && b[j] != b'>' && !b[j].is_ascii_whitespace() {
                j += 1;
            }
            let key = body[ks..j].to_string();
            while j < b.len() && b[j].is_ascii_whitespace() {
                j += 1;
            }
            if j >= b.len() || b[j] != b'=' {
                continue;
            }
            j += 1;
            while j < b.len() && b[j].is_ascii_whitespace() {
                j += 1;
            }
            if j >= b.len() {
                break;
            }
            let q = b[j];
            if q != b'"' && q != b'\'' {
                break;
            }
            let vs = j + 1;
            let Some(ve) = body[vs..].find(q as char).map(|e| vs + e) else { break };
            attrs.insert(key, xml_unescape(&body[vs..ve]));
            j = ve + 1;
        }
        out.push((name, attrs));
        i = j.max(start);
    }
    out
}

// ---------------------------------------------------------------------------
// Path mapping and naming
// ---------------------------------------------------------------------------

fn norm_prefix(p: &str) -> String {
    p.trim().replace('\\', "/").trim_end_matches('/').to_string()
}

/// Plex's file path -> local path, by the longest matching prefix (whole
/// path components only; case-insensitive for Windows-style prefixes).
/// `None` when no mapping fits.
pub fn map_path(plex_file: &str, maps: &[Mapping]) -> Option<PathBuf> {
    let file = plex_file.replace('\\', "/");
    let mut best: Option<(&Mapping, usize)> = None;
    for m in maps {
        let pre = norm_prefix(&m.plex);
        if pre.is_empty() {
            continue;
        }
        let windows_style = pre.as_bytes().get(1) == Some(&b':') || pre.starts_with("//");
        let hit = if windows_style {
            file.len() >= pre.len() && file[..pre.len()].eq_ignore_ascii_case(&pre)
        } else {
            file.starts_with(&pre)
        } && (file.len() == pre.len() || file.as_bytes()[pre.len()] == b'/');
        if hit && best.is_none_or(|(_, l)| pre.len() > l) {
            best = Some((m, pre.len()));
        }
    }
    let (m, n) = best?;
    let rest = file[n..].trim_start_matches('/');
    let local = m.local.trim().trim_end_matches(['\\', '/']);
    let windows = local.contains('\\') || local.as_bytes().get(1) == Some(&b':');
    let sep = if windows { "\\" } else { "/" };
    let rest = if windows { rest.replace('/', "\\") } else { rest.to_string() };
    Some(PathBuf::from(if rest.is_empty() { local.to_string() } else { format!("{local}{sep}{rest}") }))
}

fn dir_key(p: &Path) -> String {
    p.to_string_lossy().replace('\\', "/").to_lowercase()
}

/// Splits on both separators (paths mapped to `\\NAS\...` are parsed on
/// any platform).
fn split_parent(p: &Path) -> (PathBuf, String) {
    let s = p.to_string_lossy();
    match s.rfind(['\\', '/']) {
        Some(i) => (PathBuf::from(&s[..i]), s[i + 1..].to_string()),
        None => (PathBuf::new(), s.into_owned()),
    }
}

fn join(dir: &Path, name: &str) -> PathBuf {
    let s = dir.to_string_lossy();
    if s.contains('\\') && !s.contains('/') {
        PathBuf::from(format!("{}\\{name}", s.trim_end_matches('\\')))
    } else {
        dir.join(name)
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, Serialize, Deserialize)]
pub enum ArtKind {
    Poster,
    Fanart,
}

impl ArtKind {
    pub fn label(self) -> &'static str {
        match self {
            ArtKind::Poster => "Poster",
            ArtKind::Fanart => "Background",
        }
    }
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum Action {
    /// A new file is written.
    Write,
    /// The existing file is backed up, then replaced.
    Replace,
    SkipExists,
    SkipNoFolder,
    SkipNoMapping,
    SkipNoArtwork,
    SkipNoFile,
}

impl Action {
    pub fn writes(&self) -> bool {
        matches!(self, Action::Write | Action::Replace)
    }
    pub fn label(&self) -> &'static str {
        match self {
            Action::Write => "Write",
            Action::Replace => "Replace (backup)",
            Action::SkipExists => "Skip - exists",
            Action::SkipNoFolder => "Skip - folder not found",
            Action::SkipNoMapping => "Skip - no path mapping",
            Action::SkipNoArtwork => "Skip - no artwork in Plex",
            Action::SkipNoFile => "Skip - no file in Plex",
        }
    }
}

/// One line of the preview.
#[derive(Debug, Clone, PartialEq)]
pub struct ArtRow {
    pub item: String,
    pub kind: ArtKind,
    /// Plex path of the image (`/library/metadata/123/thumb/...`).
    pub url_path: Option<String>,
    pub plex_file: Option<String>,
    /// Target file (`poster.jpg`, `Movie (2010).jpg`, ...).
    pub dest: Option<PathBuf>,
    pub action: Action,
    pub include: bool,
}

/// `poster.jpg` / `fanart.jpg` when the movie is alone in its folder;
/// `<basename>.jpg` / `<basename>-fanart.jpg` when several movies share it.
pub fn art_file_name(video_file_name: &str, kind: ArtKind, shared_folder: bool) -> String {
    if !shared_folder {
        return match kind {
            ArtKind::Poster => "poster.jpg".into(),
            ArtKind::Fanart => "fanart.jpg".into(),
        };
    }
    let base = match video_file_name.rsplit_once('.') {
        Some((b, _)) if !b.is_empty() => b,
        _ => video_file_name,
    };
    // multi-part files share the artwork of part 1 ("Movie - pt1.mkv")
    match kind {
        ArtKind::Poster => format!("{base}.jpg"),
        ArtKind::Fanart => format!("{base}-fanart.jpg"),
    }
}

/// The same name with the other image extensions (`poster.png`,
/// `poster.jpeg`) also counts as existing artwork.
pub fn existing_variant(dest: &Path, exists: &dyn Fn(&Path) -> bool) -> Option<PathBuf> {
    let (dir, name) = split_parent(dest);
    let stem = name.rsplit_once('.').map(|(s, _)| s).unwrap_or(&name).to_string();
    for ext in ["jpg", "jpeg", "png", "webp", "tbn"] {
        let p = join(&dir, &format!("{stem}.{ext}"));
        if exists(&p) {
            return Some(p);
        }
    }
    None
}

/// File-system probes for [`plan`] (the real disk in the app, fakes in
/// tests).
pub struct Probe<'a> {
    pub exists: &'a dyn Fn(&Path) -> bool,
    pub dir_exists: &'a dyn Fn(&Path) -> bool,
    /// True when the folder holds other videos than this file name (then
    /// `poster.jpg` would be ambiguous and `<basename>.jpg` is used).
    pub other_videos: &'a dyn Fn(&Path, &str) -> bool,
}

impl Probe<'static> {
    /// The real disk.
    pub fn disk() -> Probe<'static> {
        Probe { exists: &|p| p.exists(), dir_exists: &|p| p.is_dir(), other_videos: &folder_has_other_videos }
    }
}

const VIDEO_EXTS: &[&str] =
    &["mkv", "mp4", "m4v", "avi", "mov", "wmv", "ts", "m2ts", "mpg", "mpeg", "webm", "iso", "vob", "flv", "divx"];

/// True when `dir` holds a video file other than `name` (case-insensitive).
pub fn folder_has_other_videos(dir: &Path, name: &str) -> bool {
    let Ok(rd) = std::fs::read_dir(dir) else { return false };
    rd.flatten().take(5000).any(|e| {
        let n = e.file_name().to_string_lossy().into_owned();
        let ext = n.rsplit_once('.').map(|(_, x)| x.to_ascii_lowercase()).unwrap_or_default();
        !n.eq_ignore_ascii_case(name) && VIDEO_EXTS.contains(&ext.as_str()) && e.file_type().is_ok_and(|t| t.is_file())
    })
}

/// Builds the preview.
pub fn plan(items: &[Item], maps: &[Mapping], replace: bool, probe: &Probe) -> Vec<ArtRow> {
    let exists = probe.exists;
    let dir_exists = probe.dir_exists;
    let roots: Vec<String> =
        maps.iter().map(|m| dir_key(Path::new(m.local.trim().trim_end_matches(['\\', '/'])))).collect();
    // folder -> how many different movies live there
    let mut per_dir: HashMap<String, std::collections::HashSet<&str>> = HashMap::new();
    let mapped: Vec<Option<PathBuf>> =
        items.iter().map(|it| it.files.first().and_then(|f| map_path(f, maps))).collect();
    for (it, m) in items.iter().zip(&mapped) {
        if let Some(p) = m {
            per_dir.entry(dir_key(&split_parent(p).0)).or_default().insert(it.rating_key.as_str());
        }
    }
    let mut rows = Vec::new();
    for (it, m) in items.iter().zip(&mapped) {
        for kind in [ArtKind::Poster, ArtKind::Fanart] {
            let url_path = match kind {
                ArtKind::Poster => it.thumb.clone(),
                ArtKind::Fanart => it.art.clone(),
            }
            .map(|p| if p.starts_with('/') { p } else { format!("/{p}") });
            let mut row = ArtRow {
                item: it.label(),
                kind,
                url_path: url_path.clone(),
                plex_file: it.files.first().cloned(),
                dest: None,
                action: Action::Write,
                include: false,
            };
            if it.files.is_empty() {
                row.action = Action::SkipNoFile;
            } else if let Some(p) = m {
                let (dir, fname) = split_parent(p);
                // several Plex movies in one folder, the library root itself,
                // or other videos on disk: name the artwork after the video
                let shared = per_dir.get(&dir_key(&dir)).is_some_and(|s| s.len() > 1)
                    || roots.contains(&dir_key(&dir))
                    || (probe.other_videos)(&dir, &fname);
                let dest = join(&dir, &art_file_name(&fname, kind, shared));
                row.action = if url_path.is_none() {
                    Action::SkipNoArtwork
                } else if !dir_exists(&dir) {
                    Action::SkipNoFolder
                } else if let Some(old) = existing_variant(&dest, exists) {
                    if replace && old == dest { Action::Replace } else { Action::SkipExists }
                } else {
                    Action::Write
                };
                row.dest = Some(dest);
            } else {
                row.action = Action::SkipNoMapping;
            }
            // two items mapped to the very same target: only the first writes
            if row.action.writes()
                && let Some(d) = &row.dest
                && rows.iter().any(|r: &ArtRow| r.action.writes() && r.dest.as_ref().is_some_and(|x| dir_key(x) == dir_key(d)))
            {
                row.action = Action::SkipExists;
            }
            row.include = row.action.writes();
            rows.push(row);
        }
    }
    rows
}

// ---------------------------------------------------------------------------
// Fetching
// ---------------------------------------------------------------------------

/// Why a request failed (messages never contain the token).
#[derive(Debug, Clone, PartialEq)]
pub enum FetchError {
    BadToken,
    NotFound,
    Status(u16),
    Unreachable(String),
    Other(String),
}

impl std::fmt::Display for FetchError {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        match self {
            FetchError::BadToken => write!(
                f,
                "Plex did not accept the token (401). Copy it again: Plex Web › … (More) on any movie › Get Info › View XML, \
                 then the part after X-Plex-Token= in the address bar."
            ),
            FetchError::NotFound => write!(f, "Plex answered 404 (not found)"),
            FetchError::Status(c) => write!(f, "Plex answered with HTTP status {c}"),
            FetchError::Unreachable(why) => write!(
                f,
                "Could not reach the Plex server ({why}). Check the address and port (usually 32400) and that this PC can reach it."
            ),
            FetchError::Other(e) => write!(f, "{e}"),
        }
    }
}

/// GET relative to the server (`/library/sections`). Implemented over HTTP
/// (feature `net`) and by fakes in tests.
pub trait Fetch {
    fn get(&self, path: &str, accept: &str) -> Result<Vec<u8>, FetchError>;
}

pub fn list_sections(f: &dyn Fetch) -> Result<Vec<Section>, String> {
    let body = f.get("/library/sections", "application/json").map_err(|e| e.to_string())?;
    parse_sections(&String::from_utf8_lossy(&body))
}

pub fn list_items(f: &dyn Fetch, section_key: &str) -> Result<Vec<Item>, String> {
    let key: String = section_key.chars().filter(|c| c.is_ascii_alphanumeric()).collect();
    if key.is_empty() {
        return Err("No library chosen".into());
    }
    let body = f.get(&format!("/library/sections/{key}/all?type=1"), "application/json").map_err(|e| e.to_string())?;
    parse_items(&String::from_utf8_lossy(&body))
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ImageType {
    Jpeg,
    Png,
}

pub fn sniff(bytes: &[u8]) -> Option<ImageType> {
    if bytes.starts_with(&[0xFF, 0xD8, 0xFF]) {
        Some(ImageType::Jpeg)
    } else if bytes.starts_with(&[0x89, b'P', b'N', b'G', 0x0D, 0x0A, 0x1A, 0x0A]) {
        Some(ImageType::Png)
    } else {
        None
    }
}

#[cfg(feature = "net")]
pub mod http {
    //! The real client: ureq with rustls, short timeouts, token in a header.
    use super::{Fetch, FetchError, MAX_IMAGE_BYTES};
    use std::io::Read;
    use std::time::Duration;

    pub struct PlexHttp {
        base: String,
        token: String,
        agent: ureq::Agent,
    }

    impl PlexHttp {
        /// `base` must come from [`super::normalize_base_url`].
        pub fn new(base: &str, token: &str) -> Self {
            let agent = ureq::AgentBuilder::new()
                .timeout_connect(Duration::from_secs(5))
                .timeout_read(Duration::from_secs(20))
                .timeout_write(Duration::from_secs(10))
                .redirects(0)
                .user_agent(concat!("PrimeCrewOrganimizer/", env!("CARGO_PKG_VERSION")))
                .build();
            PlexHttp { base: base.trim_end_matches('/').to_string(), token: token.trim().to_string(), agent }
        }
    }

    impl std::fmt::Debug for PlexHttp {
        fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
            // never print the token
            write!(f, "PlexHttp({})", self.base)
        }
    }

    impl Fetch for PlexHttp {
        fn get(&self, path: &str, accept: &str) -> Result<Vec<u8>, FetchError> {
            let url = format!("{}{}", self.base, path);
            let req = self
                .agent
                .get(&url)
                .set("Accept", accept)
                .set("X-Plex-Token", &self.token)
                .set("X-Plex-Product", "Organimizer")
                .set("X-Plex-Client-Identifier", "organimizer-artwork-export");
            match req.call() {
                Ok(r) => {
                    let mut buf = Vec::new();
                    r.into_reader()
                        .take(MAX_IMAGE_BYTES as u64 + 1)
                        .read_to_end(&mut buf)
                        .map_err(|e| FetchError::Unreachable(format!("connection dropped: {}", e.kind())))?;
                    if buf.len() > MAX_IMAGE_BYTES {
                        return Err(FetchError::Other("The answer from Plex is too large".into()));
                    }
                    Ok(buf)
                }
                Err(ureq::Error::Status(401, _)) | Err(ureq::Error::Status(403, _)) => Err(FetchError::BadToken),
                Err(ureq::Error::Status(404, _)) => Err(FetchError::NotFound),
                Err(ureq::Error::Status(c, _)) => Err(FetchError::Status(c)),
                Err(ureq::Error::Transport(t)) => Err(FetchError::Unreachable(match t.kind() {
                    ureq::ErrorKind::Dns => "server name not found".into(),
                    ureq::ErrorKind::ConnectionFailed => "connection refused or timed out".into(),
                    ureq::ErrorKind::Io => "timed out or connection dropped".into(),
                    ureq::ErrorKind::InvalidUrl | ureq::ErrorKind::UnknownScheme => "address not valid".into(),
                    k => k.to_string(),
                })),
            }
        }
    }
}

// ---------------------------------------------------------------------------
// Export, undo log, undo
// ---------------------------------------------------------------------------

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct CreatedFile {
    pub path: PathBuf,
    pub size: u64,
    pub sha256: String,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize)]
pub struct Backup {
    /// Where the old artwork was (and goes back to).
    pub original: PathBuf,
    /// The copy in the backup folder.
    pub backup: PathBuf,
}

#[derive(Debug, Clone, PartialEq, Serialize, Deserialize, Default)]
pub struct ArtLog {
    pub started: String,
    pub created: Vec<CreatedFile>,
    pub backups: Vec<Backup>,
}

#[derive(Debug, Default)]
pub struct ExportReport {
    pub written: usize,
    pub replaced: usize,
    pub skipped: usize,
    pub errors: Vec<(String, String)>,
    pub log: Option<PathBuf>,
    pub cancelled: bool,
}

fn sha_hex(bytes: &[u8]) -> String {
    let d = Sha256::digest(bytes);
    d.iter().map(|b| format!("{b:02x}")).collect()
}

/// Writes `bytes` to `path` only if nothing is there (never overwrites).
fn write_new(path: &Path, bytes: &[u8]) -> std::io::Result<()> {
    use std::io::Write;
    let mut f = std::fs::OpenOptions::new().write(true).create_new(true).open(path)?;
    if let Err(e) = f.write_all(bytes).and_then(|_| f.sync_all()) {
        drop(f);
        let _ = std::fs::remove_file(path);
        return Err(e);
    }
    Ok(())
}

fn save_log(path: &Path, log: &ArtLog) -> Result<(), String> {
    let s = serde_json::to_string_pretty(log).map_err(|e| e.to_string())?;
    std::fs::write(path, s).map_err(|e| format!("Could not write the undo log: {e}"))
}

/// Downloads and writes the ticked rows. `log_dir` holds the undo log and
/// a `artwork-backups/<stamp>/` folder for replaced files.
pub fn export(
    rows: &[ArtRow],
    fetch: &dyn Fetch,
    log_dir: &Path,
    cancel: &std::sync::atomic::AtomicBool,
    progress: &mut dyn FnMut(usize, usize, &str),
) -> ExportReport {
    use std::sync::atomic::Ordering;
    let stamp = chrono::Local::now().format("%Y%m%d-%H%M%S-%3f").to_string();
    let mut rep = ExportReport::default();
    let mut log = ArtLog { started: chrono::Local::now().format("%Y-%m-%d %H:%M:%S").to_string(), ..Default::default() };
    let log_path = log_dir.join(format!("{LOG_PREFIX}{stamp}.json"));
    let backup_dir = log_dir.join("artwork-backups").join(&stamp);
    let todo: Vec<&ArtRow> = rows.iter().filter(|r| r.include && r.action.writes()).collect();
    rep.skipped = rows.len() - todo.len();
    let total = todo.len();
    if total > 0 && std::fs::create_dir_all(log_dir).is_err() {
        rep.errors.push(("Undo log".into(), format!("Could not create {}", log_dir.display())));
        return rep;
    }
    for (n, r) in todo.iter().enumerate() {
        if cancel.load(Ordering::Relaxed) {
            rep.cancelled = true;
            break;
        }
        progress(n, total, &r.item);
        let (Some(url), Some(dest)) = (&r.url_path, &r.dest) else { continue };
        let who = format!("{} - {}", r.item, r.kind.label());
        let bytes = match fetch.get(url, "image/jpeg,image/png") {
            Ok(b) => b,
            Err(e) => {
                rep.errors.push((who, e.to_string()));
                if e == FetchError::BadToken || matches!(e, FetchError::Unreachable(_)) {
                    break; // the rest would fail the same way
                }
                continue;
            }
        };
        let Some(kind) = sniff(&bytes) else {
            rep.errors.push((who, "Plex did not send a JPEG or PNG image".into()));
            continue;
        };
        let mut target = dest.clone();
        if kind == ImageType::Png {
            target = target.with_extension("png");
        }
        if r.action == Action::Replace && target.exists() {
            if let Err(e) = std::fs::create_dir_all(&backup_dir) {
                rep.errors.push((who, format!("Could not create the backup folder: {e}")));
                continue;
            }
            let fname = split_parent(&target).1;
            let mut b = backup_dir.join(format!("{}-{fname}", log.backups.len() + 1));
            let mut i = 1;
            while b.exists() {
                b = backup_dir.join(format!("{}-{i}-{fname}", log.backups.len() + 1));
                i += 1;
            }
            if let Err(e) = std::fs::copy(&target, &b) {
                rep.errors.push((who, format!("Could not back up the old file: {e}")));
                continue;
            }
            if let Err(e) = std::fs::remove_file(&target) {
                let _ = std::fs::remove_file(&b);
                rep.errors.push((who, format!("Could not replace the old file: {e}")));
                continue;
            }
            log.backups.push(Backup { original: target.clone(), backup: b });
            let _ = save_log(&log_path, &log);
        } else if target.exists() {
            rep.skipped += 1;
            continue;
        }
        match write_new(&target, &bytes) {
            Ok(()) => {
                log.created.push(CreatedFile {
                    path: target.clone(),
                    size: bytes.len() as u64,
                    sha256: sha_hex(&bytes),
                });
                if r.action == Action::Replace {
                    rep.replaced += 1;
                } else {
                    rep.written += 1;
                }
                if let Err(e) = save_log(&log_path, &log) {
                    rep.errors.push(("Undo log".into(), e));
                }
            }
            Err(e) => rep.errors.push((who, format!("Could not write {}: {e}", target.display()))),
        }
    }
    progress(total, total, "");
    if !log.created.is_empty() || !log.backups.is_empty() {
        rep.log = Some(log_path);
    }
    rep
}

/// Newest artwork undo log in `dir`.
pub fn find_latest_log(dir: &Path) -> Option<PathBuf> {
    let mut logs: Vec<PathBuf> = std::fs::read_dir(dir)
        .ok()?
        .flatten()
        .map(|e| e.path())
        .filter(|p| {
            p.file_name()
                .map(|n| n.to_string_lossy())
                .is_some_and(|n| n.starts_with(LOG_PREFIX) && n.ends_with(".json") && !n.ends_with(".undone.json"))
        })
        .collect();
    logs.sort();
    logs.pop()
}

pub fn read_log(path: &Path) -> Result<ArtLog, String> {
    let s = std::fs::read_to_string(path).map_err(|e| format!("Could not read the undo log: {e}"))?;
    serde_json::from_str(&s).map_err(|e| format!("The undo log is damaged: {e}"))
}

#[derive(Debug, Default)]
pub struct ArtUndoReport {
    pub deleted: usize,
    pub restored: usize,
    /// Files left alone because they changed since the export.
    pub kept: Vec<PathBuf>,
    pub errors: Vec<(PathBuf, String)>,
}

/// Deletes only files this run created (and only when unchanged), then
/// puts the backups back. The log is renamed to `.undone.json`.
pub fn undo(log_path: &Path) -> Result<ArtUndoReport, String> {
    let log = read_log(log_path)?;
    let mut rep = ArtUndoReport::default();
    for c in log.created.iter().rev() {
        match std::fs::read(&c.path) {
            Ok(b) if b.len() as u64 == c.size && sha_hex(&b) == c.sha256 => match std::fs::remove_file(&c.path) {
                Ok(()) => rep.deleted += 1,
                Err(e) => rep.errors.push((c.path.clone(), e.to_string())),
            },
            Ok(_) => rep.kept.push(c.path.clone()),
            Err(e) if e.kind() == std::io::ErrorKind::NotFound => {}
            Err(e) => rep.errors.push((c.path.clone(), e.to_string())),
        }
    }
    for b in log.backups.iter().rev() {
        if b.original.exists() {
            rep.errors.push((b.original.clone(), format!("Not restored: a file is there; the backup stays at {}", b.backup.display())));
            continue;
        }
        match std::fs::read(&b.backup).and_then(|bytes| write_new(&b.original, &bytes)) {
            Ok(()) => {
                let _ = std::fs::remove_file(&b.backup);
                // tidy up the (now empty) backup folders; non-empty ones stay
                if let Some(run_dir) = b.backup.parent() {
                    let _ = std::fs::remove_dir(run_dir);
                    if let Some(all) = run_dir.parent().filter(|p| p.file_name().is_some_and(|n| n == "artwork-backups")) {
                        let _ = std::fs::remove_dir(all);
                    }
                }
                rep.restored += 1;
            }
            Err(e) => rep.errors.push((b.original.clone(), e.to_string())),
        }
    }
    if rep.errors.is_empty() {
        let done = log_path.with_extension("undone.json");
        let _ = std::fs::rename(log_path, done);
    }
    Ok(rep)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    const SECTIONS_JSON: &str = r#"{"MediaContainer":{"size":3,"Directory":[
        {"key":"1","type":"movie","title":"Movies"},
        {"key":"2","type":"show","title":"TV Shows"},
        {"key":"7","type":"movie","title":"Movies 2"}]}}"#;

    const SECTIONS_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<MediaContainer size="2" title1="Plex Library">
<Directory allowSync="1" key="1" type="movie" title="Movies &amp; Docs" agent="tv.plex.agents.movie">
<Location id="1" path="/mnt/pool/movie" />
</Directory>
<Directory key="2" type="show" title="TV" />
</MediaContainer>"#;

    const ITEMS_JSON: &str = r#"{"MediaContainer":{"size":3,"Metadata":[
      {"ratingKey":"101","title":"Inception","year":2010,"thumb":"/library/metadata/101/thumb/1700000001","art":"/library/metadata/101/art/1700000002",
       "Media":[{"Part":[{"file":"/mnt/pool/movie/Inception (2010)/Inception (2010).mkv"}]}]},
      {"ratingKey":"102","title":"Heat","year":1995,"thumb":"/library/metadata/102/thumb/1","art":"/library/metadata/102/art/1",
       "Media":[{"Part":[{"file":"/mnt/pool/movie2/Collection/Heat (1995).mkv"}]}]},
      {"ratingKey":"103","title":"Ronin","year":1998,"thumb":"/library/metadata/103/thumb/1",
       "Media":[{"Part":[{"file":"/mnt/pool/movie2/Collection/Ronin (1998).mp4"}]}]},
      {"ratingKey":"104","title":"Elsewhere","year":2001,"thumb":"/library/metadata/104/thumb/1","art":"/library/metadata/104/art/1",
       "Media":[{"Part":[{"file":"/srv/other/Elsewhere.mkv"}]}]}]}}"#;

    const ITEMS_XML: &str = r#"<?xml version="1.0" encoding="UTF-8"?>
<MediaContainer size="1">
<Video ratingKey="201" key="/library/metadata/201" title="Amélie &quot;Le&quot;" year="2001" thumb="/library/metadata/201/thumb/9" art="/library/metadata/201/art/9">
<Media id="1"><Part id="1" file="/mnt/pool/movie/Am&#233;lie (2001)/Am&#233;lie (2001).mkv" /></Media>
</Video>
<Video ratingKey="202" title="No Art" year="2002"><Media><Part file="/mnt/pool/movie/x/No Art.mkv"/></Media></Video>
</MediaContainer>"#;

    fn maps() -> Vec<Mapping> {
        vec![
            Mapping { plex: "/mnt/pool/movie".into(), local: r"\\NAS\movie".into() },
            Mapping { plex: "/mnt/pool/movie2/".into(), local: r"\\NAS\movie2\".into() },
        ]
    }

    #[test]
    fn sections_json_and_xml() {
        let s = parse_sections(SECTIONS_JSON).unwrap();
        assert_eq!(s.len(), 3);
        assert_eq!(s[2], Section { key: "7".into(), kind: "movie".into(), title: "Movies 2".into() });
        let x = parse_sections(SECTIONS_XML).unwrap();
        assert_eq!(x.len(), 2);
        assert_eq!(x[0].title, "Movies & Docs");
        assert_eq!(x[1].kind, "show");
        assert!(parse_sections("hello").is_err());
        assert!(parse_sections(r#"{"x":1}"#).is_err());
    }

    #[test]
    fn items_json_and_xml() {
        let it = parse_items(ITEMS_JSON).unwrap();
        assert_eq!(it.len(), 4);
        assert_eq!(it[0].label(), "Inception (2010)");
        assert_eq!(it[0].files, vec!["/mnt/pool/movie/Inception (2010)/Inception (2010).mkv"]);
        assert_eq!(it[2].art, None);
        let x = parse_items(ITEMS_XML).unwrap();
        assert_eq!(x.len(), 2);
        assert_eq!(x[0].title, "Amélie \"Le\"");
        assert_eq!(x[0].files, vec!["/mnt/pool/movie/Amélie (2001)/Amélie (2001).mkv"]);
        assert_eq!(x[1].thumb, None);
    }

    #[test]
    fn path_mapping_longest_prefix_and_components() {
        let m = maps();
        assert_eq!(
            map_path("/mnt/pool/movie/Inception (2010)/Inception (2010).mkv", &m).unwrap(),
            PathBuf::from(r"\\NAS\movie\Inception (2010)\Inception (2010).mkv")
        );
        // "movie2" must not be caught by the "movie" prefix
        assert_eq!(map_path("/mnt/pool/movie2/A/B.mkv", &m).unwrap(), PathBuf::from(r"\\NAS\movie2\A\B.mkv"));
        assert_eq!(map_path("/srv/other/x.mkv", &m), None);
        assert_eq!(map_path("/mnt/pool/movies/x.mkv", &m), None);
        // a drive-letter Plex (Windows server) to a drive letter
        let w = vec![Mapping { plex: r"D:\Movies".into(), local: r"M:\".into() }];
        assert_eq!(map_path(r"d:\movies\X (1999)\X.mkv", &w).unwrap(), PathBuf::from(r"M:\X (1999)\X.mkv"));
        // Linux target keeps forward slashes
        let l = vec![Mapping { plex: "/data".into(), local: "/media/nas".into() }];
        assert_eq!(map_path("/data/a/b.mkv", &l).unwrap(), PathBuf::from("/media/nas/a/b.mkv"));
    }

    #[test]
    fn mapping_ini_round_trip() {
        let m = Mapping { plex: "/mnt/pool/movie".into(), local: r"\\NAS\movie".into() };
        assert_eq!(Mapping::from_ini(&m.to_ini()), Some(m));
        assert_eq!(Mapping::from_ini("nonsense"), None);
        assert_eq!(Mapping::from_ini(" => x"), None);
    }

    #[test]
    fn naming_alone_vs_shared_folder() {
        assert_eq!(art_file_name("Heat (1995).mkv", ArtKind::Poster, false), "poster.jpg");
        assert_eq!(art_file_name("Heat (1995).mkv", ArtKind::Fanart, false), "fanart.jpg");
        assert_eq!(art_file_name("Heat (1995).mkv", ArtKind::Poster, true), "Heat (1995).jpg");
        assert_eq!(art_file_name("Heat (1995).mkv", ArtKind::Fanart, true), "Heat (1995)-fanart.jpg");
    }

    #[test]
    fn plan_names_skips_and_replace() {
        let items = parse_items(ITEMS_JSON).unwrap();
        let existing = [r"\\NAS\movie\Inception (2010)\poster.jpg".to_string()];
        let exists = |p: &Path| existing.contains(&p.to_string_lossy().into_owned());
        let dir_ok = |p: &Path| p.to_string_lossy().starts_with(r"\\NAS\");
        let rows = plan(&items, &maps(), false, &Probe { exists: &exists, dir_exists: &dir_ok, other_videos: &|_, _| false });
        let find = |item: &str, k: ArtKind| rows.iter().find(|r| r.item.starts_with(item) && r.kind == k).unwrap();
        assert_eq!(find("Inception", ArtKind::Poster).action, Action::SkipExists);
        let f = find("Inception", ArtKind::Fanart);
        assert_eq!(f.action, Action::Write);
        assert_eq!(f.dest.as_ref().unwrap(), &PathBuf::from(r"\\NAS\movie\Inception (2010)\fanart.jpg"));
        // Heat and Ronin share Collection\: named after the video file
        assert_eq!(
            find("Heat", ArtKind::Poster).dest.as_ref().unwrap(),
            &PathBuf::from(r"\\NAS\movie2\Collection\Heat (1995).jpg")
        );
        assert_eq!(
            find("Heat", ArtKind::Fanart).dest.as_ref().unwrap(),
            &PathBuf::from(r"\\NAS\movie2\Collection\Heat (1995)-fanart.jpg")
        );
        assert_eq!(find("Ronin", ArtKind::Fanart).action, Action::SkipNoArtwork);
        assert_eq!(find("Elsewhere", ArtKind::Poster).action, Action::SkipNoMapping);
        // replace backs up instead of skipping
        let rows = plan(&items, &maps(), true, &Probe { exists: &exists, dir_exists: &dir_ok, other_videos: &|_, _| false });
        assert_eq!(rows[0].action, Action::Replace);
        // missing folder
        let rows = plan(&items, &maps(), false, &Probe { exists: &exists, dir_exists: &|_| false, other_videos: &|_, _| false });
        assert!(rows.iter().all(|r| !r.action.writes()));
        assert!(rows.iter().any(|r| r.action == Action::SkipNoFolder));
    }

    #[test]
    fn library_root_and_other_videos_use_basename_names() {
        let items = parse_items(ITEMS_JSON).unwrap();
        // a movie lying directly in the mapped library root
        let mut loose = items[0].clone();
        loose.files = vec!["/mnt/pool/movie/Loose (2001).mkv".into()];
        let rows = plan(&[loose.clone()], &maps(), false, &Probe { exists: &|_| false, dir_exists: &|_| true, other_videos: &|_, _| false });
        assert_eq!(rows[0].dest.as_ref().unwrap(), &PathBuf::from(r"\\NAS\movie\Loose (2001).jpg"));
        // a folder that holds another video Plex does not know about
        let rows = plan(&items[..1], &maps(), false, &Probe { exists: &|_| false, dir_exists: &|_| true, other_videos: &|_, _| true });
        assert!(rows[0].dest.as_ref().unwrap().to_string_lossy().ends_with("Inception (2010).jpg"));
        // the real disk probe
        let d = tempfile::tempdir().unwrap();
        std::fs::write(d.path().join("A.mkv"), b"x").unwrap();
        std::fs::write(d.path().join("a.nfo"), b"x").unwrap();
        assert!(!folder_has_other_videos(d.path(), "a.MKV"));
        std::fs::write(d.path().join("B.mp4"), b"x").unwrap();
        assert!(folder_has_other_videos(d.path(), "A.mkv"));
    }

    #[test]
    fn existing_png_counts_as_existing_poster() {
        let items = parse_items(ITEMS_JSON).unwrap();
        let exists = |p: &Path| p.to_string_lossy().ends_with(r"Inception (2010)\poster.png");
        let rows = plan(&items[..1], &maps(), true, &Probe { exists: &exists, dir_exists: &|_| true, other_videos: &|_, _| false });
        // replace only swaps the same file name; a poster.png is never touched
        assert_eq!(rows[0].action, Action::SkipExists);
    }

    #[test]
    fn url_and_token_helpers() {
        assert_eq!(normalize_base_url("truenas:32400/").unwrap(), "http://truenas:32400");
        assert_eq!(normalize_base_url(" https://plex.local:32400/web/ ").unwrap(), "https://plex.local:32400/web");
        assert_eq!(normalize_base_url("http://h:32400/?X-Plex-Token=abc").unwrap(), "http://h:32400");
        assert!(normalize_base_url("").is_err());
        assert!(normalize_base_url("ftp://x").is_err());
        assert!(normalize_base_url("http://").is_err());
        assert_eq!(clean_token("  AbCdEf123456  "), "AbCdEf123456");
        assert_eq!(
            clean_token("http://h:32400/library/metadata/1?checkFiles=1&X-Plex-Token=Zz9yXw8vUt7s&foo=1"),
            "Zz9yXw8vUt7s"
        );
        assert_eq!(masked("Zz9yXw8vUt7s"), "Zz9…7s");
        assert_eq!(masked("short"), "•••••");
        assert_eq!(scrub("bad Zz9yXw8vUt7s here", "Zz9yXw8vUt7s"), "bad ••• here");
    }

    struct Fake {
        files: HashMap<String, Result<Vec<u8>, FetchError>>,
    }

    impl Fetch for Fake {
        fn get(&self, path: &str, _accept: &str) -> Result<Vec<u8>, FetchError> {
            self.files.get(path).cloned().unwrap_or(Err(FetchError::NotFound))
        }
    }

    fn jpeg(tag: u8) -> Vec<u8> {
        vec![0xFF, 0xD8, 0xFF, 0xE0, tag, 1, 2, 3]
    }

    #[test]
    fn export_never_overwrites_and_undo_removes_only_own_files() {
        let d = tempfile::tempdir().unwrap();
        let movie = d.path().join("nas/movie/Inception (2010)");
        std::fs::create_dir_all(&movie).unwrap();
        std::fs::write(movie.join("Inception (2010).mkv"), b"v").unwrap();
        std::fs::write(movie.join("poster.jpg"), b"OLD POSTER").unwrap();
        let maps = vec![Mapping { plex: "/mnt/pool/movie".into(), local: d.path().join("nas/movie").to_string_lossy().into() }];
        let items = parse_items(ITEMS_JSON).unwrap();
        let mut fake = Fake { files: HashMap::new() };
        fake.files.insert("/library/metadata/101/thumb/1700000001".into(), Ok(jpeg(1)));
        fake.files.insert("/library/metadata/101/art/1700000002".into(), Ok(jpeg(2)));
        let logs = d.path().join("settings");

        // 1) default: poster exists -> skipped, fanart written
        let rows = plan(&items, &maps, false, &Probe::disk());
        let rep = export(&rows, &fake, &logs, &AtomicBool::new(false), &mut |_, _, _| {});
        assert!(rep.errors.is_empty(), "{:?}", rep.errors);
        assert_eq!(rep.written, 1);
        assert_eq!(std::fs::read(movie.join("poster.jpg")).unwrap(), b"OLD POSTER");
        assert_eq!(std::fs::read(movie.join("fanart.jpg")).unwrap(), jpeg(2));
        let u = undo(&rep.log.unwrap()).unwrap();
        assert_eq!(u.deleted, 1);
        assert!(!movie.join("fanart.jpg").exists());
        assert_eq!(std::fs::read(movie.join("poster.jpg")).unwrap(), b"OLD POSTER");

        // 2) replace: old poster backed up, undo restores it
        let rows = plan(&items, &maps, true, &Probe::disk());
        let rep = export(&rows, &fake, &logs, &AtomicBool::new(false), &mut |_, _, _| {});
        assert!(rep.errors.is_empty(), "{:?}", rep.errors);
        assert_eq!((rep.written, rep.replaced), (1, 1));
        assert_eq!(std::fs::read(movie.join("poster.jpg")).unwrap(), jpeg(1));
        let log = rep.log.unwrap();
        assert_eq!(find_latest_log(&logs).unwrap(), log);
        // the user edits fanart.jpg after the export: undo leaves it alone
        std::fs::write(movie.join("fanart.jpg"), b"edited").unwrap();
        let u = undo(&log).unwrap();
        assert!(u.errors.is_empty(), "{:?}", u.errors);
        assert_eq!((u.deleted, u.restored), (1, 1));
        assert_eq!(u.kept, vec![movie.join("fanart.jpg")]);
        assert_eq!(std::fs::read(movie.join("poster.jpg")).unwrap(), b"OLD POSTER");
        assert!(movie.join("Inception (2010).mkv").is_file());
        assert!(!logs.join("artwork-backups").exists(), "empty backup folders are removed");
    }

    #[test]
    fn export_png_and_bad_token() {
        let d = tempfile::tempdir().unwrap();
        let movie = d.path().join("m/Inception (2010)");
        std::fs::create_dir_all(&movie).unwrap();
        let maps = vec![Mapping { plex: "/mnt/pool/movie".into(), local: d.path().join("m").to_string_lossy().into() }];
        let items = parse_items(ITEMS_JSON).unwrap();
        let mut fake = Fake { files: HashMap::new() };
        fake.files.insert("/library/metadata/101/thumb/1700000001".into(), Ok(b"\x89PNG\r\n\x1a\nrest".to_vec()));
        fake.files.insert("/library/metadata/101/art/1700000002".into(), Ok(b"<html>".to_vec()));
        let rows = plan(&items[..1], &maps, false, &Probe::disk());
        let rep = export(&rows, &fake, &d.path().join("s"), &AtomicBool::new(false), &mut |_, _, _| {});
        assert!(movie.join("poster.png").is_file());
        assert!(!movie.join("poster.jpg").exists());
        assert_eq!(rep.errors.len(), 1, "{:?}", rep.errors);
        let mut bad = Fake { files: HashMap::new() };
        bad.files.insert("/library/sections".into(), Err(FetchError::BadToken));
        let e = list_sections(&bad).unwrap_err();
        assert!(e.contains("401") && e.contains("X-Plex-Token"), "{e}");
    }

    /// A tiny local HTTP server standing in for Plex.
    #[cfg(feature = "net")]
    #[test]
    fn http_client_against_mock_server() {
        use std::io::{Read, Write};
        use std::net::TcpListener;
        let listener = TcpListener::bind("127.0.0.1:0").unwrap();
        let addr = listener.local_addr().unwrap();
        let server = std::thread::spawn(move || {
            let mut seen = Vec::new();
            for _ in 0..4 {
                let (mut s, _) = listener.accept().unwrap();
                let mut buf = vec![0u8; 8192];
                let n = s.read(&mut buf).unwrap();
                let req = String::from_utf8_lossy(&buf[..n]).to_string();
                let line = req.lines().next().unwrap_or("").to_string();
                let token_ok = req.lines().any(|l| l.eq_ignore_ascii_case("x-plex-token: secret-token-123"));
                let (status, ctype, body): (&str, &str, Vec<u8>) = if !token_ok {
                    ("401 Unauthorized", "text/html", b"<html>401</html>".to_vec())
                } else if line.starts_with("GET /library/sections ") {
                    ("200 OK", "application/json", SECTIONS_JSON.as_bytes().to_vec())
                } else if line.starts_with("GET /library/sections/1/all") {
                    ("200 OK", "application/json", ITEMS_JSON.as_bytes().to_vec())
                } else if line.starts_with("GET /library/metadata/101/thumb") {
                    ("200 OK", "image/jpeg", jpeg(7))
                } else {
                    ("404 Not Found", "text/plain", b"no".to_vec())
                };
                let head = format!(
                    "HTTP/1.1 {status}\r\nContent-Type: {ctype}\r\nContent-Length: {}\r\nConnection: close\r\n\r\n",
                    body.len()
                );
                s.write_all(head.as_bytes()).unwrap();
                s.write_all(&body).unwrap();
                seen.push(req);
            }
            seen
        });
        let base = normalize_base_url(&format!("127.0.0.1:{}", addr.port())).unwrap();
        let ok = http::PlexHttp::new(&base, "secret-token-123");
        let secs = list_sections(&ok).unwrap();
        assert_eq!(secs.iter().filter(|s| s.kind == "movie").count(), 2);
        let items = list_items(&ok, "1").unwrap();
        assert_eq!(items.len(), 4);
        assert_eq!(ok.get("/library/metadata/101/thumb/1700000001", "image/jpeg").unwrap(), jpeg(7));
        let bad = http::PlexHttp::new(&base, "wrong");
        let e = list_sections(&bad).unwrap_err();
        assert!(e.contains("401"), "{e}");
        assert!(!format!("{ok:?}").contains("secret"));
        let seen = server.join().unwrap();
        // the token never appears in a URL
        assert!(seen.iter().all(|r| !r.lines().next().unwrap().contains("secret")));
        // unreachable server: clear message, quick
        let dead = http::PlexHttp::new("http://127.0.0.1:9", "secret-token-123");
        let e = list_sections(&dead).unwrap_err();
        assert!(e.contains("Could not reach"), "{e}");
        assert!(!e.contains("secret"));
    }
}

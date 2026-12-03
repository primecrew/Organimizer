//! Optional OpenSubtitles download for the Movies & TV tab (3.1.5-test).
//!
//! * Off by default: nothing is sent until the user turns the option on,
//!   pastes their own API key, and clicks **Find missing subtitles**.
//! * The key, username and password live only in the portable settings
//!   file; they are never logged or written into a commit.
//! * Downloads are HTTPS only, capped at [`MAX_DOWNLOAD_BYTES`], checked
//!   to be a text subtitle, and saved as UTF-8. Nothing is executed.
//! * The HTTP client (ureq + rustls) is behind the `net` feature. JSON
//!   parsing and the moviehash are tested offline.

use std::io::{Read, Seek, SeekFrom};
use std::path::{Path, PathBuf};

use serde::Deserialize;

use crate::plan::Plan;
use crate::plex::{self, Kind, Row};

/// Official REST API (HTTPS only).
pub const API: &str = "https://api.opensubtitles.com/api/v1";
pub const WEBSITE: &str = "https://www.opensubtitles.com";
pub const SIGNUP_URL: &str = "https://www.opensubtitles.com/en/users/sign_up";
/// Where a user registers an application and copies their API key.
pub const CONSUMERS_URL: &str = "https://www.opensubtitles.com/en/consumers";
pub const ATTRIBUTION: &str =
    "This product uses the OpenSubtitles.com API but is not endorsed or certified by OpenSubtitles.com.";

/// First and last 64 KiB of the file are hashed (OpenSubtitles moviehash).
pub const HASH_CHUNK: u64 = 64 * 1024;
/// Refuse a subtitle payload larger than this (2 MiB).
pub const MAX_DOWNLOAD_BYTES: usize = 2 * 1024 * 1024;

/// Allowed hosts for the API and for temporary download links.
const ALLOWED_HOSTS: &[&str] = &[
    "api.opensubtitles.com",
    "vip-api.opensubtitles.com",
    "dl.opensubtitles.com",
    "download.opensubtitles.com",
];

/// API base URL. A debug override (localhost only) is for unit tests.
pub fn api_base() -> String {
    debug_override("ORGANIMIZER_OS_API").unwrap_or_else(|| API.to_string())
}

fn debug_override(var: &str) -> Option<String> {
    let v = std::env::var(var).ok()?;
    let v = v.trim().trim_end_matches('/').to_string();
    (v.starts_with("http://127.0.0.1:") || v.starts_with("http://localhost:")).then_some(v)
}

fn allowed_host(host: &str) -> bool {
    let h = host.trim().trim_end_matches('.').to_ascii_lowercase();
    ALLOWED_HOSTS.iter().any(|a| h == *a || h.ends_with(&format!(".{a}")))
}

/// True if `url` is HTTPS on an allowed OpenSubtitles host, or a localhost
/// HTTP address used only by unit tests.
pub fn url_is_allowed(url: &str) -> bool {
    let u = url.trim();
    if u.starts_with("http://127.0.0.1:") || u.starts_with("http://localhost:") {
        return true;
    }
    let Some(rest) = u.strip_prefix("https://") else {
        return false;
    };
    let host = rest.split('/').next().unwrap_or("").split(':').next().unwrap_or("");
    allowed_host(host)
}

/// "abcd…xyz" — for status text; never the whole key or password.
pub fn masked(secret: &str) -> String {
    let k = secret.trim();
    if k.chars().count() <= 8 {
        return "•".repeat(k.chars().count());
    }
    let start: String = k.chars().take(4).collect();
    let end: String = k.chars().rev().take(3).collect::<Vec<_>>().into_iter().rev().collect();
    format!("{start}…{end}")
}

/// Preferred languages from a settings string (`en`, `en,de`, `pt-BR`).
pub fn parse_languages(s: &str) -> Vec<String> {
    let mut out = Vec::new();
    for part in s.split([',', ';', ' ']) {
        let p = part.trim();
        if p.is_empty() {
            continue;
        }
        let tag = lang_tag(p);
        if !out.iter().any(|e: &String| e.eq_ignore_ascii_case(&tag)) {
            out.push(tag);
        }
    }
    if out.is_empty() {
        out.push("en".into());
    }
    out
}

/// File-name language tag (`en`, `pt-BR`) from an API / settings code.
pub fn lang_tag(code: &str) -> String {
    match code.trim().to_ascii_lowercase().replace('_', "-").as_str() {
        "eng" | "en" => "en".into(),
        "pb" | "pob" | "pt-br" | "ptbr" => "pt-BR".into(),
        "zh-cn" | "zh-hans" | "chi" => "zh".into(),
        other => other.to_string(),
    }
}

/// 16-character lowercase OpenSubtitles moviehash of a file, or an error
/// if the file is unreadable or smaller than 128 KiB.
pub fn moviehash(path: &Path) -> Result<String, String> {
    let mut f = std::fs::File::open(path).map_err(|e| format!("Cannot read {}: {e}", path.display()))?;
    let size = f.metadata().map_err(|e| format!("Cannot read size of {}: {e}", path.display()))?.len();
    hash_reader(&mut f, size)
}

fn hash_reader<R: Read + Seek>(r: &mut R, filesize: u64) -> Result<String, String> {
    if filesize < 2 * HASH_CHUNK {
        return Err(format!("File is too small for an OpenSubtitles hash (need at least {} bytes)", 2 * HASH_CHUNK));
    }
    let mut sum: u64 = filesize;
    for offset in [0, filesize - HASH_CHUNK] {
        r.seek(SeekFrom::Start(offset)).map_err(|e| format!("Cannot read file: {e}"))?;
        let mut buf = [0u8; HASH_CHUNK as usize];
        r.read_exact(&mut buf).map_err(|e| format!("Cannot read file: {e}"))?;
        for chunk in buf.chunks_exact(8) {
            let v = u64::from_le_bytes(chunk.try_into().expect("8 bytes"));
            sum = sum.wrapping_add(v);
        }
    }
    Ok(format!("{sum:016x}"))
}

/// Hash of an in-memory buffer (tests).
pub fn hash_bytes(data: &[u8]) -> Result<String, String> {
    use std::io::Cursor;
    hash_reader(&mut Cursor::new(data), data.len() as u64)
}

/// A subtitle the API offered for one video.
#[derive(Debug, Clone, PartialEq)]
pub struct Offer {
    pub video: PathBuf,
    /// Where the file will be saved (unique, Plex-style name).
    pub dest: PathBuf,
    pub file_id: u64,
    pub language: String,
    pub release: String,
    pub hash_match: bool,
    pub download_count: u64,
    pub hearing_impaired: bool,
    pub include: bool,
    pub moviehash: String,
}

/// Remaining daily downloads, when the API reported them.
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct Quota {
    pub remaining: Option<i64>,
    pub requests: Option<i64>,
    pub reset_time: Option<String>,
}

impl Quota {
    pub fn summary(&self) -> Option<String> {
        let rem = self.remaining?;
        let mut s = if rem == 1 {
            "1 OpenSubtitles download left today".into()
        } else {
            format!("{rem} OpenSubtitles downloads left today")
        };
        if let Some(t) = &self.reset_time
            && !t.is_empty()
        {
            s.push_str(&format!(" (resets {t})"));
        }
        Some(s)
    }
}

#[derive(Debug, Deserialize)]
struct SearchPage {
    #[serde(default)]
    data: Vec<SearchItem>,
}

#[derive(Debug, Deserialize)]
struct SearchItem {
    #[serde(default)]
    attributes: SearchAttrs,
}

#[derive(Debug, Default, Deserialize)]
struct SearchAttrs {
    #[serde(default)]
    language: Option<String>,
    #[serde(default)]
    download_count: Option<u64>,
    #[serde(default)]
    hearing_impaired: Option<serde_json::Value>,
    #[serde(default)]
    moviehash_match: Option<bool>,
    #[serde(default)]
    release: Option<String>,
    #[serde(default)]
    files: Vec<SearchFile>,
}

#[derive(Debug, Default, Deserialize)]
struct SearchFile {
    #[serde(default)]
    file_id: Option<u64>,
    #[serde(default)]
    file_name: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct SearchHit {
    pub file_id: u64,
    pub language: String,
    pub release: String,
    pub hash_match: bool,
    pub download_count: u64,
    pub hearing_impaired: bool,
}

fn json_flag(v: &Option<serde_json::Value>) -> bool {
    match v {
        Some(serde_json::Value::Bool(b)) => *b,
        Some(serde_json::Value::Number(n)) => n.as_i64().unwrap_or(0) != 0,
        Some(serde_json::Value::String(s)) => {
            let s = s.trim();
            s == "1" || s.eq_ignore_ascii_case("true") || s.eq_ignore_ascii_case("yes")
        }
        _ => false,
    }
}

/// Parse a `/subtitles` JSON body (unit-tested offline).
pub fn parse_search(json: &str) -> Result<Vec<SearchHit>, String> {
    let page: SearchPage = serde_json::from_str(json).map_err(|e| format!("OpenSubtitles search: bad JSON ({e})"))?;
    let mut out = Vec::new();
    for item in page.data {
        let a = item.attributes;
        let Some(f) = a.files.iter().find(|f| f.file_id.is_some()) else { continue };
        let Some(id) = f.file_id else { continue };
        let lang = lang_tag(a.language.as_deref().unwrap_or(""));
        if lang.is_empty() {
            continue;
        }
        let release = a
            .release
            .as_ref()
            .or(f.file_name.as_ref())
            .map(|s| s.trim().to_string())
            .unwrap_or_default();
        out.push(SearchHit {
            file_id: id,
            language: lang,
            release,
            hash_match: a.moviehash_match.unwrap_or(false),
            download_count: a.download_count.unwrap_or(0),
            hearing_impaired: json_flag(&a.hearing_impaired),
        });
    }
    Ok(out)
}

#[derive(Debug, Deserialize)]
struct DownloadResp {
    #[serde(default)]
    link: Option<String>,
    #[serde(default)]
    remaining: Option<i64>,
    #[serde(default)]
    requests: Option<i64>,
    #[serde(default)]
    reset_time: Option<String>,
    #[serde(default)]
    reset_time_utc: Option<String>,
    #[serde(default)]
    message: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct DownloadInfo {
    pub link: String,
    pub quota: Quota,
    pub message: Option<String>,
}

/// Parse a `POST /download` JSON body.
pub fn parse_download(json: &str) -> Result<DownloadInfo, String> {
    let d: DownloadResp = serde_json::from_str(json).map_err(|e| format!("OpenSubtitles download: bad JSON ({e})"))?;
    let link = d.link.unwrap_or_default();
    let link = link.trim().to_string();
    if link.is_empty() {
        return Err(d.message.unwrap_or_else(|| "OpenSubtitles did not return a download link".into()));
    }
    if !url_is_allowed(&link) {
        return Err("OpenSubtitles returned a download link that is not HTTPS on an allowed host".into());
    }
    Ok(DownloadInfo {
        link,
        quota: Quota {
            remaining: d.remaining,
            requests: d.requests,
            reset_time: d.reset_time.or(d.reset_time_utc),
        },
        message: d.message,
    })
}

#[derive(Debug, Deserialize)]
struct LoginResp {
    #[serde(default)]
    token: Option<String>,
    #[serde(default)]
    base_url: Option<String>,
    #[serde(default)]
    message: Option<String>,
}

#[derive(Debug, Clone, PartialEq)]
pub struct LoginInfo {
    pub token: String,
    /// Hostname only, if the API asked us to switch (must still be allowed).
    pub base_host: Option<String>,
}

pub fn parse_login(json: &str) -> Result<LoginInfo, String> {
    let d: LoginResp = serde_json::from_str(json).map_err(|e| format!("OpenSubtitles login: bad JSON ({e})"))?;
    let token = d.token.unwrap_or_default().trim().to_string();
    if token.is_empty() {
        return Err(d.message.unwrap_or_else(|| "OpenSubtitles login did not return a token".into()));
    }
    let base_host = d.base_url.and_then(|h| {
        let h = h.trim().trim_start_matches("https://").trim_start_matches("http://").trim_end_matches('/').to_string();
        allowed_host(&h).then_some(h)
    });
    Ok(LoginInfo { token, base_host })
}

/// Canonical `/subtitles` query string: lowercase values, parameters in
/// alphabetical order, IMDb ids without `tt` or leading zeros, spaces as `+`.
pub fn search_query(params: &[(&str, String)]) -> String {
    let mut pairs: Vec<(String, String)> = params
        .iter()
        .filter(|(_, v)| !v.is_empty())
        .map(|(k, v)| (k.to_string(), canonical_value(k, v)))
        .collect();
    pairs.sort_by(|a, b| a.0.cmp(&b.0));
    pairs
        .into_iter()
        .map(|(k, v)| format!("{}={}", encode(&k), encode(&v)))
        .collect::<Vec<_>>()
        .join("&")
}

fn canonical_value(key: &str, value: &str) -> String {
    let v = value.trim();
    if key == "imdb_id" || key == "parent_imdb_id" {
        let t = v.trim_start_matches("tt").trim_start_matches("TT");
        let t = t.trim_start_matches('0');
        return if t.is_empty() { "0".into() } else { t.to_ascii_lowercase() };
    }
    v.to_ascii_lowercase()
}

/// Encode a query value so spaces become `+` (the form the API caches).
pub fn encode(s: &str) -> String {
    let mut out = String::new();
    for b in s.as_bytes() {
        match *b {
            b'A'..=b'Z' | b'a'..=b'z' | b'0'..=b'9' | b'-' | b'_' | b'.' | b'~' => out.push(*b as char),
            b' ' => out.push('+'),
            _ => out.push_str(&format!("%{b:02X}")),
        }
    }
    out
}

/// Search parameters for one video (hash plus whatever identity we have).
pub fn search_params(
    hash: Option<&str>,
    languages: &[String],
    query: Option<&str>,
    tmdb_id: Option<u64>,
    imdb_id: Option<&str>,
    season: Option<u32>,
    episode: Option<u32>,
) -> Vec<(&'static str, String)> {
    let mut p = Vec::new();
    if let Some(e) = episode {
        p.push(("episode_number", e.to_string()));
    }
    if let Some(id) = imdb_id.filter(|s| !s.trim().is_empty()) {
        p.push(("imdb_id", id.to_string()));
    }
    if !languages.is_empty() {
        let langs: Vec<String> = languages.iter().map(|l| l.to_ascii_lowercase()).collect();
        p.push(("languages", langs.join(",")));
    }
    if let Some(h) = hash.filter(|s| !s.is_empty()) {
        p.push(("moviehash", h.to_ascii_lowercase()));
    }
    if let Some(q) = query.filter(|s| !s.trim().is_empty()) {
        p.push(("query", q.to_string()));
    }
    if let Some(s) = season {
        p.push(("season_number", s.to_string()));
    }
    if let Some(id) = tmdb_id {
        p.push(("tmdb_id", id.to_string()));
    }
    p
}

pub fn search_url(params: &[(&str, String)]) -> String {
    format!("{}/subtitles?{}", api_base(), search_query(params))
}

/// File-name search text from a title or a messy file stem.
pub fn query_from_name(name: &str) -> String {
    let s = name.trim();
    let s = s.rsplit_once('.').filter(|(_, ext)| ext.len() <= 5 && ext.chars().all(|c| c.is_ascii_alphanumeric())).map(|(a, _)| a).unwrap_or(s);
    s.replace(['.', '_'], " ").split_whitespace().collect::<Vec<_>>().join(" ").to_ascii_lowercase()
}

/// Pick the best hit for the user's language and SDH preference.
/// Hash matches win; then higher download counts. When SDH is off,
/// hearing-impaired tracks are only used if nothing else matches.
pub fn choose_best<'a>(hits: &'a [SearchHit], languages: &[String], include_sdh: bool) -> Option<&'a SearchHit> {
    let wanted: Vec<String> = languages.iter().map(|l| lang_tag(l)).collect();
    let matches_lang = |h: &&SearchHit| wanted.iter().any(|w| w.eq_ignore_ascii_case(&h.language));
    let mut pool: Vec<&SearchHit> = hits.iter().filter(matches_lang).collect();
    if pool.is_empty() {
        return None;
    }
    if !include_sdh {
        let no_hi: Vec<&SearchHit> = pool.iter().copied().filter(|h| !h.hearing_impaired).collect();
        if !no_hi.is_empty() {
            pool = no_hi;
        } else {
            return None;
        }
    }
    pool.sort_by(|a, b| {
        b.hash_match
            .cmp(&a.hash_match)
            .then(b.download_count.cmp(&a.download_count))
            .then(a.file_id.cmp(&b.file_id))
    });
    pool.into_iter().next()
}

pub fn video_dest_stem_dir(rows: &[Row], plan: &Plan, video_index: usize) -> Option<(PathBuf, String)> {
    let r = rows.get(video_index)?;
    if let Some(it) = plan.items.iter().find(|i| i.source == r.source && !i.dest_path.as_os_str().is_empty()) {
        let dir = it.dest_path.parent().map(Path::to_path_buf).unwrap_or_else(|| it.dest_dir.clone());
        let stem = it.dest_path.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
        if !stem.is_empty() {
            return Some((dir, stem));
        }
    }
    let dir = r.source.parent().map(Path::to_path_buf)?;
    let stem = r.source.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default();
    if stem.is_empty() { None } else { Some((dir, stem)) }
}

fn lang_of_tags(tags: &[String]) -> Option<String> {
    tags.iter().find(|t| !plex::is_sub_flag(t)).map(|t| lang_tag(t))
}

/// True if this video already has, or will have after ticked subtitle
/// pickup, a sidecar in one of `languages`.
pub fn has_sidecar_in_langs(rows: &[Row], plan: &Plan, video_index: usize, languages: &[String]) -> bool {
    let wanted: Vec<String> = languages.iter().map(|l| lang_tag(l)).collect();
    let lang_ok = |tags: &[String]| lang_of_tags(tags).is_some_and(|l| wanted.iter().any(|w| w.eq_ignore_ascii_case(&l)));
    for r in rows.iter().filter(|r| r.subtitle_of == Some(video_index)) {
        if !lang_ok(&r.sub_tags) {
            continue;
        }
        // Already next to the video, or a ticked pickup will put it there.
        let already_beside = r.source.parent() == rows.get(video_index).and_then(|v| v.source.parent());
        let planned = plan.items.iter().any(|i| {
            i.source == r.source
                && r.include
                && i.status != crate::plan::Status::Unchanged
                && !i.dest_path.as_os_str().is_empty()
        });
        if (already_beside && r.include) || planned || (already_beside && r.subtitle_of.is_some()) {
            // Even an unticked existing sidecar on disk still counts: the
            // video is not "missing" a sidecar of that language.
            if already_beside || planned {
                return true;
            }
        }
        if already_beside {
            return true;
        }
    }
    // Also look at planned dest names next to the video dest.
    if let Some((dir, stem)) = video_dest_stem_dir(rows, plan, video_index) {
        let prefix = format!("{stem}.");
        for i in &plan.items {
            if !i.dest_path.as_os_str().is_empty()
                && i.dest_path.parent() == Some(dir.as_path())
                && i.dest_path.extension().is_some_and(|e| plex::is_subtitle(&e.to_string_lossy()))
                && i.dest_path.file_name().is_some_and(|n| n.to_string_lossy().starts_with(&prefix))
            {
                return true;
            }
        }
    }
    false
}

/// Videos (not skipped) that have no sidecar in the preferred languages
/// after the current subtitle-pickup plan.
pub fn videos_missing_subtitles<'a>(rows: &'a [Row], plan: &Plan, languages: &[String]) -> Vec<(usize, &'a Row)> {
    rows.iter()
        .enumerate()
        .filter(|(_, r)| r.subtitle_of.is_none() && r.include && matches!(r.analysis.kind, Kind::Movie | Kind::Episode))
        .filter(|(i, _)| !has_sidecar_in_langs(rows, plan, *i, languages))
        .map(|(i, r)| (i, r))
        .collect()
}

/// Build a unique dest path beside the video: `<stem>.<lang>[.sdh].srt`.
pub fn dest_for(video_dir: &Path, video_stem: &str, language: &str, sdh: bool, reserved: &mut std::collections::HashSet<String>) -> PathBuf {
    let mut tags = vec![lang_tag(language)];
    if sdh {
        tags.push("sdh".into());
    }
    let (name, _) = plex::unique_subtitle_name(video_dir, video_stem, &tags, "srt", reserved, Path::new(""));
    let p = video_dir.join(&name);
    reserved.insert(crate::plan::key(&p));
    p
}

/// Does this look like a text subtitle (SRT / VTT / ASS / SSA)?
pub fn is_subtitle_payload(bytes: &[u8]) -> bool {
    if bytes.is_empty() || bytes.len() > MAX_DOWNLOAD_BYTES {
        return false;
    }
    if bytes.contains(&0) {
        return false;
    }
    let text = normalize_utf8(bytes);
    let t = text.trim_start_matches(['\u{feff}', ' ', '\t', '\r', '\n']);
    if t.is_empty() {
        return false;
    }
    let head = t.chars().take(800).collect::<String>();
    let low = head.to_ascii_lowercase();
    if low.starts_with("webvtt") || low.starts_with(";;") || low.contains("[script info]") || low.contains("[v4+ styles]") {
        return true;
    }
    // SRT: a cue index then a timestamp with `-->`.
    let mut lines = t.lines().map(|l| l.trim()).filter(|l| !l.is_empty());
    let first = lines.next().unwrap_or("");
    let second = lines.next().unwrap_or("");
    let looks_index = first.chars().all(|c| c.is_ascii_digit()) || first.contains("-->");
    let looks_time = first.contains("-->") || second.contains("-->");
    looks_index && looks_time
}

/// Decode bytes as UTF-8 (strip a BOM); if that fails, treat as Windows-1252.
pub fn normalize_utf8(bytes: &[u8]) -> String {
    let b = if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) { &bytes[3..] } else { bytes };
    match String::from_utf8(b.to_vec()) {
        Ok(s) => s,
        Err(_) => b.iter().map(|&c| {
            if c < 0x80 {
                c as char
            } else {
                // Latin-1 / Windows-1252 printable fallback (U+00C0–U+00FF for 0xC0–0xFF;
                // map C1 control bytes in 0x80–0x9F to the Windows-1252 characters).
                WINDOWS_1252[c as usize]
            }
        }).collect(),
    }
}

/// Unicode scalars for bytes 0x00–0xFF interpreted as Windows-1252.
const WINDOWS_1252: [char; 256] = {
    let mut t = ['\0'; 256];
    let mut i = 0;
    while i < 256 {
        t[i] = i as u8 as char;
        i += 1;
    }
    // 0x80–0x9F are Windows-1252 (not Latin-1).
    t[0x80] = '€';
    t[0x82] = '‚';
    t[0x83] = 'ƒ';
    t[0x84] = '„';
    t[0x85] = '…';
    t[0x86] = '†';
    t[0x87] = '‡';
    t[0x88] = 'ˆ';
    t[0x89] = '‰';
    t[0x8A] = 'Š';
    t[0x8B] = '‹';
    t[0x8C] = 'Œ';
    t[0x8E] = 'Ž';
    t[0x91] = '‘';
    t[0x92] = '’';
    t[0x93] = '“';
    t[0x94] = '”';
    t[0x95] = '•';
    t[0x96] = '–';
    t[0x97] = '—';
    t[0x98] = '˜';
    t[0x99] = '™';
    t[0x9A] = 'š';
    t[0x9B] = '›';
    t[0x9C] = 'œ';
    t[0x9E] = 'ž';
    t[0x9F] = 'Ÿ';
    t
};

pub fn error_text(status: u16, body: &str) -> String {
    let msg = body.trim();
    let parsed = serde_json::from_str::<serde_json::Value>(msg).ok();
    let detail = parsed.as_ref().and_then(|v| {
        v.get("message").or(v.get("error")).and_then(|x| x.as_str()).map(str::trim)
    }).filter(|s| !s.is_empty());
    match (status, detail) {
        (401, _) => "OpenSubtitles login failed (check the username and password).".into(),
        (403, Some(d)) => format!("OpenSubtitles refused the request: {d}"),
        (403, None) => "OpenSubtitles refused the request (check the API key and User-Agent).".into(),
        (406, _) => "OpenSubtitles daily download limit reached.".into(),
        (429, _) => "OpenSubtitles rate limit reached; wait a moment and try again.".into(),
        (_, Some(d)) => format!("OpenSubtitles error (HTTP {status}): {d}"),
        (_, None) => format!("OpenSubtitles error (HTTP {status})."),
    }
}

#[cfg(feature = "net")]
pub mod net {
    use super::*;
    use std::sync::{Mutex, MutexGuard};
    use std::time::{Duration, Instant};

    fn pace() {
        // Free tier: 5 requests/second. Stay well under it, and never
        // overlap two calls from this process.
        static LAST: Mutex<Option<Instant>> = Mutex::new(None);
        let mut g: MutexGuard<'_, Option<Instant>> = LAST.lock().unwrap_or_else(|e| e.into_inner());
        if let Some(t) = *g {
            let min = Duration::from_millis(250);
            if let Some(wait) = min.checked_sub(t.elapsed()) {
                std::thread::sleep(wait);
            }
        }
        *g = Some(Instant::now());
    }

    fn agent() -> ureq::Agent {
        ureq::AgentBuilder::new()
            .timeout(Duration::from_secs(20))
            .redirects(4)
            .user_agent(&format!("Organimizer v{}", env!("CARGO_PKG_VERSION")))
            .build()
    }

    fn apply_auth(req: ureq::Request, api_key: &str, token: Option<&str>) -> ureq::Request {
        let req = req
            .set("Api-Key", api_key.trim())
            .set("Accept", "application/json")
            .set("User-Agent", &format!("Organimizer v{}", env!("CARGO_PKG_VERSION")));
        if let Some(t) = token.filter(|s| !s.trim().is_empty()) {
            req.set("Authorization", &format!("Bearer {}", t.trim()))
        } else {
            req
        }
    }

    fn read_limited(resp: ureq::Response, max: usize) -> Result<Vec<u8>, String> {
        let mut r = resp.into_reader();
        let mut buf = Vec::new();
        let mut chunk = [0u8; 8192];
        loop {
            let n = r.read(&mut chunk).map_err(|e| format!("Download failed: {e}"))?;
            if n == 0 {
                break;
            }
            if buf.len() + n > max {
                return Err(format!("Download is larger than {} bytes; refused", max));
            }
            buf.extend_from_slice(&chunk[..n]);
        }
        Ok(buf)
    }

    fn send(req: ureq::Request, body: Option<&str>) -> Result<ureq::Response, String> {
        pace();
        let result = match body {
            Some(b) => req.send_string(b),
            None => req.call(),
        };
        match result {
            Ok(r) => Ok(r),
            Err(ureq::Error::Status(429, r)) => {
                let wait = r
                    .header("Retry-After")
                    .or_else(|| r.header("ratelimit-reset"))
                    .and_then(|v| v.trim().parse::<u64>().ok())
                    .unwrap_or(2)
                    .min(8);
                std::thread::sleep(Duration::from_secs(wait.max(1)));
                pace();
                // Caller should retry once at a higher level; surface the 429.
                let body = r.into_string().unwrap_or_default();
                Err(error_text(429, &body))
            }
            Err(ureq::Error::Status(code, r)) => {
                let body = r.into_string().unwrap_or_default();
                Err(error_text(code, &body))
            }
            Err(ureq::Error::Transport(t)) => Err(format!("Could not reach OpenSubtitles: {t}")),
        }
    }

    /// Log in (optional). On 401 the caller must stop using the same password.
    pub fn login(api_key: &str, username: &str, password: &str) -> Result<LoginInfo, String> {
        let url = format!("{}/login", api_base());
        if !url_is_allowed(&url) && !url.starts_with("http://127.0.0.1:") && !url.starts_with("http://localhost:") {
            return Err("Refusing to log in on a non-HTTPS address".into());
        }
        let body = serde_json::json!({
            "username": username.trim(),
            "password": password,
        })
        .to_string();
        let req = apply_auth(agent().post(&url).set("Content-Type", "application/json"), api_key, None);
        let resp = send(req, Some(&body))?;
        let text = resp.into_string().map_err(|e| format!("OpenSubtitles login: {e}"))?;
        parse_login(&text)
    }

    pub fn search(api_key: &str, token: Option<&str>, params: &[(&str, String)]) -> Result<Vec<SearchHit>, String> {
        let url = search_url(params);
        if !url_is_allowed(&url) && !url.starts_with("http://127.0.0.1:") && !url.starts_with("http://localhost:") {
            return Err("Refusing to search on a non-HTTPS address".into());
        }
        let req = apply_auth(agent().get(&url), api_key, token);
        let resp = send(req, None)?;
        let text = resp.into_string().map_err(|e| format!("OpenSubtitles search: {e}"))?;
        parse_search(&text)
    }

    /// Request a temporary download link, then fetch the subtitle bytes.
    pub fn download_subtitle(
        api_key: &str,
        token: Option<&str>,
        file_id: u64,
        api_host: Option<&str>,
    ) -> Result<(Vec<u8>, Quota), String> {
        let base = match api_host {
            Some(h) if allowed_host(h) => format!("https://{h}/api/v1"),
            _ => api_base(),
        };
        let url = format!("{base}/download");
        if !url_is_allowed(&url) && !url.starts_with("http://127.0.0.1:") && !url.starts_with("http://localhost:") {
            return Err("Refusing to request a download on a non-HTTPS address".into());
        }
        let body = serde_json::json!({"file_id": file_id, "sub_format": "srt"}).to_string();
        let req = apply_auth(agent().post(&url).set("Content-Type", "application/json"), api_key, token);
        let resp = send(req, Some(&body))?;
        let text = resp.into_string().map_err(|e| format!("OpenSubtitles download: {e}"))?;
        let info = parse_download(&text)?;
        if !url_is_allowed(&info.link) {
            return Err("Download link is not HTTPS on an allowed OpenSubtitles host".into());
        }
        let get = agent().get(&info.link);
        pace();
        let file = match get.call() {
            Ok(r) => r,
            Err(ureq::Error::Status(code, r)) => {
                let b = r.into_string().unwrap_or_default();
                return Err(error_text(code, &b));
            }
            Err(ureq::Error::Transport(t)) => return Err(format!("Could not download the subtitle: {t}")),
        };
        let bytes = read_limited(file, MAX_DOWNLOAD_BYTES)?;
        if !is_subtitle_payload(&bytes) {
            return Err("Downloaded file is not a text subtitle (SRT, VTT or ASS); nothing was saved".into());
        }
        Ok((bytes, info.quota))
    }
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::plan::{PlanItem, Status};
    use std::collections::HashSet;
    use std::io::Write;

    #[test]
    fn moviehash_adds_size_and_first_and_last_chunks() {
        let mut data = vec![0u8; 2 * HASH_CHUNK as usize];
        data[0..8].copy_from_slice(&1u64.to_le_bytes());
        let n = data.len();
        data[n - 8..].copy_from_slice(&2u64.to_le_bytes());
        // 131072 + 1 + 2 = 131075
        assert_eq!(hash_bytes(&data).unwrap(), "0000000000020003");
    }

    #[test]
    fn moviehash_rejects_short_files() {
        assert!(hash_bytes(&[0u8; 100]).is_err());
    }

    #[test]
    fn moviehash_matches_a_temp_file() {
        let mut data = vec![0u8; 2 * HASH_CHUNK as usize];
        data[8..16].copy_from_slice(&0x1111u64.to_le_bytes());
        let want = hash_bytes(&data).unwrap();
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("clip.mkv");
        std::fs::write(&p, &data).unwrap();
        assert_eq!(moviehash(&p).unwrap(), want);
    }

    #[test]
    fn search_query_is_canonical() {
        let q = search_query(&[
            ("moviehash", "8E245D9679D31E12".into()),
            ("languages", "EN".into()),
            ("query", "The Matrix".into()),
            ("imdb_id", "tt0133093".into()),
        ]);
        assert_eq!(q, "imdb_id=133093&languages=en&moviehash=8e245d9679d31e12&query=the+matrix");
        assert!(q.find("imdb_id") < q.find("languages"));
    }

    #[test]
    fn parse_languages_defaults_to_en() {
        assert_eq!(parse_languages(""), vec!["en"]);
        assert_eq!(parse_languages("EN, pt-br, de"), vec!["en", "pt-BR", "de"]);
    }

    #[test]
    fn parse_search_and_choose_hash_match() {
        let json = r#"{
          "data": [
            {"attributes":{"language":"en","download_count":10,"hearing_impaired":false,"moviehash_match":false,
              "release":"Name.Only","files":[{"file_id":1,"file_name":"a.srt"}]}},
            {"attributes":{"language":"en","download_count":3,"hearing_impaired":false,"moviehash_match":true,
              "release":"Exact.Hash","files":[{"file_id":2,"file_name":"b.srt"}]}},
            {"attributes":{"language":"en","download_count":99,"hearing_impaired":true,"moviehash_match":true,
              "release":"Exact.SDH","files":[{"file_id":3,"file_name":"c.srt"}]}}
          ]
        }"#;
        let hits = parse_search(json).unwrap();
        assert_eq!(hits.len(), 3);
        let best = choose_best(&hits, &["en".into()], false).unwrap();
        assert_eq!(best.file_id, 2);
        assert!(best.hash_match);
        let with_sdh = choose_best(&hits, &["en".into()], true).unwrap();
        // hash match + higher download_count among remaining (3 has 99 but HI;
        // with SDH on, id 3 wins on count among hash matches).
        assert_eq!(with_sdh.file_id, 3);
    }

    #[test]
    fn choose_best_skips_other_languages() {
        let json = r#"{"data":[{"attributes":{"language":"fr","download_count":9,"moviehash_match":true,"files":[{"file_id":9}]}}]}"#;
        let hits = parse_search(json).unwrap();
        assert!(choose_best(&hits, &["en".into()], true).is_none());
    }

    #[test]
    fn parse_download_rejects_http_link() {
        let err = parse_download(r#"{"link":"http://evil.example/x.srt","remaining":3}"#).unwrap_err();
        assert!(err.to_lowercase().contains("https") || err.to_lowercase().contains("allowed"));
    }

    #[test]
    fn parse_download_accepts_https_and_quota() {
        let d = parse_download(
            r#"{"link":"https://dl.opensubtitles.com/tmp/a.srt","remaining":7,"requests":3,"reset_time":"24 hours"}"#,
        )
        .unwrap();
        assert_eq!(d.quota.remaining, Some(7));
        assert!(d.quota.summary().unwrap().contains("7"));
        assert!(d.link.starts_with("https://"));
    }

    #[test]
    fn parse_login_requires_token() {
        assert!(parse_login(r#"{"message":"no"}"#).is_err());
        let l = parse_login(r#"{"token":"abc","base_url":"vip-api.opensubtitles.com"}"#).unwrap();
        assert_eq!(l.token, "abc");
        assert_eq!(l.base_host.as_deref(), Some("vip-api.opensubtitles.com"));
        // unknown host is ignored (we keep talking to the official API)
        let l2 = parse_login(r#"{"token":"abc","base_url":"evil.example"}"#).unwrap();
        assert!(l2.base_host.is_none());
    }

    #[test]
    fn payload_detects_srt_vtt_ass_and_rejects_binary() {
        let srt = "1\n00:00:01,000 --> 00:00:02,000\nHello\n";
        assert!(is_subtitle_payload(srt.as_bytes()));
        assert!(is_subtitle_payload(b"WEBVTT\n\n00:00:01.000 --> 00:00:02.000\nHi\n"));
        assert!(is_subtitle_payload(b"[Script Info]\nTitle: x\n"));
        assert!(!is_subtitle_payload(&[0, 1, 2, 3, 4, 0]));
        assert!(!is_subtitle_payload(b"MZ\x90\x00not a subtitle"));
        let mut big = vec![b'A'; MAX_DOWNLOAD_BYTES + 1];
        assert!(!is_subtitle_payload(&big));
        big.truncate(10);
        assert!(!is_subtitle_payload(&big));
        let with_bom = ["\u{feff}", srt].concat();
        assert!(is_subtitle_payload(with_bom.as_bytes()));
    }

    #[test]
    fn normalize_strips_utf8_bom_and_maps_latin1() {
        let mut v = vec![0xEF, 0xBB, 0xBF];
        v.extend(b"1\n00:00:01,000 --> 00:00:02,000\nHi\n");
        assert!(normalize_utf8(&v).starts_with('1'));
        assert_eq!(normalize_utf8(&[0xE9]), "é"); // Latin-1 é
    }

    #[test]
    fn masked_never_shows_the_whole_secret() {
        let k = "abcdefghijklmnopqrstuvwxyz";
        let m = masked(k);
        assert!(m.contains('…'));
        assert!(!m.contains("abcdefghij"));
        assert_eq!(masked("ab"), "••");
    }

    #[test]
    fn query_from_name_cleans_scene_stems() {
        assert_eq!(query_from_name("The.Matrix.1999.1080p.mkv"), "the matrix 1999 1080p");
    }

    #[test]
    fn dest_name_is_plex_style_and_never_en_paren() {
        let d = tempfile::tempdir().unwrap();
        let mut reserved = HashSet::new();
        let a = dest_for(d.path(), "Show - s01e01", "en", false, &mut reserved);
        let b = dest_for(d.path(), "Show - s01e01", "en", true, &mut reserved);
        let c = dest_for(d.path(), "Show - s01e01", "en", false, &mut reserved);
        assert_eq!(a.file_name().unwrap(), "Show - s01e01.en.srt");
        assert_eq!(b.file_name().unwrap(), "Show - s01e01.en.sdh.srt");
        let cname = c.file_name().unwrap().to_string_lossy();
        assert!(!cname.contains(" (1)"));
        assert!(cname.contains(".en"));
    }

    fn touch(p: &Path) {
        if let Some(d) = p.parent() {
            std::fs::create_dir_all(d).unwrap();
        }
        std::fs::File::create(p).unwrap().write_all(b"x").unwrap();
    }

    fn row(path: PathBuf, kind: Kind, sub_of: Option<usize>, tags: &[&str], include: bool) -> Row {
        let mut a = plex::Analysis::new(kind);
        a.title = "Show".into();
        a.season = Some(1);
        a.episode = Some(1);
        Row {
            source: path,
            include,
            detected: a.clone(),
            analysis: a,
            subtitle_of: sub_of,
            sub_tags: tags.iter().map(|s| s.to_string()).collect(),
            sub_reason: None,
            duration: None,
        }
    }

    #[test]
    fn missing_skips_videos_that_already_have_or_will_have_a_sidecar() {
        let d = tempfile::tempdir().unwrap();
        let v1 = d.path().join("Show - s01e01.mkv");
        let v2 = d.path().join("Show - s01e02.mkv");
        let existing = d.path().join("Show - s01e01.en.srt");
        let from_subs = d.path().join("Subs/foo.srt");
        touch(&v1);
        touch(&v2);
        touch(&existing);
        touch(&from_subs);
        let rows = vec![
            row(v1.clone(), Kind::Episode, None, &[], true),
            row(v2.clone(), Kind::Episode, None, &[], true),
            row(existing, Kind::Episode, Some(0), &["en"], true),
            row(from_subs.clone(), Kind::Episode, Some(1), &["en"], true),
        ];
        let mut item = PlanItem::new(from_subs);
        item.dest_path = d.path().join("Show - s01e02.en.srt");
        item.status = Status::Move;
        let plan = Plan { root: d.path().to_path_buf(), items: vec![item] };
        let missing = videos_missing_subtitles(&rows, &plan, &["en".into()]);
        assert!(missing.is_empty(), "both episodes are covered: {missing:?}");
        // If the pickup row is not included and there is no sidecar on disk:
        let mut rows2 = rows.clone();
        rows2[3].include = false;
        let plan2 = Plan { root: d.path().to_path_buf(), items: vec![] };
        let missing2 = videos_missing_subtitles(&rows2, &plan2, &["en".into()]);
        assert_eq!(missing2.len(), 1);
        assert_eq!(missing2[0].1.source, v2);
    }

    #[test]
    fn url_allows_https_opensubtitles_only() {
        assert!(url_is_allowed("https://api.opensubtitles.com/api/v1/subtitles"));
        assert!(url_is_allowed("https://dl.opensubtitles.com/x.srt"));
        assert!(!url_is_allowed("http://api.opensubtitles.com/api/v1/subtitles"));
        assert!(!url_is_allowed("https://evil.example/x.srt"));
    }
}

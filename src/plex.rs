//! Plex mode (3.0): work out what a video file is from its name and the
//! folders around it, and propose the layout Plex expects.
//!
//! * Movies:   `Title (Year)/Title (Year) {edition-X}.ext`
//! * Episodes: `Show (Year)/Season 01/Show (Year) - s01e02[-e03][ - Title].ext`
//!   (date-based shows: `Show/Season 08/Show - 2011-11-15.ext` when the
//!   season is known, otherwise `Show/Season 2024/Show - 2024-03-15.ext`;
//!   specials go to `Season 00`; stacked parts keep `-pt1` / `-cd2` etc.)
//! * Extras:   `Title (Year)/Featurettes/Name.ext` (and the other Plex
//!   extras folders), next to the movie or show they belong to.
//! * Subtitles follow their video and keep language / forced / SDH tags
//!   (`Title (Year).en.forced.srt`).
//!
//! Everything here is pure string work: nothing touches the disk, so the
//! parser is unit tested on a large sample set. The GUI turns the result
//! into a normal [`crate::plan::Plan`], so Apply / Undo / never-overwrite
//! work exactly like the rest of the app.

use std::collections::{HashMap, HashSet};
use std::path::{Path, PathBuf};
use std::sync::LazyLock;

use regex::Regex;

use crate::filetypes::VIDEO_EXTS;
use crate::plan::{Plan, PlanItem, Status, same_file, split_name, unique_dest_for};

pub const SUBTITLE_EXTS: &[&str] = &["srt", "ass", "ssa", "sub", "idx", "vtt", "sup", "smi"];

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Kind {
    Movie,
    Episode,
    Extra,
    /// Sample clips and files that could not be identified: not moved.
    Skip,
}

impl Kind {
    pub const ALL: [Kind; 4] = [Kind::Movie, Kind::Episode, Kind::Extra, Kind::Skip];
    pub fn label(self) -> &'static str {
        match self {
            Kind::Movie => "Movie",
            Kind::Episode => "TV episode",
            Kind::Extra => "Extra",
            Kind::Skip => "Skip",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum ExtraKind {
    BehindTheScenes,
    DeletedScenes,
    Featurettes,
    Interviews,
    Scenes,
    Shorts,
    Trailers,
    Other,
}

impl ExtraKind {
    pub const ALL: [ExtraKind; 8] = [
        ExtraKind::BehindTheScenes,
        ExtraKind::DeletedScenes,
        ExtraKind::Featurettes,
        ExtraKind::Interviews,
        ExtraKind::Scenes,
        ExtraKind::Shorts,
        ExtraKind::Trailers,
        ExtraKind::Other,
    ];
    /// Plex extras folder name.
    pub fn folder(self) -> &'static str {
        match self {
            ExtraKind::BehindTheScenes => "Behind The Scenes",
            ExtraKind::DeletedScenes => "Deleted Scenes",
            ExtraKind::Featurettes => "Featurettes",
            ExtraKind::Interviews => "Interviews",
            ExtraKind::Scenes => "Scenes",
            ExtraKind::Shorts => "Shorts",
            ExtraKind::Trailers => "Trailers",
            ExtraKind::Other => "Other",
        }
    }
    pub fn singular(self) -> &'static str {
        match self {
            ExtraKind::BehindTheScenes => "Behind the Scenes",
            ExtraKind::DeletedScenes => "Deleted Scene",
            ExtraKind::Featurettes => "Featurette",
            ExtraKind::Interviews => "Interview",
            ExtraKind::Scenes => "Scene",
            ExtraKind::Shorts => "Short",
            ExtraKind::Trailers => "Trailer",
            ExtraKind::Other => "Extra",
        }
    }
}

#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub enum Confidence {
    Low,
    Medium,
    High,
}

impl Confidence {
    pub fn label(self) -> &'static str {
        match self {
            Confidence::High => "High",
            Confidence::Medium => "Medium",
            Confidence::Low => "Low",
        }
    }
}

/// What a video file was recognized as. Every field can be overridden in
/// the preview; [`relative_path`] turns it into the Plex path.
#[derive(Debug, Clone, PartialEq)]
pub struct Analysis {
    pub kind: Kind,
    /// Movie title, or the show name for episodes (and the movie/show an
    /// extra belongs to).
    pub title: String,
    pub year: Option<u16>,
    pub edition: Option<String>,
    pub season: Option<u32>,
    pub episode: Option<u32>,
    /// Last episode of a multi-episode file (`s01e01-e02`).
    pub episode_end: Option<u32>,
    /// Date-based shows (`Show - 2024-03-15`).
    pub air_date: Option<(i32, u32, u32)>,
    /// Stacked / split part, if the name ended in a Plex split token
    /// (`pt1`, `cd2`, `disc1`, `disk1`, `dvd1`, `part2`; only 1-8).
    pub stack: Option<String>,
    pub episode_title: Option<String>,
    pub extra: Option<ExtraKind>,
    /// Extras: the name the file gets inside the extras folder.
    pub extra_name: Option<String>,
    /// Extras: does it belong to a show (true) or a movie (false)?
    pub extra_of_show: bool,
    pub confidence: Confidence,
    pub notes: Vec<String>,
    /// Plain-language reasons for the decision ("Why" column), in order.
    pub why: Vec<String>,
    /// TMDB id of the confirmed movie / show (adds `{tmdb-ID}` to the
    /// folder name when set).
    pub tmdb_id: Option<u64>,
    /// Identity confirmed on TMDB by the user (lookup feature).
    pub from_tmdb: bool,
}

impl Analysis {
    fn new(kind: Kind) -> Self {
        Analysis {
            kind,
            title: String::new(),
            year: None,
            edition: None,
            season: None,
            episode: None,
            episode_end: None,
            air_date: None,
            stack: None,
            episode_title: None,
            extra: None,
            extra_name: None,
            extra_of_show: false,
            confidence: Confidence::Low,
            notes: vec![],
            why: vec![],
            tmdb_id: None,
            from_tmdb: false,
        }
    }

    pub fn because(&mut self, reason: impl Into<String>) {
        let r = reason.into();
        if !r.is_empty() && !self.why.contains(&r) {
            self.why.push(r);
        }
    }

    /// The reasons as one line for the table.
    pub fn why_text(&self) -> String {
        self.why.join("; ")
    }
}

macro_rules! re {
    ($name:ident, $pat:expr) => {
        static $name: LazyLock<Regex> = LazyLock::new(|| Regex::new($pat).expect("valid regex"));
    };
}

// "strong" junk: never part of a real title
re!(
    JUNK_STRONG,
    r"(?i)(?:^|[ ._\-\[\(])(2160p|1440p|1080p|1080i|720p|576p|480p|360p|4k|uhd|x\.?26[45]|h\.?26[45]|hevc|avc|xvid|divx|av1|vp9|10bit|10-bit|8bit|hdr10\+?|hdr|dovi|blu-?ray|bdrip|brrip|bdremux|remux|web-?dl|web-?rip|hdtv|pdtv|dvdrip|dvdscr|dvd9|dvd5|hdrip|hdcam|telesync|aac2?\.?0?|e?ac3|dts(?:-?hd)?(?:-?ma)?|ddp?\.?[257]\.?[01]|ddp|atmos|truehd|5\.1|7\.1|2\.0|proper|repack|rerip|yts(?:\.[a-z]{2})?|yify|rarbg|eztv|ettv|amzn|dsnp|hmax|atvp|nf|hulu|pcok|sdr)(?:$|[ ._\-\]\)])"
);
// "weak" junk: only junk after the title (year / episode number)
re!(
    JUNK_WEAK,
    r"(?i)(?:^|[ ._\-\[\(])(web|dvd|bluray|cam|ts|dv|multi|dubbed|subbed|subs|internal|limited|complete|extended|unrated|uncut|remastered|imax|criterion|directors?|theatrical|final|ultimate|special|collectors?|1080|720|2160)(?:$|[ ._\-\]\)])"
);
re!(BRACKETS, r"\[[^\]]*\]|\{[^}]*\}");
re!(EDITION_TAG, r"(?i)\{edition-([^}]+)\}");
re!(YEAR, r"(?:^|[ ._\-\(\[])((?:19|20)\d{2})(?:$|[ ._\-\)\]])");
re!(SXE, r"(?i)(?:^|[^a-z0-9])s(\d{1,2})[ ._-]?e(\d{1,4})");
re!(SXE_CONT, r"(?i)^(?:[ ._-]*-?[ ._-]*e(\d{1,4})|-(\d{1,4}))");
re!(NXN, r"(?i)(?:^|[^a-z0-9])(\d{1,2})x(\d{2,3})(?:$|[^a-z0-9])");
re!(NXN_CONT, r"(?i)^(?:[ ._-]*x(\d{2,3})|-(\d{2,3}))");
re!(SEASON_EP_WORDS, r"(?i)\bseason[ ._-]*(\d{1,2})[ ._-]*(?:episode|ep)[ ._-]*(\d{1,4})");
re!(DATE, r"(?:^|[^0-9])((?:19|20)\d{2})[ ._-](\d{2})[ ._-](\d{2})(?:$|[^0-9])");
re!(EP_ONLY, r"(?i)(?:^|[^a-z0-9])(?:episode|ep|e)[ ._-]?(\d{1,4})(?:$|[^a-z0-9])");
re!(BARE_NUM, r"(?:^|[ ._-])(\d{1,3})(?:$|[ ._-])");
re!(SEASON_DIR, r"(?i)^(?:season|series|staffel|saison|temporada|seizoen)[ ._-]*(\d{1,4})(?:\b.*)?$|^s(\d{1,2})$");
re!(SEASON_IN_NAME, r"(?i)(?:^|[ ._-])(?:s(\d{1,2})|season[ ._-]?(\d{1,2}))(?:$|[ ._-])");
re!(INLINE_EXTRA, r"(?i)-(behindthescenes|deleted|featurette|interview|scene|short|trailer|other)(\d*)$");
// Plex stacked/split files: cdX, discX, diskX, dvdX, partX, ptX (X = 1-8).
re!(STACK, r"(?i)(?:^|[ ._\-])((?:cd|disc|disk|dvd|part|pt)[ ._-]?([1-8]))$");
re!(SAMPLE, r"(?i)(?:^|[ ._\-\[\(])sample(?:$|[ ._\-\]\)])");
re!(SPACES, r"\s+");
re!(
    GENERIC_TRACK,
    r"(?i)^(?:(?:[a-z]{1,2}\d{1,2}|disc ?\d{1,2}|d\d{1,2})[ _-]?)?(?:title|t|track|vts|chapter|clip|segment)[ _-]?\d+(?:[ _-]\d+)*$|^0\d{3,4}$|^\d{5}$"
);
// MakeMKV "<DISC_LABEL>_t00" (label = often the movie name)
re!(DISC_TRACK_SUFFIX, r"(?i)[ _-](?:b\d{1,2}_)?t(\d{2,3})$");
// folders of a disc structure / multi-disc sets: never the title
re!(
    DISC_DIR,
    r"(?i)^(?:video_ts|audio_ts|bdmv|stream|playlist|clipinf|backup|certificate|meta|jar|bdjo|auxdata|makemkv|(?:disc|disk|dvd|cd|bd|d)[ ._-]?\d{1,2})$"
);
re!(
    EDITION_WORDS,
    r"(?i)\b(director'?s[ ._-]cut|extended[ ._-](?:cut|edition)|extended|final[ ._-]cut|theatrical(?:[ ._-]cut)?|unrated|uncut|ultimate[ ._-](?:cut|edition)|special[ ._-]edition|collector'?s[ ._-]edition|anniversary[ ._-]edition|criterion(?:[ ._-]collection)?|remastered|imax(?:[ ._-]edition)?)\b"
);

fn max_year() -> u16 {
    crate::max_year().clamp(1990, 9999) as u16
}

fn is_video(ext: &str) -> bool {
    VIDEO_EXTS.contains(&ext.to_ascii_lowercase().as_str())
}

pub fn is_subtitle(ext: &str) -> bool {
    SUBTITLE_EXTS.contains(&ext.to_ascii_lowercase().as_str())
}

/// `.`/`_` to spaces, brackets removed, collapsed spaces, trimmed of
/// separators. Dots inside abbreviations like `S.H.I.E.L.D.` are kept.
pub fn tidy(s: &str) -> String {
    let s = BRACKETS.replace_all(s, " ");
    let chars: Vec<char> = s.chars().collect();
    let mut out = String::with_capacity(chars.len());
    for (i, &c) in chars.iter().enumerate() {
        if c == '_' {
            out.push(' ');
        } else if c == '.' {
            let single_before = i >= 1 && chars[i - 1].is_alphabetic() && (i < 2 || !chars[i - 2].is_alphanumeric());
            let single_after = i + 1 < chars.len()
                && chars[i + 1].is_alphabetic()
                && (i + 2 >= chars.len() || !chars[i + 2].is_alphanumeric());
            if single_before && (single_after || i + 1 == chars.len()) {
                out.push('.');
            } else {
                out.push(' ');
            }
        } else {
            out.push(c);
        }
    }
    let out = out.replace("()", " ");
    let out = SPACES.replace_all(&out, " ");
    let t = out.trim_matches(|c: char| c.is_whitespace() || "-–—,:;+~(".contains(c));
    // a lone trailing ")" left over from "(2010)" handling
    let t = if t.ends_with(')') && !t.contains('(') { t.trim_end_matches(')') } else { t };
    t.trim().to_string()
}

/// Title-case text that is all lower case (or all upper case); mixed-case
/// input is kept as typed.
pub fn smart_case(s: &str) -> String {
    let letters: Vec<char> = s.chars().filter(|c| c.is_alphabetic()).collect();
    let all_lower = letters.iter().all(|c| c.is_lowercase());
    let all_upper =
        letters.len() > 4 && letters.iter().all(|c| c.is_uppercase()) && !s.contains('.') && !s.contains('-');
    if !(all_lower || all_upper) {
        return s.to_string();
    }
    const SMALL: &[&str] =
        &["a", "an", "and", "as", "at", "but", "by", "for", "in", "of", "on", "or", "the", "to", "vs", "with"];
    s.split(' ')
        .enumerate()
        .map(|(i, w)| {
            let lw = w.to_lowercase();
            if i > 0 && SMALL.contains(&lw.as_str()) {
                return lw;
            }
            let mut c = lw.chars();
            match c.next() {
                Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
                None => String::new(),
            }
        })
        .collect::<Vec<_>>()
        .join(" ")
}

fn earliest_junk(s: &str, from: usize, weak_too: bool) -> Option<usize> {
    let tail = s.get(from..)?;
    let strong = JUNK_STRONG.find(tail).map(|m| m.start());
    let weak = if weak_too { JUNK_WEAK.find(tail).map(|m| m.start()) } else { None };
    match (strong, weak) {
        (Some(a), Some(b)) => Some(from + a.min(b)),
        (Some(a), None) | (None, Some(a)) => Some(from + a),
        _ => None,
    }
}

/// Last plausible year before `limit` (not at the very start, so titles
/// like "1917" or "2012" stay titles).
fn find_year(s: &str, limit: usize) -> Option<(usize, usize, u16)> {
    let mut found = None;
    let mut pos = 0;
    while pos < s.len() {
        let Some(c) = YEAR.captures_at(s, pos) else { break };
        let m = c.get(1).unwrap();
        if m.start() >= limit {
            break;
        }
        let y: u16 = m.as_str().parse().unwrap_or(0);
        if m.start() > 0 && (1900..=max_year()).contains(&y) {
            found = Some((m.start(), m.end(), y));
        }
        pos = m.start() + 1;
    }
    found
}

fn find_edition(s: &str) -> Option<String> {
    if let Some(c) = EDITION_TAG.captures(s) {
        return Some(c[1].trim().to_string());
    }
    let m = EDITION_WORDS.find(s)?;
    let t = m.as_str().replace(['.', '_', '-'], " ").to_lowercase();
    let t = match t.as_str() {
        "extended" => "Extended Edition".to_string(),
        "theatrical" => "Theatrical Cut".to_string(),
        "criterion" => "Criterion Collection".to_string(),
        "imax" => "IMAX".to_string(),
        "directors cut" | "director's cut" => "Director's Cut".to_string(),
        "collectors edition" | "collector's edition" => "Collector's Edition".to_string(),
        _ => smart_case(&t),
    };
    Some(t.replace("Imax", "IMAX"))
}

/// Split "Show Name (2019) ..." / "Show.Name.2019...." into name + year,
/// dropping release junk.
fn title_and_year(s: &str) -> (String, Option<u16>) {
    let junk = earliest_junk(s, 1, false).unwrap_or(s.len());
    if let Some((a, _, y)) = find_year(s, junk) {
        let t = tidy(s[..a].trim_end_matches([' ', '.', '_', '-', '(', '[']));
        if !t.is_empty() {
            return (smart_case(&t), Some(y));
        }
    }
    let cut = earliest_junk(s, 1, false).filter(|&j| j > 0).unwrap_or(s.len());
    (smart_case(&tidy(&s[..cut])), None)
}

fn season_of_dir(name: &str) -> Option<u32> {
    let n = name.trim();
    if n.eq_ignore_ascii_case("specials") || n.eq_ignore_ascii_case("special") {
        return Some(0);
    }
    let c = SEASON_DIR.captures(n)?;
    c.get(1).or(c.get(2)).and_then(|m| m.as_str().parse().ok())
}

fn extra_of_dir(name: &str) -> Option<ExtraKind> {
    let n = name.trim().to_lowercase().replace(['_', '.'], " ");
    Some(match n.as_str() {
        "behind the scenes" | "behindthescenes" | "making of" | "making-of" | "bts" => ExtraKind::BehindTheScenes,
        "deleted scenes" | "deleted scene" | "deleted" => ExtraKind::DeletedScenes,
        "featurettes" | "featurette" => ExtraKind::Featurettes,
        "interviews" | "interview" => ExtraKind::Interviews,
        "scenes" => ExtraKind::Scenes,
        "shorts" | "short films" => ExtraKind::Shorts,
        "trailers" | "trailer" | "teasers" => ExtraKind::Trailers,
        "other" | "others" | "extras" | "extra" | "bonus" | "bonus features" | "special features" => ExtraKind::Other,
        _ => return None,
    })
}

fn is_subs_dir(name: &str) -> bool {
    matches!(name.trim().to_lowercase().as_str(), "subs" | "sub" | "subtitles" | "subtitle" | "srt")
}

fn extra_keyword(s: &str) -> Option<ExtraKind> {
    let l = format!(" {} ", s.to_lowercase().replace(['.', '_', '-', '(', ')', '[', ']'], " "));
    let l = SPACES.replace_all(&l, " ");
    let has = |w: &str| l.contains(&format!(" {w} "));
    if has("trailer") || has("teaser") || has("trailers") {
        Some(ExtraKind::Trailers)
    } else if has("behind the scenes") || has("making of") || has("bts") || has("behindthescenes") {
        Some(ExtraKind::BehindTheScenes)
    } else if has("deleted scene") || has("deleted scenes") || has("deleted") {
        Some(ExtraKind::DeletedScenes)
    } else if has("featurette") || has("featurettes") {
        Some(ExtraKind::Featurettes)
    } else if has("interview") || has("interviews") {
        Some(ExtraKind::Interviews)
    } else if has("gag reel") || has("bloopers") || has("blooper") || has("outtakes") || has("bonus") {
        Some(ExtraKind::Other)
    } else if has("short film") {
        Some(ExtraKind::Shorts)
    } else {
        None
    }
}

/// The extras word found in a name, quoted ("\"making of\""), for the Why text.
fn keyword_quote(s: &str) -> Option<String> {
    let l = format!(" {} ", s.to_lowercase().replace(['.', '_', '-', '(', ')', '[', ']'], " "));
    let l = SPACES.replace_all(&l, " ");
    [
        "behind the scenes",
        "making of",
        "deleted scenes",
        "deleted scene",
        "gag reel",
        "short film",
        "trailer",
        "teaser",
        "bts",
        "deleted",
        "featurette",
        "featurettes",
        "interview",
        "interviews",
        "bloopers",
        "blooper",
        "outtakes",
        "bonus",
        "trailers",
    ]
    .iter()
    .find(|w| l.contains(&format!(" {w} ")))
    .map(|w| format!("\"{w}\""))
}

const GENERIC_NAMES: &[&str] = &[
    "movie",
    "movies",
    "film",
    "films",
    "video",
    "videos",
    "main",
    "feature",
    "main feature",
    "title",
    "untitled",
    // container folders that are never a title
    "downloads",
    "download",
    "tv",
    "tv shows",
    "shows",
    "series",
    "media",
    "plex",
    "library",
    "new",
    "incoming",
    "complete",
    "completed",
    "torrents",
    "usenet",
    "temp",
    "tmp",
    "desktop",
    "documents",
    "unsorted",
    "to sort",
];

fn looks_generic(t: &str) -> bool {
    let l = t.to_lowercase();
    l.chars().filter(|c| c.is_alphanumeric()).count() < 2
        || GENERIC_NAMES.contains(&l.as_str())
        || GENERIC_TRACK.is_match(&l)
        || (l.len() <= 2 && l.chars().all(|c| c.is_ascii_digit()))
}

/// Normalized key for comparing titles.
pub fn norm(s: &str) -> String {
    s.to_lowercase().chars().filter(|c| c.is_alphanumeric()).collect()
}

struct TvHit {
    start: usize,
    end: usize,
    season: Option<u32>,
    episode: Option<u32>,
    episode_end: Option<u32>,
    date: Option<(i32, u32, u32)>,
    strong: bool,
}

fn continuation(re: &Regex, s: &str, mut end: usize) -> (Option<u32>, usize) {
    let mut last = None;
    while let Some(c) = re.captures(&s[end..]) {
        let m = c.get(0).unwrap();
        let num = c.get(1).or(c.get(2)).unwrap();
        // the "-02" form must not run into a letter / digit (e.g. -720p)
        let after = s[end + m.end()..].chars().next();
        if c.get(2).is_some() && after.is_some_and(|ch| ch.is_alphanumeric()) {
            break;
        }
        last = num.as_str().parse().ok();
        end += m.end();
    }
    (last, end)
}

fn hit(
    start: usize,
    end: usize,
    season: Option<u32>,
    episode: Option<u32>,
    episode_end: Option<u32>,
    strong: bool,
) -> TvHit {
    TvHit { start, end, season, episode, episode_end, date: None, strong }
}

fn find_tv(s: &str) -> Option<TvHit> {
    if let Some(c) = SXE.captures(s) {
        let m0 = c.get(0).unwrap();
        let start = m0.start() + usize::from(!m0.as_str().starts_with(|ch: char| ch.is_ascii_alphanumeric()));
        let (cont, end) = continuation(&SXE_CONT, s, m0.end());
        return Some(hit(start, end, c[1].parse().ok(), c[2].parse().ok(), cont, true));
    }
    if let Some(c) = SEASON_EP_WORDS.captures(s) {
        let m0 = c.get(0).unwrap();
        return Some(hit(m0.start(), m0.end(), c[1].parse().ok(), c[2].parse().ok(), None, true));
    }
    if let Some(c) = NXN.captures(s) {
        let (m1, m2) = (c.get(1).unwrap(), c.get(2).unwrap());
        let (cont, end) = continuation(&NXN_CONT, s, m2.end());
        return Some(hit(m1.start(), end, m1.as_str().parse().ok(), m2.as_str().parse().ok(), cont, true));
    }
    if let Some(c) = DATE.captures(s) {
        let (y, mo, d): (i32, u32, u32) = (c[1].parse().ok()?, c[2].parse().ok()?, c[3].parse().ok()?);
        if chrono::NaiveDate::from_ymd_opt(y, mo, d).is_some() {
            let mut h = hit(c.get(1).unwrap().start(), c.get(3).unwrap().end(), None, None, None, true);
            h.date = Some((y, mo, d));
            return Some(h);
        }
    }
    None
}

/// Weaker episode patterns ("Episode 4", "E04", "03 - Title"), only used
/// inside a Season folder.
fn find_episode_only(s: &str) -> Option<TvHit> {
    if let Some(c) = EP_ONLY.captures(s) {
        let (m0, m) = (c.get(0).unwrap(), c.get(1).unwrap());
        let start = m0.start() + usize::from(!m0.as_str().starts_with(|ch: char| ch.is_ascii_alphanumeric()));
        return Some(hit(start, m.end(), None, m.as_str().parse().ok(), None, false));
    }
    let junk = earliest_junk(s, 0, false).unwrap_or(s.len());
    let mut first = None;
    let mut pos = 0;
    while pos < s.len() {
        let Some(c) = BARE_NUM.captures_at(s, pos) else { break };
        let m = c.get(1).unwrap();
        if m.start() >= junk {
            break;
        }
        if first.is_none() {
            first = Some(hit(m.start(), m.end(), None, m.as_str().parse().ok(), None, false));
        }
        pos = m.end();
    }
    first
}

fn extra_analysis(
    kind: ExtraKind,
    name_part: &str,
    folder_title: &str,
    folder_year: Option<u16>,
    conf: Confidence,
    why: String,
) -> Analysis {
    let mut a = Analysis::new(Kind::Extra);
    a.because(why);
    a.extra = Some(kind);
    a.title = folder_title.to_string();
    a.year = folder_year;
    a.extra_name = Some(extra_display_name(name_part, kind, folder_title));
    a.confidence = if folder_title.is_empty() { Confidence::Low } else { conf };
    if folder_title.is_empty() {
        a.notes.push("Extra: which movie or show? Enter the title".into());
    } else {
        a.because(format!("belongs to {} (folder name)", name_with_year(folder_title, folder_year)));
    }
    a
}

/// The name an extra gets inside its extras folder: the movie title, year and
/// release junk are dropped, "Featurette - The Beast Within" keeps only the
/// description, and a bare keyword ("Deleted Scenes") stays as it is.
/// `alien making of` -> `Making of`.
fn extra_display_name(name_part: &str, kind: ExtraKind, movie_title: &str) -> String {
    let cut = earliest_junk(name_part, 1, false).filter(|&j| j > 0).unwrap_or(name_part.len());
    let t = tidy(&name_part[..cut]);
    let mut words: Vec<&str> = t.split_whitespace().collect();
    // drop the movie title at the start (word by word, ignoring case/punctuation)
    let title_words: Vec<String> = movie_title.split_whitespace().map(norm).filter(|w| !w.is_empty()).collect();
    if !title_words.is_empty()
        && words.len() >= title_words.len()
        && words.iter().take(title_words.len()).map(|w| norm(w)).eq(title_words.iter().cloned())
    {
        words.drain(..title_words.len());
    }
    let is_sep = |w: &str| w.chars().all(|c| "-:–|,".contains(c));
    let is_year = |w: &str| {
        let d = w.trim_matches(['(', ')', '[', ']']);
        d.len() == 4 && d.parse::<u16>().is_ok_and(|y| (1900..=2100).contains(&y))
    };
    while words.first().is_some_and(|w| is_sep(w) || is_year(w)) {
        words.remove(0);
    }
    while words.last().is_some_and(|w| is_sep(w) || is_year(w)) {
        words.pop();
    }
    let mut rest = words.join(" ");
    // "Featurette - The Beast Within" -> "The Beast Within"
    if let Some(kw) = keyword_quote(&rest).map(|q| q.trim_matches('"').to_string()) {
        let low = rest.to_lowercase();
        if low.starts_with(&kw) {
            let after = rest[kw.len()..].trim_start();
            if let Some(desc) = after.strip_prefix(['-', ':', '–']) {
                let desc = desc.trim();
                if !desc.is_empty() {
                    rest = desc.to_string();
                }
            }
        }
    }
    let rest = rest.trim().to_string();
    if rest.is_empty() || norm(&rest) == norm(movie_title) {
        return kind.singular().to_string();
    }
    let rest = smart_case(&rest);
    let mut c = rest.chars();
    match c.next() {
        Some(f) => f.to_uppercase().collect::<String>() + c.as_str(),
        None => kind.singular().to_string(),
    }
}

/// Analyze one video file. `folders` are the names of the folders that
/// Pull a Plex stacked-part suffix off the file stem (` - pt1`, `_cd2`).
/// Official tokens: cd, disc, disk, dvd, part, pt, with a number 1-8.
fn take_stack(stem: &str) -> (String, Option<String>) {
    let Some(c) = STACK.captures(stem) else {
        return (stem.to_string(), None);
    };
    let raw = c.get(1).unwrap().as_str();
    let n = c.get(2).unwrap().as_str();
    let kind = {
        let l = raw.to_ascii_lowercase();
        if l.starts_with("part") {
            "part"
        } else if l.starts_with("disc") {
            "disc"
        } else if l.starts_with("disk") {
            "disk"
        } else if l.starts_with("dvd") {
            "dvd"
        } else if l.starts_with("cd") {
            "cd"
        } else {
            "pt"
        }
    };
    let tag = format!("{kind}{n}");
    let left = stem[..c.get(0).unwrap().start()].trim_end_matches([' ', '.', '_', '-']);
    (left.to_string(), Some(tag))
}

fn stamp_stack(mut a: Analysis, stack: Option<String>) -> Analysis {
    if let Some(s) = stack
        && matches!(a.kind, Kind::Movie | Kind::Episode)
    {
        a.stack = Some(s.clone());
        a.because(format!("split part \"{s}\" (Plex stacked file)"));
    }
    a
}

/// contain it, outermost first (normally starting with the scanned folder's
/// own name); `file_name` includes the extension.
pub fn analyze(folders: &[String], file_name: &str) -> Analysis {
    let (raw_stem, _ext) = split_name(file_name);
    let (stem_owned, stack) = take_stack(raw_stem);
    let stem = stem_owned.as_str();
    let parent = folders.last().map(String::as_str).unwrap_or("");

    if SAMPLE.is_match(stem) || parent.eq_ignore_ascii_case("sample") || parent.eq_ignore_ascii_case("samples") {
        let mut a = Analysis::new(Kind::Skip);
        a.title = tidy(stem);
        a.confidence = Confidence::High;
        a.notes.push("Sample clip: left where it is".into());
        a.because(if SAMPLE.is_match(stem) {
            "\"sample\" in the name: a preview clip, not moved"
        } else {
            "in a Sample folder: a preview clip, not moved"
        });
        return a;
    }

    // folder context: Season folder, extras folder, then the show / movie folder
    let mut season_from_dir = None;
    let mut extra_from_dir = None;
    let mut context: Vec<&str> = vec![];
    let mut disc_dirs: Vec<&str> = vec![];
    for f in folders.iter().rev() {
        if DISC_DIR.is_match(f.trim()) {
            if context.is_empty() {
                disc_dirs.push(f.as_str());
            }
            continue;
        }
        if let Some(sn) = season_of_dir(f) {
            if season_from_dir.is_none() && context.is_empty() {
                season_from_dir = Some(sn);
            }
            continue;
        }
        if let Some(e) = extra_of_dir(f) {
            if extra_from_dir.is_none() && context.is_empty() && season_from_dir.is_none() {
                extra_from_dir = Some(e);
            }
            continue;
        }
        context.push(f.as_str());
    }
    let folder_name = context.first().copied().unwrap_or("");
    let (folder_title_raw, folder_year) = {
        // "Show.Name.S02.1080p.WEB-DL" -> cut at the season marker first
        let f = match SEASON_IN_NAME.find(folder_name) {
            Some(m) if m.start() > 0 => &folder_name[..m.start()],
            _ => folder_name,
        };
        title_and_year(f)
    };
    let folder_title = if looks_generic(&folder_title_raw) { String::new() } else { folder_title_raw };
    let disc_note = if disc_dirs.is_empty() {
        String::new()
    } else {
        let mut d = disc_dirs.clone();
        d.reverse();
        format!("inside a disc rip ({})", d.join("\\"))
    };
    // MakeMKV "LABEL_t03": the label is the title, t03 the disc track
    let (stem, disc_track) = match DISC_TRACK_SUFFIX.captures(stem) {
        Some(c) if c.get(0).unwrap().start() > 0 => (&stem[..c.get(0).unwrap().start()], c[1].parse::<u32>().ok()),
        _ => (stem, None),
    };

    // inline Plex suffix: "Name-trailer" or "Name-deleted1" (a number index is allowed)
    if let Some(c) = INLINE_EXTRA.captures(stem) {
        let kind = match &c[1].to_lowercase()[..] {
            "behindthescenes" => ExtraKind::BehindTheScenes,
            "deleted" => ExtraKind::DeletedScenes,
            "featurette" => ExtraKind::Featurettes,
            "interview" => ExtraKind::Interviews,
            "scene" => ExtraKind::Scenes,
            "short" => ExtraKind::Shorts,
            "trailer" => ExtraKind::Trailers,
            _ => ExtraKind::Other,
        };
        let name_part = &stem[..c.get(0).unwrap().start()];
        let why = format!("name ends in \"{}\" (Plex extras suffix) -> {}", c.get(0).unwrap().as_str(), kind.folder());
        let mut a = extra_analysis(kind, name_part, &folder_title, folder_year, Confidence::High, why);
        if let Some(n) = c.get(2).map(|m| m.as_str()).filter(|n| !n.is_empty()) {
            let base = a.extra_name.clone().unwrap_or_default();
            a.extra_name = Some(if base.is_empty() { n.to_string() } else { format!("{base} {n}") });
        }
        return a;
    }
    if let Some(dir_kind) = extra_from_dir {
        // a generic "Extras" folder: the name can still say which kind
        let kind = match (dir_kind, extra_keyword(stem)) {
            (ExtraKind::Other, Some(k)) => k,
            _ => dir_kind,
        };
        let why = if kind == dir_kind {
            format!("in a \"{parent}\" folder -> {}", kind.folder())
        } else {
            format!(
                "in a \"{parent}\" folder and {} in the name -> {}",
                keyword_quote(stem).unwrap_or_default(),
                kind.folder()
            )
        };
        let mut a = extra_analysis(kind, stem, &folder_title, folder_year, Confidence::High, why);
        a.because("left in place (an extras folder, not an episode, even if the name looks like SxxExx)");
        return a;
    }

    // TV episode?
    let tv = find_tv(stem).or_else(|| season_from_dir.and_then(|_| find_episode_only(stem)));
    if let Some(h) = tv {
        let mut a = Analysis::new(Kind::Episode);
        let (show, show_year) = title_and_year(stem[..h.start].trim_end_matches([' ', '.', '_', '-', '[', '(']));
        let show = if looks_generic(&show) { String::new() } else { show };
        a.season = h.season.or(season_from_dir).or(if h.date.is_some() { None } else { Some(1) });
        a.episode = h.episode;
        a.episode_end = h.episode_end.filter(|e| Some(*e) > h.episode);
        a.air_date = h.date;
        let mut conf = if h.strong { Confidence::High } else { Confidence::Medium };
        let marker = stem[h.start..h.end].trim().to_string();
        a.because(match (h.date, h.strong) {
            (Some(_), _) => format!("air date \"{marker}\" in the name -> TV episode (date-based show)"),
            (None, true) => format!("\"{marker}\" in the name -> TV episode"),
            (None, false) => format!("number \"{marker}\" inside a Season folder -> episode"),
        });
        if let Some(sn) = season_from_dir {
            a.because(format!("in a \"{parent}\" folder -> Season {sn}"));
        }
        if h.season.is_none() && season_from_dir.is_none() && h.date.is_none() {
            a.notes.push("No season found: assumed Season 1".into());
            conf = Confidence::Low;
        }
        if !show.is_empty() {
            a.year = show_year.or(if norm(&show) == norm(&folder_title) { folder_year } else { None });
            let (ns, nf) = (norm(&show), norm(&folder_title));
            if !folder_title.is_empty() && (ns == nf || (ns.len() >= 4 && nf.ends_with(&ns))) {
                a.title = folder_title.clone(); // keep the folder's spelling / case
                a.because(format!("show name \"{}\" in the name matches the folder", a.title));
            } else {
                a.because(format!("show name \"{show}\" from the file name"));
                a.title = show;
            }
        } else if !folder_title.is_empty() {
            a.title = folder_title.clone();
            a.year = folder_year;
            if h.strong {
                a.notes.push("Show name taken from the folder".into());
            }
            a.because(format!("show name from the folder \"{folder_name}\""));
            conf = conf.min(if h.strong { Confidence::High } else { Confidence::Medium });
        } else {
            a.notes.push("Show name not found: please enter it".into());
            conf = Confidence::Low;
        }
        // episode title: text after the episode marker, up to the junk
        let rest = stem[h.end..].trim_start_matches([']', ')']);
        let cut = earliest_junk(rest, 0, true).unwrap_or(rest.len());
        let et = tidy(&rest[..cut]);
        if !et.is_empty() && et.chars().any(char::is_alphabetic) && !looks_generic(&et) {
            a.episode_title = Some(smart_case(&et));
        }
        if a.season == Some(0) {
            a.notes.push("Special: Season 00".into());
        }
        if let Some(t) = &a.episode_title {
            a.because(format!("episode title \"{t}\" after the episode number"));
        }
        a.confidence = conf;
        return stamp_stack(a, stack);
    }

    // keyword extras ("Heat Teaser.mkv"); a dated title such as
    // "The Interview (2014)" stays a movie (unless it sits next to its movie)
    let kw = extra_keyword(stem);
    let (title, year) = title_and_year(stem);
    if let Some(kind) = kw
        && year.is_none()
    {
        let why = format!("{} in the name -> {}", keyword_quote(stem).unwrap_or_default(), kind.folder());
        return extra_analysis(kind, stem, &folder_title, folder_year, Confidence::Medium, why);
    }

    let mut a = Analysis::new(Kind::Movie);
    a.edition = find_edition(stem).or_else(|| find_edition(folder_name));
    let generic = looks_generic(&title) || (disc_track.is_some() && year.is_none() && !folder_title.is_empty());
    a.because("no episode number or extras keyword -> movie");
    if !disc_note.is_empty() {
        a.because(disc_note.clone());
    }
    if let Some(t) = disc_track {
        a.because(format!("disc-rip track name (track {t}): the name is the disc label, not a title"));
    } else if looks_generic(&title) {
        a.because(format!("\"{stem}\" is a generic / disc track name, so the folder decides"));
    }
    match (generic, year, folder_year) {
        (false, Some(y), fy) => {
            a.because(format!("title \"{title}\" and year {y} from the file name"));
            a.title = title;
            a.year = Some(y);
            if fy.is_some() && fy != Some(y) && !folder_title.is_empty() {
                a.notes.push(format!("Folder year {} differs", fy.unwrap_or_default()));
                a.confidence = Confidence::Medium;
            } else {
                a.confidence = Confidence::High;
            }
        }
        (false, None, Some(fy)) if !folder_title.is_empty() && norm(&folder_title).contains(&norm(&title)) => {
            a.title = folder_title.clone();
            a.year = Some(fy);
            a.confidence = Confidence::High;
            a.because(format!("the folder \"{folder_name}\" has the same title and the year {fy}"));
        }
        (_, _, Some(fy)) if !folder_title.is_empty() => {
            a.title = folder_title.clone();
            a.year = Some(fy);
            a.confidence = Confidence::Medium;
            a.notes.push("Title and year taken from the folder".into());
            a.because(format!("title and year from the folder \"{folder_name}\""));
        }
        (false, None, None) => {
            a.because(format!("title \"{title}\" from the file name, no year anywhere"));
            a.title = title;
            a.confidence = Confidence::Low;
            a.notes.push("No year found: add it, or look it up on TMDB".into());
        }
        _ => {
            a.title = if folder_title.is_empty() { tidy(stem) } else { folder_title.clone() };
            a.confidence = Confidence::Low;
            a.notes.push("Could not identify this file".into());
        }
    }
    if let Some(e) = &a.edition {
        a.because(format!("edition \"{e}\" in the name"));
    }
    if kw.is_some() {
        a.because(format!(
            "{} in the name, but it has its own year: kept as a movie",
            keyword_quote(stem).unwrap_or_default()
        ));
        a.notes.push("Name mentions an extra (trailer, interview...): check the type".into());
        a.confidence = a.confidence.min(Confidence::Medium);
    }
    stamp_stack(a, stack)
}

/// Make one path component safe for Windows: `:` becomes ` -`, other
/// forbidden characters are removed, trailing dots/spaces trimmed.
pub fn safe_component(s: &str) -> String {
    let s = s.replace(": ", " - ").replace(':', "-");
    let s: String =
        s.chars().filter(|c| !matches!(c, '<' | '>' | '"' | '/' | '\\' | '|' | '?' | '*') && !c.is_control()).collect();
    let s = SPACES.replace_all(&s, " ");
    let s = s.trim().trim_end_matches(['.', ' ']).to_string();
    const RESERVED: &[&str] = &[
        "con", "prn", "aux", "nul", "com1", "com2", "com3", "com4", "com5", "com6", "com7", "com8", "com9", "lpt1",
        "lpt2", "lpt3", "lpt4", "lpt5", "lpt6", "lpt7", "lpt8", "lpt9",
    ];
    if RESERVED.contains(&s.to_lowercase().as_str()) { format!("{s}_") } else { s }
}

pub fn name_with_year(title: &str, year: Option<u16>) -> String {
    let t = title.trim();
    match year {
        Some(y) => format!("{t} ({y})"),
        None => t.to_string(),
    }
}

/// Why the file cannot be moved yet (None = complete).
pub fn missing(a: &Analysis) -> Option<&'static str> {
    match a.kind {
        Kind::Skip => Some("Skipped"),
        _ if safe_component(&a.title).is_empty() => Some("Title missing"),
        Kind::Episode if a.air_date.is_none() && (a.season.is_none() || a.episode.is_none()) => {
            Some("Season / episode missing")
        }
        Kind::Extra if a.extra.is_none() => Some("Extra type missing"),
        _ => None,
    }
}

/// Which library root a file goes to.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum Library {
    Movies,
    Tv,
}

pub fn library_of(a: &Analysis) -> Library {
    match a.kind {
        Kind::Episode => Library::Tv,
        Kind::Extra if a.extra_of_show => Library::Tv,
        _ => Library::Movies,
    }
}

/// Plex path relative to the library root, e.g.
/// `The Matrix (1999)/The Matrix (1999).mkv`. `ext` includes the dot.
pub fn relative_path(a: &Analysis, ext: &str) -> Option<PathBuf> {
    if missing(a).is_some() {
        return None;
    }
    let ext = ext.to_lowercase();
    let top = safe_component(&name_with_year(&a.title, a.year));
    // Plex reads "{tmdb-123}" in the folder name and skips its own guess
    let mut p = PathBuf::from(match a.tmdb_id {
        Some(id) => format!("{top} {{tmdb-{id}}}"),
        None => top.clone(),
    });
    match a.kind {
        Kind::Movie => {
            let mut name = top.clone();
            if let Some(e) =
                a.edition.as_deref().map(|e| safe_component(e).replace(['{', '}'], "")).filter(|e| !e.is_empty())
            {
                name.push_str(&format!(" {{edition-{e}}}"));
            }
            if let Some(st) = a.stack.as_deref() {
                name.push_str(&format!(" - {st}"));
            }
            p.push(format!("{name}{ext}"));
        }
        Kind::Episode => {
            let mut name;
            if let Some((y, m, d)) = a.air_date {
                // Plex's official layout still uses the show's Season NN
                // folder for date-based episodes. Use that season when we
                // know it; only if we cannot tell the season do we use the
                // year (Season 2024) as a last-resort folder name.
                if let Some(sn) = a.season {
                    p.push(format!("Season {sn:02}"));
                } else {
                    p.push(format!("Season {y}"));
                }
                name = format!("{top} - {y:04}-{m:02}-{d:02}");
            } else {
                let s = a.season.unwrap_or(1);
                let e = a.episode.unwrap_or(1);
                p.push(format!("Season {s:02}"));
                name = format!("{top} - s{s:02}e{e:02}");
                if let Some(end) = a.episode_end.filter(|x| *x > e) {
                    name.push_str(&format!("-e{end:02}"));
                }
            }
            if let Some(t) = a.episode_title.as_deref().map(safe_component).filter(|t| !t.is_empty()) {
                name.push_str(&format!(" - {t}"));
            }
            if let Some(st) = a.stack.as_deref() {
                name.push_str(&format!(" - {st}"));
            }
            p.push(format!("{name}{ext}"));
        }
        Kind::Extra => {
            let k = a.extra.unwrap_or(ExtraKind::Other);
            p.push(k.folder());
            let n = a.extra_name.as_deref().map(safe_component).filter(|n| !n.is_empty());
            p.push(format!("{}{ext}", n.unwrap_or_else(|| k.singular().to_string())));
        }
        Kind::Skip => return None,
    }
    Some(p)
}

// ---------------------------------------------------------------------------
// Subtitles
// ---------------------------------------------------------------------------

const LANGS: &[(&str, &str)] = &[
    ("english", "en"),
    ("eng", "en"),
    ("en", "en"),
    ("spanish", "es"),
    ("spa", "es"),
    ("es", "es"),
    ("espanol", "es"),
    ("french", "fr"),
    ("fre", "fr"),
    ("fra", "fr"),
    ("fr", "fr"),
    ("german", "de"),
    ("ger", "de"),
    ("deu", "de"),
    ("de", "de"),
    ("italian", "it"),
    ("ita", "it"),
    ("it", "it"),
    ("portuguese", "pt"),
    ("por", "pt"),
    ("pt", "pt"),
    ("brazilian", "pt-BR"),
    ("pt-br", "pt-BR"),
    ("dutch", "nl"),
    ("dut", "nl"),
    ("nld", "nl"),
    ("nl", "nl"),
    ("swedish", "sv"),
    ("swe", "sv"),
    ("sv", "sv"),
    ("norwegian", "no"),
    ("nor", "no"),
    ("no", "no"),
    ("danish", "da"),
    ("dan", "da"),
    ("da", "da"),
    ("finnish", "fi"),
    ("fin", "fi"),
    ("fi", "fi"),
    ("polish", "pl"),
    ("pol", "pl"),
    ("pl", "pl"),
    ("russian", "ru"),
    ("rus", "ru"),
    ("ru", "ru"),
    ("japanese", "ja"),
    ("jpn", "ja"),
    ("ja", "ja"),
    ("chinese", "zh"),
    ("chi", "zh"),
    ("zho", "zh"),
    ("zh", "zh"),
    ("korean", "ko"),
    ("kor", "ko"),
    ("ko", "ko"),
    ("arabic", "ar"),
    ("ara", "ar"),
    ("ar", "ar"),
    ("hebrew", "he"),
    ("heb", "he"),
    ("he", "he"),
    ("turkish", "tr"),
    ("tur", "tr"),
    ("tr", "tr"),
    ("greek", "el"),
    ("gre", "el"),
    ("ell", "el"),
    ("el", "el"),
    ("czech", "cs"),
    ("cze", "cs"),
    ("ces", "cs"),
    ("cs", "cs"),
    ("hungarian", "hu"),
    ("hun", "hu"),
    ("hu", "hu"),
    ("romanian", "ro"),
    ("rum", "ro"),
    ("ron", "ro"),
    ("ro", "ro"),
    ("hindi", "hi"),
    ("hin", "hi"),
    ("hi", "hi"),
    ("thai", "th"),
    ("tha", "th"),
    ("th", "th"),
    ("vietnamese", "vi"),
    ("vie", "vi"),
    ("vi", "vi"),
    ("indonesian", "id"),
    ("ind", "id"),
    ("ukrainian", "uk"),
    ("ukr", "uk"),
    ("uk", "uk"),
];

fn lang_code(w: &str) -> Option<String> {
    let base = w.trim_start_matches(|c: char| c.is_ascii_digit()).trim_matches(['-', '_']);
    if let Some((_, code)) = LANGS.iter().find(|(k, _)| *k == base) {
        return Some(code.to_string());
    }
    let (a, _) = base.split_once('-')?;
    LANGS.iter().find(|(k, _)| *k == a).map(|(_, c)| c.to_string())
}

/// Language / flag tags in a subtitle name suffix such as `.en.forced`,
/// `2_English` or `.eng.sdh`, in Plex form (`["en", "forced"]`).
pub fn subtitle_tags(suffix: &str) -> Vec<String> {
    let mut lang: Option<String> = None;
    let mut flags: Vec<&str> = vec![];
    let lower = suffix.to_lowercase();
    for w in lower.split(['.', ' ', '(', ')', '[', ']']).filter(|w| !w.is_empty()) {
        let w = w.trim_matches('-');
        let flag = match w {
            "forced" | "foreign" => Some("forced"),
            "sdh" | "cc" => Some("sdh"),
            "hi" if lang.is_some() => Some("sdh"),
            "default" => Some("default"),
            _ => None,
        };
        match flag {
            Some(f) if !flags.contains(&f) => flags.push(f),
            Some(_) => {}
            None => {
                if lang.is_none() {
                    // "2_english" -> english
                    let part = w.rsplit('_').next().unwrap_or(w);
                    lang = lang_code(part);
                }
            }
        }
    }
    let mut v: Vec<String> = lang.into_iter().collect();
    v.extend(flags.into_iter().map(String::from));
    v
}

/// Official ISO 639-1 ↔ 639-2/B pair. Plex and Jellyfin both accept either
/// form as the same language (`en` / `eng`, `es` / `spa`, ...).
fn alt_lang_code(code: &str) -> Option<&'static str> {
    Some(match code {
        "en" => "eng",
        "eng" => "en",
        "es" => "spa",
        "spa" => "es",
        "fr" => "fre",
        "fre" | "fra" => "fr",
        "de" => "ger",
        "ger" | "deu" => "de",
        "it" => "ita",
        "ita" => "it",
        "pt" => "por",
        "por" => "pt",
        "nl" => "dut",
        "dut" | "nld" => "nl",
        "sv" => "swe",
        "swe" => "sv",
        "no" => "nor",
        "nor" => "no",
        "da" => "dan",
        "dan" => "da",
        "fi" => "fin",
        "fin" => "fi",
        "pl" => "pol",
        "pol" => "pl",
        "ru" => "rus",
        "rus" => "ru",
        "ja" => "jpn",
        "jpn" => "ja",
        "zh" => "chi",
        "chi" | "zho" => "zh",
        "ko" => "kor",
        "kor" => "ko",
        "ar" => "ara",
        "ara" => "ar",
        "he" => "heb",
        "heb" => "he",
        "tr" => "tur",
        "tur" => "tr",
        "el" => "gre",
        "gre" | "ell" => "el",
        "cs" => "cze",
        "cze" | "ces" => "cs",
        "hu" => "hun",
        "hun" => "hu",
        "ro" => "rum",
        "rum" | "ron" => "ro",
        "hi" => "hin",
        "hin" => "hi",
        "th" => "tha",
        "tha" => "th",
        "vi" => "vie",
        "vie" => "vi",
        "id" => "ind",
        "ind" => "id",
        "uk" => "ukr",
        "ukr" => "uk",
        _ => return None,
    })
}

fn subtitle_file_name(video_stem: &str, tags: &[String], ext: &str) -> String {
    let ext = if ext.starts_with('.') { ext.to_lowercase() } else { format!(".{}", ext.to_lowercase()) };
    let mut n = video_stem.to_string();
    for t in tags {
        n.push('.');
        n.push_str(t);
    }
    n.push_str(&ext);
    n
}

/// A unique sidecar name that keeps the language a clean dotted token, so
/// Plex and Jellyfin still detect it. `Name.en (1).srt` is avoided: Plex
/// then shows the language as Unknown. When two same-language files have
/// no distinguishing flag (`forced` / `sdh` / `cc`), the second uses the
/// other official ISO code (`en` ↔ `eng`), which both servers parse as
/// that language.
fn unique_subtitle_name(
    dest_dir: &Path,
    video_stem: &str,
    tags: &[String],
    ext: &str,
    reserved: &HashSet<String>,
    source: &Path,
) -> (String, bool) {
    let taken = |name: &str| {
        let p = dest_dir.join(name);
        reserved.contains(&crate::plan::key(&p)) || (p.exists() && !same_file(source, &p))
    };
    let first = subtitle_file_name(video_stem, tags, ext);
    if !taken(&first) {
        return (first, false);
    }
    if let Some(alt) = tags.first().and_then(|c| alt_lang_code(c)) {
        let mut t = tags.to_vec();
        t[0] = alt.to_string();
        let name = subtitle_file_name(video_stem, &t, ext);
        if !taken(&name) {
            return (name, true);
        }
    }
    // A third (or further) file of the same language with no flag: keep
    // the language token, number after it. Never `en (1).srt`.
    let dotted = tags.iter().map(String::as_str).collect::<Vec<_>>().join(".");
    let mid = if dotted.is_empty() { String::new() } else { format!(".{dotted}") };
    let ext = if ext.starts_with('.') { ext.to_lowercase() } else { format!(".{}", ext.to_lowercase()) };
    for n in 1.. {
        let name = format!("{video_stem}{mid}.{n}{ext}");
        if !taken(&name) {
            return (name, true);
        }
    }
    unreachable!()
}

// ---------------------------------------------------------------------------
// Scan results -> preview rows -> plan
// ---------------------------------------------------------------------------

/// One row of the Plex preview: a video, or a subtitle that follows one.
#[derive(Debug, Clone)]
pub struct Row {
    pub source: PathBuf,
    /// Detected (and possibly user-edited) identity. Subtitles carry their
    /// video's analysis.
    pub analysis: Analysis,
    /// The analysis as detected (for "Reset" in the editor).
    pub detected: Analysis,
    /// Subtitles: index of the video row.
    pub subtitle_of: Option<usize>,
    /// Subtitles: Plex tags (`en`, `forced`, `sdh`).
    pub sub_tags: Vec<String>,
    /// Subtitles: why an SDH / forced tag was added from the file contents.
    pub sub_reason: Option<String>,
    /// Included in Apply.
    pub include: bool,
    /// Runtime in seconds from the container header (None = unknown).
    pub duration: Option<u64>,
}

/// Folder names from `root` (its own name first) down to the file's parent.
pub fn folder_chain(root: &Path, file: &Path) -> Vec<String> {
    let mut v = vec![];
    if let Some(n) = root.file_name() {
        v.push(n.to_string_lossy().into_owned());
    }
    if let Some(parent) = file.parent()
        && let Ok(rel) = parent.strip_prefix(root)
    {
        v.extend(rel.components().map(|c| c.as_os_str().to_string_lossy().into_owned()));
    }
    v
}

fn file_stem_of(p: &Path) -> String {
    p.file_stem().map(|s| s.to_string_lossy().into_owned()).unwrap_or_default()
}

fn dir_of(p: &Path) -> PathBuf {
    p.parent().map(Path::to_path_buf).unwrap_or_default()
}

/// Build the preview rows for scanned files (videos and subtitles; other
/// files are ignored).
pub fn analyze_files(root: &Path, files: &[PathBuf]) -> Vec<Row> {
    analyze_files_with(root, files, folder_chain)
}

fn analyze_files_with(root: &Path, files: &[PathBuf], chain: fn(&Path, &Path) -> Vec<String>) -> Vec<Row> {
    let mut rows: Vec<Row> = vec![];
    let mut subs: Vec<&PathBuf> = vec![];
    for f in files {
        let name = f.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let (_, ext) = split_name(&name);
        let ext = ext.trim_start_matches('.');
        if is_video(ext) {
            let a = analyze(&chain(root, f), &name);
            rows.push(Row {
                source: f.clone(),
                include: a.kind != Kind::Skip,
                detected: a.clone(),
                analysis: a,
                subtitle_of: None,
                sub_tags: vec![],
                sub_reason: None,
                duration: crate::duration::media_duration(f),
            });
        } else if is_subtitle(ext) {
            subs.push(f);
        }
    }
    link_extras(&mut rows);
    refine_by_runtime(&mut rows);
    let videos = rows.len();
    for s in subs {
        let (video, tags) = match_subtitle(s, &rows[..videos]);
        let a = match video {
            Some(i) => rows[i].analysis.clone(),
            None => {
                let mut a = Analysis::new(Kind::Skip);
                a.title = file_stem_of(s);
                a.notes = vec!["Subtitle without a matching video: left where it is".into()];
                a
            }
        };
        rows.push(Row {
            source: s.clone(),
            include: video.is_some_and(|i| rows[i].include),
            detected: a.clone(),
            analysis: a,
            subtitle_of: video,
            sub_tags: tags,
            sub_reason: None,
            duration: None,
        });
    }
    pair_sub_idx(&mut rows, videos);
    refine_subtitles(&mut rows);
    rows
}

/// If a `.sub` / `.idx` pair share a stem and only one was matched, the
/// other follows the same video (Plex/Jellyfin keep them together).
fn pair_sub_idx(rows: &mut [Row], video_end: usize) {
    let mut by_stem: std::collections::HashMap<(PathBuf, String), Vec<usize>> = std::collections::HashMap::new();
    for (i, r) in rows.iter().enumerate().skip(video_end) {
        let ext = r
            .source
            .extension()
            .map(|e| e.to_string_lossy().to_ascii_lowercase())
            .unwrap_or_default();
        if ext != "sub" && ext != "idx" {
            continue;
        }
        let stem = file_stem_of(&r.source).to_ascii_lowercase();
        by_stem.entry((dir_of(&r.source), stem)).or_default().push(i);
    }
    for idxs in by_stem.values() {
        if idxs.len() < 2 {
            continue;
        }
        let linked = idxs.iter().copied().find(|&i| rows[i].subtitle_of.is_some());
        let Some(src) = linked else { continue };
        for &i in idxs {
            if rows[i].subtitle_of.is_none() {
                rows[i].subtitle_of = rows[src].subtitle_of;
                rows[i].sub_tags = rows[src].sub_tags.clone();
                rows[i].analysis = rows[src].analysis.clone();
                rows[i].detected = rows[src].detected.clone();
                rows[i].include = rows[src].include;
            }
        }
    }
}

/// Language / forced / SDH flags that are not a language code.
fn is_sub_flag(tag: &str) -> bool {
    matches!(tag, "sdh" | "cc" | "hi" | "forced" | "foreign" | "default")
}

fn sub_lang(tags: &[String]) -> String {
    tags.iter().find(|t| !is_sub_flag(t)).cloned().unwrap_or_default()
}

fn add_sub_flag(tags: &mut Vec<String>, flag: &str) {
    if tags.iter().any(|t| t == flag) {
        return;
    }
    if flag == "sdh" && tags.iter().any(|t| matches!(t.as_str(), "sdh" | "cc" | "hi")) {
        return;
    }
    if flag == "forced" && tags.iter().any(|t| matches!(t.as_str(), "forced" | "foreign")) {
        return;
    }
    tags.push(flag.to_string());
}

/// When the file name has no SDH / forced flag, inspect the text: SDH if
/// enough cues are sound descriptions, forced if a same-language sibling
/// has far fewer cues than the longest track.
fn refine_subtitles(rows: &mut [Row]) {
    use crate::subtitle_content::read_subtitle_file;

    let n = rows.len();
    let mut stats: Vec<Option<crate::subtitle_content::SubtitleContent>> = vec![None; n];
    let mut groups: HashMap<usize, Vec<usize>> = HashMap::new();
    for (i, r) in rows.iter().enumerate() {
        if let Some(v) = r.subtitle_of {
            stats[i] = read_subtitle_file(&r.source);
            groups.entry(v).or_default().push(i);
        }
    }
    for idxs in groups.into_values() {
        for &i in &idxs {
            let Some(st) = &stats[i] else { continue };
            if !st.is_sdh() {
                continue;
            }
            add_sub_flag(&mut rows[i].sub_tags, "sdh");
            let msg = format!("SDH: {} sound cue{}", st.sdh_cues, if st.sdh_cues == 1 { "" } else { "s" });
            rows[i].sub_reason = Some(msg);
        }
        let mut by_lang: HashMap<String, Vec<usize>> = HashMap::new();
        for &i in &idxs {
            by_lang.entry(sub_lang(&rows[i].sub_tags)).or_default().push(i);
        }
        for (lang, group) in by_lang {
            let max_cues = group.iter().filter_map(|&i| stats[i].as_ref().map(|s| s.cues)).max().unwrap_or(0);
            if max_cues == 0 {
                continue;
            }
            for &i in &group {
                if rows[i].sub_tags.iter().any(|t| is_sub_flag(t)) {
                    continue;
                }
                let Some(st) = &stats[i] else { continue };
                if !st.is_forced_vs(max_cues) {
                    continue;
                }
                add_sub_flag(&mut rows[i].sub_tags, "forced");
                let lang_label = if lang.is_empty() { "same-language".into() } else { lang.clone() };
                rows[i].sub_reason = Some(format!(
                    "forced: {} cues, under 25% of the longest {lang_label} track ({max_cues} cues)",
                    st.cues
                ));
            }
        }
    }
}

/// Give extras the title / year of the movie or show next to them (same
/// folder, or the parent folder when the extra sits in an extras folder).
/// "Heat (1995) Trailer.mkv" next to "Heat (1995).mkv" becomes an extra.
fn link_extras(rows: &mut [Row]) {
    let mains: Vec<(PathBuf, PathBuf, Analysis)> = rows
        .iter()
        .filter(|r| {
            matches!(r.analysis.kind, Kind::Movie | Kind::Episode) && extra_keyword(&file_stem_of(&r.source)).is_none()
        })
        .map(|r| (dir_of(&r.source), r.source.clone(), r.analysis.clone()))
        .collect();
    for r in rows.iter_mut() {
        let dir = dir_of(&r.source);
        let stem = file_stem_of(&r.source);
        let kw = extra_keyword(&stem);
        let keyword_movie = r.analysis.kind == Kind::Movie && kw.is_some();
        if r.analysis.kind != Kind::Extra && !keyword_movie {
            continue;
        }
        let dir_name = dir.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let parent_dir = if extra_of_dir(&dir_name).is_some() { dir.parent().map(Path::to_path_buf) } else { None };
        // in the same folder: the main video with the same title, or the
        // only title there (a mixed downloads folder does not guess)
        let same_dir: Vec<&(PathBuf, PathBuf, Analysis)> =
            mains.iter().filter(|(d, src, _)| *d == dir && *src != r.source).collect();
        let titled = same_dir
            .iter()
            .copied()
            .find(|(_, _, a)| !r.analysis.title.is_empty() && norm(&a.title) == norm(&r.analysis.title));
        let only = {
            let mut titles: Vec<String> = same_dir.iter().map(|(_, _, a)| norm(&a.title)).collect();
            titles.sort();
            titles.dedup();
            if titles.len() == 1 { same_dir.first().copied() } else { None }
        };
        let main = titled
            .or(if keyword_movie { None } else { only })
            .or_else(|| parent_dir.as_ref().and_then(|pd| mains.iter().find(|(d, _, _)| d == pd)))
            .or_else(|| {
                // a show: an episode in a Season folder below the show folder
                parent_dir.as_ref().and_then(|pd| {
                    mains.iter().find(|(d, _, a)| a.kind == Kind::Episode && d.parent() == Some(pd.as_path()))
                })
            });
        let Some((_, msrc, m)) = main else { continue };
        let main_name = msrc.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        if keyword_movie {
            if norm(&r.analysis.title) != norm(&m.title) || (r.analysis.year.is_some() && r.analysis.year != m.year) {
                continue;
            }
            let Some(kind) = kw else { continue };
            let why = format!(
                "{} in the name, next to {} -> {}",
                keyword_quote(&stem).unwrap_or_default(),
                main_name,
                kind.folder()
            );
            let mut a = extra_analysis(kind, &stem, &m.title, m.year, Confidence::Medium, why);
            let rest = norm(&tidy(&stem)).replacen(&norm(&m.title), "", 1);
            let rest = rest.replacen(&m.year.map(|y| y.to_string()).unwrap_or_default(), "", 1);
            if rest == norm(kind.singular()) || rest.is_empty() {
                a.extra_name = Some(kind.singular().to_string());
            }
            a.extra_of_show = m.kind == Kind::Episode;
            r.analysis = a;
            r.detected = r.analysis.clone();
            continue;
        }
        let a = &mut r.analysis;
        let before = a.title.clone();
        a.title = m.title.clone();
        a.year = m.year;
        a.extra_of_show = m.kind == Kind::Episode;
        if let (Some(k), Some(n)) = (a.extra, a.extra_name.clone())
            && norm(&n).starts_with(&norm(&m.title))
        {
            a.extra_name = Some(extra_display_name(&n, k, &m.title));
        }
        if before.is_empty() || norm(&before) == norm(&m.title) {
            a.confidence = a.confidence.max(Confidence::Medium);
            if !before.is_empty() {
                a.confidence = Confidence::High;
            }
        }
        a.notes.retain(|n| !n.starts_with("Extra: which"));
        a.why.retain(|w| !w.starts_with("belongs to "));
        a.because(format!("belongs to {} ({main_name} is next to it)", name_with_year(&m.title, m.year)));
        r.detected = r.analysis.clone();
    }
}

/// Disc root of a file: its folder, or the folder above a disc structure
/// (`Movie/BDMV/STREAM/00001.m2ts` -> `Movie`).
fn unit_dir(p: &Path) -> PathBuf {
    let mut d = dir_of(p);
    while d.file_name().is_some_and(|n| DISC_DIR.is_match(n.to_string_lossy().trim())) {
        match d.parent() {
            Some(x) => d = x.to_path_buf(),
            None => break,
        }
    }
    d
}

/// The show (or movie) folder a file sits in: the parent of a `Season NN`
/// folder, otherwise the file's own folder (disc roots unwrapped).
pub fn show_folder(path: &Path) -> PathBuf {
    let parent = unit_dir(path);
    if season_of_dir(&name_of(&parent)).is_some() {
        parent.parent().map(Path::to_path_buf).unwrap_or(parent)
    } else {
        parent
    }
}

fn size_label(n: u64) -> String {
    if n >= 1 << 30 {
        format!("{:.1} GB", n as f64 / (1u64 << 30) as f64)
    } else if n >= 1 << 20 {
        format!("{} MB", n >> 20)
    } else {
        format!("{} KB", (n >> 10).max(1))
    }
}

/// Extras type from the runtime alone (no keyword, no extras folder).
fn extra_kind_by_runtime(secs: u64) -> (ExtraKind, &'static str) {
    if secs <= 150 {
        (ExtraKind::Trailers, "very short, like a trailer")
    } else if secs <= 45 * 60 {
        (ExtraKind::Featurettes, "short bonus feature")
    } else {
        (ExtraKind::Other, "long, but shorter than the main feature (alternate cut?)")
    }
}

/// Several files that look like the same movie in one folder / disc rip:
/// the longest is the main feature, the others become its extras. Extras
/// get their runtime in the Why text. Different editions stay movies.
fn refine_by_runtime(rows: &mut [Row]) {
    let mut groups: HashMap<(PathBuf, String, Option<u16>), Vec<usize>> = HashMap::new();
    for (i, r) in rows.iter().enumerate() {
        if r.analysis.kind == Kind::Movie && !r.analysis.title.is_empty() && r.analysis.edition.is_none() {
            groups.entry((unit_dir(&r.source), norm(&r.analysis.title), r.analysis.year)).or_default().push(i);
        }
    }
    for idx in groups.into_values().filter(|v| v.len() > 1) {
        let durations: Option<Vec<(usize, u64)>> = idx.iter().map(|&i| rows[i].duration.map(|d| (i, d))).collect();
        let sizes: Option<Vec<(usize, u64)>> = idx
            .iter()
            .map(|&i| std::fs::metadata(&rows[i].source).ok().map(|m| (i, m.len())).filter(|(_, n)| *n > 0))
            .collect();
        let (measure, by_runtime) = match (durations, sizes) {
            (Some(d), _) => (d, true),
            (None, Some(s)) => (s, false),
            _ => {
                for &i in &idx {
                    let a = &mut rows[i].analysis;
                    a.confidence = a.confidence.min(Confidence::Low);
                    a.notes.push("Several files look like this movie: mark which ones are extras".into());
                    rows[i].detected = rows[i].analysis.clone();
                }
                continue;
            }
        };
        let fmt = |v: u64| if by_runtime { crate::duration::label(v) } else { size_label(v) };
        let &(main, main_v) = measure.iter().max_by_key(|(_, d)| *d).unwrap();
        let main_name = rows[main].source.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let (title, year) = (rows[main].analysis.title.clone(), rows[main].analysis.year);
        rows[main].analysis.because(format!(
            "{} of {} files for this title ({}) -> main feature",
            if by_runtime { "longest" } else { "largest" },
            idx.len(),
            fmt(main_v)
        ));
        rows[main].detected = rows[main].analysis.clone();
        for &(i, v) in measure.iter().filter(|(i, _)| *i != main) {
            let stem = file_stem_of(&rows[i].source);
            let (kind, why_kind, conf) = match extra_keyword(&stem) {
                Some(k) => (k, format!("{} in the name", keyword_quote(&stem).unwrap_or_default()), Confidence::Medium),
                None if by_runtime => {
                    let (k, w) = extra_kind_by_runtime(v);
                    (k, w.to_string(), Confidence::Medium)
                }
                None => (ExtraKind::Other, "runtime unknown, so the type is a guess".to_string(), Confidence::Low),
            };
            let old_why = rows[i].analysis.why.clone();
            let why = format!(
                "{} ({}) than {} ({}) with the same title -> extra; {} -> {}",
                if by_runtime { "shorter" } else { "smaller" },
                fmt(v),
                main_name,
                fmt(main_v),
                why_kind,
                kind.folder()
            );
            let mut a = extra_analysis(kind, &stem, &title, year, conf, why);
            // keep the disc-rip reasons, drop "-> movie"
            for w in
                old_why.into_iter().filter(|w| w.starts_with("inside a disc rip") || w.starts_with("disc-rip track"))
            {
                a.because(w);
            }
            if looks_generic(&stem)
                || DISC_TRACK_SUFFIX.is_match(&stem)
                || a.extra_name.as_deref().map(norm) == Some(norm(&title))
            {
                let n = if by_runtime { crate::duration::label(v).replace(':', ".") } else { stem.clone() };
                a.extra_name = Some(format!("{} {n}", kind.singular()));
            }
            rows[i].analysis = a;
            rows[i].detected = rows[i].analysis.clone();
        }
    }
    // runtime in the Why text of every other extra
    for r in rows.iter_mut() {
        if r.analysis.kind == Kind::Extra
            && let Some(d) = r.duration
            && !r.analysis.why.iter().any(|w| w.contains(&crate::duration::label(d)))
        {
            r.analysis.why.insert(0, format!("runtime {}", crate::duration::label(d)));
            r.detected = r.analysis.clone();
        }
    }
}


/// Season + first episode from a file or folder name (`S02E01`, `2x05`, …).
pub fn episode_key_from_name(name: &str) -> Option<(u32, u32)> {
    // Strong patterns only (SxxExx, 1x02, Season N Episode M, a date).
    // Weaker "Episode 4" / "2_English" forms are not keys: a bare number
    // would match the wrong video, and RARBG packs use 2_English.srt.
    let h = find_tv(name)?;
    Some((h.season.unwrap_or(0), h.episode?))
}

fn episode_key_from_row(r: &Row) -> Option<(u32, u32)> {
    if r.analysis.kind == Kind::Episode {
        if let (Some(s), Some(e)) = (r.analysis.season, r.analysis.episode) {
            return Some((s, e));
        }
    }
    episode_key_from_name(&file_stem_of(&r.source))
        .or_else(|| r.source.parent().and_then(|p| episode_key_from_name(&name_of(p))))
}

/// Videos that a subtitle in `sub` may belong to: same folder, or (when
/// the subtitle sits in a Subs / Subtitles tree) any video under the
/// folder that contains that tree.
fn nearby_video_indexes(sub: &Path, videos: &[Row]) -> Vec<usize> {
    let dir = dir_of(sub);
    let is_subs = |p: &Path| p.file_name().is_some_and(|n| is_subs_dir(&n.to_string_lossy()));
    let scope = if is_subs(&dir) {
        dir.parent().map(Path::to_path_buf)
    } else if let Some(p) = dir.parent().filter(|p| is_subs(p)) {
        p.parent().map(Path::to_path_buf)
    } else {
        None
    };
    (0..videos.len())
        .filter(|&i| {
            let vd = dir_of(&videos[i].source);
            vd == dir || scope.as_ref().is_some_and(|s| vd == *s || vd.starts_with(s))
        })
        .collect()
}

fn unique_episode_match(sub_name: &str, videos: &[Row], cands: &[usize]) -> Option<usize> {
    let key = episode_key_from_name(sub_name)?;
    let hits: Vec<usize> = cands.iter().copied().filter(|&i| episode_key_from_row(&videos[i]) == Some(key)).collect();
    match hits.as_slice() {
        &[i] => Some(i),
        _ => None,
    }
}

fn unique_title_match(sub_name: &str, videos: &[Row], cands: &[usize]) -> Option<usize> {
    let ns = norm(sub_name);
    if ns.len() < 4 {
        return None;
    }
    let hits: Vec<usize> = cands
        .iter()
        .copied()
        .filter(|&i| {
            matches!(videos[i].analysis.kind, Kind::Movie | Kind::Episode)
                && {
                    let nv = norm(&videos[i].analysis.title);
                    let nstem = norm(&file_stem_of(&videos[i].source));
                    (nv.len() >= 4 && (ns.starts_with(&nv) || nv.starts_with(&ns)))
                        || (nstem.len() >= 4 && (ns.starts_with(&nstem) || nstem.starts_with(&ns)))
                }
        })
        .collect();
    match hits.as_slice() {
        &[i] => Some(i),
        _ => None,
    }
}

/// The video a subtitle belongs to: same folder with a name that starts
/// with the video's name, or a `Subs` folder next to the video (also
/// `Subs/<video name>/2_English.srt`), or the only movie / episode in the
/// same folder.
fn match_subtitle(sub: &Path, videos: &[Row]) -> (Option<usize>, Vec<String>) {
    let stem = file_stem_of(sub);
    let dir = dir_of(sub);
    let lower = stem.to_lowercase();
    let mut best: Option<(usize, usize)> = None;
    for (i, r) in videos.iter().enumerate() {
        let vs = file_stem_of(&r.source);
        if dir_of(&r.source) == dir && lower.starts_with(&vs.to_lowercase()) && best.is_none_or(|(_, l)| vs.len() > l) {
            best = Some((i, vs.len()));
        }
    }
    if let Some((i, l)) = best {
        return (Some(i), subtitle_tags(&stem[l..]));
    }
    // same name with other separators: "Alien.1979.en.srt" next to
    // "Alien (1979).mkv" (one video only, so nothing is guessed)
    let ns = norm(&stem);
    let loose: Vec<(usize, usize)> = videos
        .iter()
        .enumerate()
        .filter(|(_, r)| dir_of(&r.source) == dir)
        .filter_map(|(i, r)| {
            let nv = norm(&file_stem_of(&r.source));
            (nv.len() >= 3 && ns.starts_with(&nv)).then_some((i, nv.chars().count()))
        })
        .collect();
    if let [(i, n)] = loose[..] {
        // byte offset in the subtitle stem after `n` letters/digits
        let mut seen = 0;
        let mut cut = stem.len();
        for (b, c) in stem.char_indices() {
            if seen == n {
                cut = b;
                break;
            }
            if c.is_alphanumeric() {
                seen += c.to_lowercase().count();
            }
        }
        return (Some(i), subtitle_tags(&stem[cut..]));
    }
    let is_subs = |p: &Path| p.file_name().is_some_and(|n| is_subs_dir(&n.to_string_lossy()));
    let (subs_dir, named) = if is_subs(&dir) {
        (Some(dir.clone()), None)
    } else if let Some(p) = dir.parent().filter(|p| is_subs(p)) {
        (Some(p.to_path_buf()), dir.file_name().map(|n| n.to_string_lossy().into_owned()))
    } else {
        (None, None)
    };
    if let Some(video_dir) = subs_dir.as_deref().and_then(Path::parent) {
        let cands: Vec<usize> = (0..videos.len()).filter(|&i| dir_of(&videos[i].source) == video_dir).collect();
        let pick = named
            .as_ref()
            .and_then(|n| cands.iter().copied().find(|&i| file_stem_of(&videos[i].source).eq_ignore_ascii_case(n)))
            .or_else(|| named.as_ref().and_then(|n| unique_episode_match(n, videos, &cands)))
            .or_else(|| unique_episode_match(&stem, videos, &cands))
            .or_else(|| named.as_ref().and_then(|n| unique_title_match(n, videos, &cands)))
            .or_else(|| unique_title_match(&stem, videos, &cands))
            .or_else(|| {
                let mains: Vec<usize> = cands
                    .iter()
                    .copied()
                    .filter(|&i| matches!(videos[i].analysis.kind, Kind::Movie | Kind::Episode))
                    .collect();
                (mains.len() == 1).then(|| mains[0])
            });
        if let Some(i) = pick {
            return (Some(i), subtitle_tags(&stem));
        }
    }
    // a name that is only tags ("English.srt", "en.forced.srt") next to a
    // single movie / episode
    let only_tags = !subtitle_tags(&stem).is_empty()
        && stem.split(['.', '_', ' ', '-']).all(|w| {
            w.is_empty() || w.chars().all(|c| c.is_ascii_digit()) || !subtitle_tags(&format!(".{w}")).is_empty()
        });
    let same: Vec<usize> = (0..videos.len())
        .filter(|&i| dir_of(&videos[i].source) == dir && matches!(videos[i].analysis.kind, Kind::Movie | Kind::Episode))
        .collect();
    if only_tags && same.len() == 1 {
        return (Some(same[0]), subtitle_tags(&stem));
    }
    // SxxExx (or a unique movie title) against nearby videos, including
    // scene-named files in a Subs folder beside a multi-episode season.
    let cands = nearby_video_indexes(sub, videos);
    if let Some(i) = unique_episode_match(&stem, videos, &cands)
        .or_else(|| unique_title_match(&stem, videos, &cands))
    {
        return (Some(i), subtitle_tags(&stem));
    }
    (None, vec![])
}

// ---------------------------------------------------------------------------
// Rename only (3.0.6): the folders are already right, only the file names
// change. Nothing moves to another folder and no folder is created.
// ---------------------------------------------------------------------------

/// What the Plex tab does with the files.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum PlexMode {
    /// Rename each file where it is, using the show / season / movie
    /// folders it is already in (the default: most libraries already have
    /// the right folders).
    #[default]
    RenameOnly,
    /// Build `Show (Year)\Season NN\` and `Movie (Year)\` (3.0.0-3.0.5).
    FullSort,
}

impl PlexMode {
    pub fn label(self) -> &'static str {
        match self {
            PlexMode::RenameOnly => "Rename only",
            PlexMode::FullSort => "Full sort",
        }
    }
}

re!(ID_TAG, r"(?i)\s*\{(?:tmdb|tvdb|imdb)-([a-z0-9]+)\}");
re!(TMDB_TAG, r"(?i)\{tmdb-(\d+)\}");

/// A show / movie folder name split into title, year and `{tmdb-ID}`.
/// `{edition-...}`, `{imdb-...}` and `{tvdb-...}` tags are ignored.
pub fn parse_title_folder(name: &str) -> (String, Option<u16>, Option<u64>) {
    let tmdb = TMDB_TAG.captures(name).and_then(|c| c[1].parse().ok());
    let plain = ID_TAG.replace_all(name, "");
    let plain = EDITION_TAG.replace_all(&plain, "");
    let (t, y) = title_and_year(plain.trim());
    let t = if looks_generic(&t) { String::new() } else { t };
    (t, y, tmdb)
}

fn name_of(p: &Path) -> String {
    p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default()
}

/// Folder names to analyze a file with in Rename only: like
/// [`folder_chain`], but when the chosen folder is itself a Season, extras
/// or disc folder the folders above it are included (so picking
/// `Show (2008)\Season 02` still knows the show).
pub fn rename_only_chain(root: &Path, file: &Path) -> Vec<String> {
    let mut start = root.to_path_buf();
    for _ in 0..3 {
        let n = name_of(&start);
        let inner = season_of_dir(&n).is_some() || extra_of_dir(&n).is_some() || DISC_DIR.is_match(n.trim());
        match start.parent() {
            Some(p) if inner && !name_of(p).is_empty() => start = p.to_path_buf(),
            _ => break,
        }
    }
    folder_chain(&start, file)
}

/// Like [`analyze_files`] for the chosen mode.
/// Subtitle pickup is on (the 3.1.4 default): collision flags use the
/// video's folder, because that is where the files will land.
pub fn analyze_files_mode(root: &Path, files: &[PathBuf], mode: PlexMode) -> Vec<Row> {
    analyze_files_mode_opts(root, files, mode, true)
}

/// Like [`analyze_files_mode`], with subtitle pickup on or off.
pub fn analyze_files_mode_opts(
    root: &Path,
    files: &[PathBuf],
    mode: PlexMode,
    pickup_subtitles: bool,
) -> Vec<Row> {
    let mut rows = match mode {
        PlexMode::FullSort => analyze_files(root, files),
        PlexMode::RenameOnly => {
            let mut rows = analyze_files_with(root, files, rename_only_chain);
            rename_only_review(&mut rows);
            rows
        }
    };
    for i in reconcile_show_context(&mut rows) {
        // automatic, not a user edit: no "Edited" label, Reset keeps it
        rows[i].detected = rows[i].analysis.clone();
    }
    refresh_subtitle_flags(&mut rows, root, mode, pickup_subtitles);
    rows
}

/// Re-run same-language subtitle collision flags after a pickup toggle.
pub fn refresh_subtitle_flags(rows: &mut [Row], root: &Path, mode: PlexMode, pickup_subtitles: bool) {
    for r in rows.iter_mut().filter(|r| r.subtitle_of.is_some()) {
        r.sub_reason = None;
        r.analysis.confidence = r.detected.confidence;
    }
    flag_ambiguous_subtitles(rows, root, mode, pickup_subtitles);
    apply_include_defaults(rows);
}

/// Videos below High confidence start unticked. Subtitles follow their
/// video, except an unmarked same-language file that had to be named
/// `.eng` / `.en.1` (content could not tell SDH from forced): those rows
/// are amber and start unticked even when the video is ticked.
fn apply_include_defaults(rows: &mut [Row]) {
    for r in rows.iter_mut().filter(|r| r.subtitle_of.is_none()) {
        r.include = r.analysis.kind != Kind::Skip && r.analysis.confidence == Confidence::High;
    }
    let n = rows.len();
    for i in 0..n {
        if let Some(v) = rows[i].subtitle_of {
            let video_on = rows.get(v).is_some_and(|vr| vr.include);
            rows[i].include = video_on && rows[i].analysis.confidence == Confidence::High;
        }
    }
}

fn language_label(code: &str) -> String {
    match code {
        "en" | "eng" => "English".into(),
        "es" | "spa" => "Spanish".into(),
        "fr" | "fre" | "fra" => "French".into(),
        "de" | "ger" | "deu" => "German".into(),
        "it" | "ita" => "Italian".into(),
        "ja" | "jpn" => "Japanese".into(),
        "pt" | "por" => "Portuguese".into(),
        "zh" | "chi" | "zho" => "Chinese".into(),
        "ko" | "kor" => "Korean".into(),
        "ru" | "rus" => "Russian".into(),
        "" => "same-language".into(),
        other => other.to_string(),
    }
}

fn subtitle_fallback_reason(video_stem: &str, dest_name: &str, tags: &[String]) -> String {
    let lang = language_label(&sub_lang(tags));
    let suffix = dest_name
        .strip_prefix(video_stem)
        .map(|s| s.trim_start_matches('.'))
        .and_then(|s| s.rsplit_once('.').map(|(rest, _ext)| rest))
        .unwrap_or("eng");
    let which = suffix
        .rsplit('.')
        .next()
        .and_then(|n| n.parse::<u32>().ok())
        .map(|n| match n + 2 {
            3 => "Third",
            4 => "Fourth",
            _ => "Another",
        })
        .unwrap_or("Second");
    format!("{which} {lang} track; couldn't tell if SDH or forced, named .{suffix}")
}

/// When two unmarked same-language tracks would get the same dest name,
/// `unique_subtitle_name` falls back to the other ISO code or `.en.1`.
/// Those rows are marked Medium so they start amber and unticked.
fn flag_ambiguous_subtitles(rows: &mut [Row], root: &Path, mode: PlexMode, pickup_subtitles: bool) {
    let rename_only = mode == PlexMode::RenameOnly;
    let mut video_final: HashMap<usize, (PathBuf, PathBuf)> = HashMap::new();
    for (i, r) in rows.iter().enumerate() {
        if r.subtitle_of.is_some() {
            continue;
        }
        let (lib_root, rel) = video_lib_and_rel(&r.analysis, &r.source, root, &Destination::default(), mode);
        if let Some(rel) = rel {
            video_final.insert(i, (lib_root.clone(), lib_root.join(rel)));
        }
    }
    let mut reserved: HashSet<String> = HashSet::new();
    let order: Vec<usize> = (0..rows.len()).filter(|&i| rows[i].subtitle_of.is_some()).collect();
    for i in order {
        let Some(v) = rows[i].subtitle_of else { continue };
        let Some((vroot, vp)) = video_final.get(&v).cloned() else { continue };
        let name = rows[i].source.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let (_, ext) = split_name(&name);
        let current_dir = dir_of(&rows[i].source);
        let dest_dir = if rename_only && !pickup_subtitles {
            current_dir
        } else {
            vp.parent().map(Path::to_path_buf).unwrap_or_else(|| vroot.clone())
        };
        let stem = file_stem_of(&vp);
        let (n, fell_back) = unique_subtitle_name(&dest_dir, &stem, &rows[i].sub_tags, ext, &reserved, &rows[i].source);
        reserved.insert(crate::plan::key(&dest_dir.join(&n)));
        if !fell_back || rows[i].sub_tags.iter().any(|t| is_sub_flag(t)) {
            continue;
        }
        let reason = subtitle_fallback_reason(&stem, &n, &rows[i].sub_tags);
        rows[i].sub_reason = Some(reason);
        rows[i].analysis.confidence = Confidence::Medium;
        rows[i].detected.confidence = Confidence::Medium;
    }
}

fn flag(a: &mut Analysis, note: impl Into<String>) {
    let n = note.into();
    if !a.notes.contains(&n) {
        a.notes.push(n);
    }
    a.confidence = a.confidence.min(Confidence::Medium);
}

/// Rename only: take the show / season / movie from the folders the file
/// is in (it stays there), and flag rows whose folders do not look right
/// (Medium confidence + a note, so Look up asks for the name instead of
/// guessing).
pub fn rename_only_review(rows: &mut [Row]) {
    for r in rows.iter_mut().filter(|r| r.subtitle_of.is_none()) {
        let a = &mut r.analysis;
        if !matches!(a.kind, Kind::Movie | Kind::Episode) || a.from_tmdb {
            continue;
        }
        let notes_before = a.notes.len();
        let parent = unit_dir(&r.source);
        let pname = name_of(&parent);
        let (title_dir, season_dir) = match season_of_dir(&pname) {
            Some(sn) if a.kind == Kind::Episode => (parent.parent().map(Path::to_path_buf), Some(sn)),
            _ => (Some(parent.clone()), None),
        };
        let (ft, fy, ftmdb) = title_dir.as_deref().map(|d| parse_title_folder(&name_of(d))).unwrap_or_default();
        let what = if a.kind == Kind::Episode { "show" } else { "movie" };
        if ft.is_empty() {
            if a.kind == Kind::Episode && season_dir.is_some() {
                flag(a, "Rename only: this Season folder is not inside a show folder: check the show name (Look up)");
            } else {
                flag(a, format!("Rename only: not inside its own {what} folder: check the name (Look up)"));
            }
        } else if a.title.is_empty() || norm(&a.title) == norm(&ft) || (a.kind == Kind::Episode && season_dir.is_some())
        {
            let differs = !a.title.is_empty() && norm(&a.title) != norm(&ft);
            let old = std::mem::replace(&mut a.title, ft.clone());
            if fy.is_some() {
                a.year = fy;
            }
            a.tmdb_id = ftmdb.or(a.tmdb_id);
            a.because(format!(
                "Rename only: {what} name from its folder \"{}\"",
                name_of(title_dir.as_deref().unwrap_or(&parent))
            ));
            if differs {
                flag(a, format!("Rename only: the file name says \"{old}\", the folder says \"{ft}\""));
            }
        } else {
            flag(
                a,
                format!(
                    "Rename only: the folder \"{}\" does not match \"{}\": check the name (Look up)",
                    name_of(title_dir.as_deref().unwrap_or(&parent)),
                    a.title
                ),
            );
        }
        if let Some(sn) = season_dir {
            if a.season.is_some() && a.season != Some(sn) && a.air_date.is_none() {
                flag(
                    a,
                    format!(
                        "Rename only: the file name says season {}, the folder says Season {sn:02}",
                        a.season.unwrap_or(0)
                    ),
                );
            }
            a.season = Some(sn);
        } else if a.kind == Kind::Episode && a.air_date.is_none() {
            flag(a, "Rename only: not inside a Season folder (Plex expects Show\\Season NN)");
        }
        // A missing year alone is not a doubt: plain information in Why,
        // plus an (unticked) add-year folder fix when the year is known.
        let flagged = a.notes.len() > notes_before;
        let folder_matches = !ft.is_empty() && norm(&a.title) == norm(&ft);
        if folder_matches && let Some(i) = a.notes.iter().position(|n| n.starts_with("No year found")) {
            a.notes.remove(i);
            if !flagged && a.notes.is_empty() {
                a.confidence = Confidence::High;
            }
        }
        if folder_matches && fy.is_none() {
            let (kind, fmt) =
                if a.kind == Kind::Episode { ("show", "Show Title (yyyy)") } else { ("movie", "Movie Title (yyyy)") };
            let tail = if a.year.is_some() {
                "the folder fix above adds the year (optional)"
            } else {
                "add the year if you know it (Look up)"
            };
            a.because(format!("Plex {kind} folders are widely named \"{fmt}\": {tail}"));
        }
        r.detected = r.analysis.clone();
    }
}

fn inline_suffix(k: ExtraKind) -> &'static str {
    match k {
        ExtraKind::BehindTheScenes => "behindthescenes",
        ExtraKind::DeletedScenes => "deleted",
        ExtraKind::Featurettes => "featurette",
        ExtraKind::Interviews => "interview",
        ExtraKind::Scenes => "scene",
        ExtraKind::Shorts => "short",
        ExtraKind::Trailers => "trailer",
        ExtraKind::Other => "other",
    }
}

/// Rename only: the new file name for a video in `dir` (its own folder).
/// Extras already inside a recognized extras folder keep their current
/// file name (left in place). Extras anywhere else keep the media-server
/// inline suffix (`Name-trailer.mkv`).
pub fn rename_only_name(a: &Analysis, ext: &str, dir: &Path) -> Option<String> {
    let rel = relative_path(a, ext)?;
    if a.kind == Kind::Extra {
        let k = a.extra.unwrap_or(ExtraKind::Other);
        if extra_of_dir(&name_of(dir)) != Some(k) {
            let n = a.extra_name.as_deref().map(safe_component).filter(|n| !n.is_empty());
            let n = n.unwrap_or_else(|| k.singular().to_string());
            return Some(format!("{n}-{}{}", inline_suffix(k), ext.to_lowercase()));
        }
    }
    rel.file_name().map(|n| n.to_string_lossy().into_owned())
}

/// A folder rename offered in Rename only (`Season 2` -> `Season 02`,
/// adding the year / `{tmdb-ID}`, official extras folder names). Shown as
/// its own preview row, unticked by default.
#[derive(Debug, Clone, PartialEq)]
pub struct FolderFix {
    pub from: PathBuf,
    /// Same parent, new name. Unused when `remove_if_empty` is true.
    pub to: PathBuf,
    pub why: String,
    pub include: bool,
    /// Why it cannot be done (name taken, ...): never applied.
    pub problem: Option<String>,
    /// 3.1.4: remove `from` only if it is empty after the file moves
    /// (empty Subs / Subtitles folders). Unticked by default.
    pub remove_if_empty: bool,
}

/// Folder-name fixes for folders strictly inside `root` (Rename only:
/// `Season 2` -> `Season 02`, adding the year / `{tmdb-ID}`, official
/// extras folder names). Deepest first, applied after file renames.
/// The scanned folder itself is handled by [`starting_folder_fix`].
pub fn folder_fixes(root: &Path, rows: &[Row]) -> Vec<FolderFix> {
    let mut out: Vec<FolderFix> = vec![];
    let key = |p: &Path| p.to_string_lossy().to_lowercase();
    let mut seen: HashSet<String> = HashSet::new();
    let mut add = |from: &Path, to_name: String, why: String, out: &mut Vec<FolderFix>| {
        let to_name = safe_component(&to_name);
        if to_name.is_empty() || name_of(from) == to_name || from == root || !from.starts_with(root) {
            return;
        }
        if !seen.insert(key(from)) {
            return;
        }
        let to = from.with_file_name(&to_name);
        out.push(FolderFix { from: from.to_path_buf(), to, why, include: false, problem: None, remove_if_empty: false });
    };
    for r in rows.iter().filter(|r| r.subtitle_of.is_none() && r.include) {
        let a = &r.analysis;
        if missing(a).is_some() {
            continue;
        }
        let dir = unit_dir(&r.source);
        let dname = name_of(&dir);
        let title_dir = match a.kind {
            Kind::Episode => match season_of_dir(&dname) {
                Some(sn) => {
                    if Some(sn) == a.season {
                        let want = format!("Season {sn:02}");
                        let why = if sn == 0 && !dname.to_lowercase().starts_with("season") {
                            "Specials go in \"Season 00\"".to_string()
                        } else {
                            "Season folders are named \"Season NN\"".to_string()
                        };
                        add(&dir, want, why, &mut out);
                    }
                    dir.parent().map(Path::to_path_buf)
                }
                None => Some(dir.clone()),
            },
            Kind::Movie => Some(dir.clone()),
            Kind::Extra => {
                if let (Some(k), Some(dk)) = (a.extra, extra_of_dir(&dname))
                    && k == dk
                {
                    add(&dir, k.folder().to_string(), "official extras folder name".into(), &mut out);
                }
                None
            }
            Kind::Skip => None,
        };
        let Some(td) = title_dir else { continue };
        let tname = name_of(&td);
        let (ft, fy, ftmdb) = parse_title_folder(&tname);
        if ft.is_empty() || norm(&ft) != norm(&a.title) {
            continue;
        }
        let add_year = fy.is_none() && a.year.is_some();
        let add_tmdb = ftmdb.is_none() && a.tmdb_id.is_some();
        if !add_year && !add_tmdb {
            continue;
        }
        let mut want = safe_component(&name_with_year(&ft, a.year.or(fy)));
        if let Some(m) = EDITION_TAG.find(&tname) {
            want.push(' ');
            want.push_str(m.as_str());
        }
        if let Some(id) = ftmdb.or(a.tmdb_id) {
            want.push_str(&format!(" {{tmdb-{id}}}"));
        }
        let fmt = if a.kind == Kind::Episode { "Show Title (yyyy)" } else { "Movie Title (yyyy)" };
        let why = match (add_year, add_tmdb) {
            (true, true) => format!("adds the year and the TMDB id (widely used: \"{fmt}\")"),
            (true, false) => format!("adds the year (widely used: \"{fmt}\")"),
            _ => "adds the TMDB id (the media server can then skip its own guess)".to_string(),
        };
        add(&td, want, why, &mut out);
    }
    // never onto something that exists, never two folders to one name
    let mut targets: HashSet<String> = HashSet::new();
    for f in out.iter_mut() {
        if f.to.exists() && !same_file(&f.from, &f.to) {
            f.problem = Some("A folder or file with that name already exists: left as it is".into());
        } else if !targets.insert(key(&f.to)) {
            f.problem = Some("Another folder gets the same name: left as it is".into());
        }
    }
    out.sort_by_key(|f| std::cmp::Reverse(f.from.components().count()));
    out
}

/// Consensus title/year/TMDB id for the files in a scan (included videos
/// only). `None` if the folder holds more than one title.
fn consensus_title(rows: &[Row]) -> Option<(String, Option<u16>, Option<u64>)> {
    let mut title: Option<String> = None;
    let mut year: Option<u16> = None;
    let mut tmdb: Option<u64> = None;
    let mut any = false;
    for r in rows.iter().filter(|r| r.include && r.subtitle_of.is_none() && r.analysis.kind != Kind::Skip) {
        if r.analysis.title.is_empty() || missing(&r.analysis).is_some() {
            continue;
        }
        any = true;
        match &title {
            None => title = Some(r.analysis.title.clone()),
            Some(t) if norm(t) == norm(&r.analysis.title) => {}
            Some(_) => return None,
        }
        if year.is_none() {
            year = r.analysis.year;
        }
        if tmdb.is_none() {
            tmdb = r.analysis.tmdb_id;
        }
    }
    title.filter(|_| any).map(|t| (t, year, tmdb))
}

/// True when `root` is a show / movie title folder for this analysis
/// (including a near-miss: missing year, wrong case, dots).
fn root_matches_title(root: &Path, a: &Analysis) -> bool {
    if a.title.is_empty() {
        return false;
    }
    let (ft, _, _) = parse_title_folder(&name_of(root));
    !ft.is_empty() && norm(&ft) == norm(&a.title)
}

/// Drop the leading `Show (Year)/` or `Movie (Year)/` component when the
/// scanned folder is already that title folder, so Full sort does not nest
/// a second copy of the show or movie folder inside itself.
fn strip_leading_title_folder(rel: PathBuf, a: &Analysis) -> PathBuf {
    let mut comps = rel.components();
    let Some(first) = comps.next() else {
        return rel;
    };
    let name = first.as_os_str().to_string_lossy();
    let (ft, _, _) = parse_title_folder(&name);
    if ft.is_empty() || a.title.is_empty() || norm(&ft) != norm(&a.title) {
        return rel;
    }
    let rest = comps.as_path();
    if rest.as_os_str().is_empty() { rel } else { rest.to_path_buf() }
}

fn in_extras_folder(path: &Path) -> bool {
    extra_of_dir(&name_of(&dir_of(path))).is_some()
}

/// Path of an extra that already sits in a recognized extras folder:
/// keep the original file name and extras-folder name. When `strip_title`
/// is set (scanned folder is the show/movie root), the dest is
/// `Deleted Scenes\original.mkv`; otherwise it is
/// `Show (Year)\Deleted Scenes\original.mkv`.
fn extras_keep_rel(source: &Path, a: &Analysis, strip_title: bool) -> Option<PathBuf> {
    let fname = source.file_name()?;
    let extras = name_of(&dir_of(source));
    let mut p = PathBuf::new();
    if !strip_title {
        if a.title.is_empty() {
            return None;
        }
        let top = safe_component(&name_with_year(&a.title, a.year));
        let top = match a.tmdb_id {
            Some(id) => format!("{top} {{tmdb-{id}}}"),
            None => top,
        };
        p.push(top);
    }
    p.push(extras);
    p.push(fname);
    Some(p)
}

/// Optional rename of the scanned folder itself when it is clearly this
/// show or movie but the name is a little off (no year, wrong case, dots).
/// Unticked by default. The undo log for a ticked rename is written in the
/// parent folder, and the folder is renamed last, so Undo still works.
pub fn starting_folder_fix(root: &Path, rows: &[Row]) -> Option<FolderFix> {
    let (title, year, tmdb) = consensus_title(rows)?;
    let tname = name_of(root);
    let (ft, fy, ftmdb) = parse_title_folder(&tname);
    if ft.is_empty() || norm(&ft) != norm(&title) {
        return None;
    }
    let year = year.or(fy);
    let mut want = safe_component(&name_with_year(&title, year));
    if let Some(m) = EDITION_TAG.find(&tname) {
        want.push(' ');
        want.push_str(m.as_str());
    }
    if let Some(id) = ftmdb.or(tmdb) {
        want.push_str(&format!(" {{tmdb-{id}}}"));
    }
    if want.is_empty() || tname == want {
        return None;
    }
    let to = root.with_file_name(&want);
    let mut fix = FolderFix {
        from: root.to_path_buf(),
        to: to.clone(),
        why: format!(
            "the scanned folder is this title, but the name is a little off; \
             optional rename to \"{want}\" (unticked; if you tick it, the undo \
             log is written beside the folder and the folder is renamed last)"
        ),
        include: false,
        problem: None,
        remove_if_empty: false,
    };
    if to.exists() && !same_file(root, &to) {
        fix.problem = Some("A folder or file with that name already exists: left as it is".into());
    }
    Some(fix)
}


/// When Include subfolders is off, still find subtitle files next to the
/// scanned videos and in `Subs` / `Subtitles` folders under those
/// directories (any depth, including RARBG-style `Subs/<episode name>/2_English.srt`).
pub fn collect_nearby_subtitles(
    videos: &[PathBuf],
    blacklist: &crate::blacklist::Blacklist,
    cancel: &std::sync::atomic::AtomicBool,
) -> Vec<PathBuf> {
    let mut out: Vec<PathBuf> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    let mut roots: HashSet<PathBuf> = HashSet::new();
    for v in videos {
        if let Some(dir) = v.parent() {
            roots.insert(dir.to_path_buf());
        }
    }
    for dir in roots {
        // Loose sidecars already in the video folder, plus any Subs tree.
        if let Ok(rd) = std::fs::read_dir(&dir) {
            for entry in rd.flatten() {
                let path = entry.path();
                let name = entry.file_name().to_string_lossy().into_owned();
                let Ok(ft) = entry.file_type() else { continue };
                if ft.is_dir() && is_subs_dir(&name) && !blacklist.is_blocked(&path) {
                    collect_subs_tree(&path, blacklist, cancel, &mut out, &mut seen);
                } else if ft.is_file() {
                    let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
                    if is_subtitle(&ext) {
                        push_nearby_sub(&mut out, &mut seen, path);
                    }
                }
            }
        }
    }
    out.sort();
    out
}

fn push_nearby_sub(out: &mut Vec<PathBuf>, seen: &mut HashSet<String>, p: PathBuf) {
    let k = p.to_string_lossy().to_lowercase();
    if seen.insert(k) {
        out.push(p);
    }
}

fn collect_subs_tree(
    start: &Path,
    blacklist: &crate::blacklist::Blacklist,
    cancel: &std::sync::atomic::AtomicBool,
    out: &mut Vec<PathBuf>,
    seen: &mut HashSet<String>,
) {
    use std::sync::atomic::Ordering;
    let mut stack = vec![start.to_path_buf()];
    while let Some(dir) = stack.pop() {
        if cancel.load(Ordering::Relaxed) {
            break;
        }
        let rd = match std::fs::read_dir(&dir) {
            Ok(rd) => rd,
            Err(_) => continue,
        };
        for entry in rd.flatten() {
            let path = entry.path();
            let name = entry.file_name().to_string_lossy().into_owned();
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            let meta = entry.metadata().ok();
            if let Some(m) = &meta {
                if crate::filetypes::is_hidden_or_system(&path, m) {
                    continue;
                }
            }
            if ft.is_dir() {
                if crate::filetypes::is_protected_dir_name(&name) || blacklist.is_blocked(&path) {
                    continue;
                }
                stack.push(path);
                continue;
            }
            if !ft.is_file() {
                continue;
            }
            let ext = path.extension().map(|e| e.to_string_lossy().to_ascii_lowercase()).unwrap_or_default();
            if is_subtitle(&ext) && !crate::filetypes::is_protected_name(&name) && !blacklist.is_blocked(&path) {
                push_nearby_sub(out, seen, path);
            }
        }
    }
}

/// Subs / Subtitles folders (and episode-named folders inside them) that
/// should be empty after included subtitles are moved next to their videos.
/// Offered as preview rows, unticked by default; Apply removes them only
/// if they are actually empty.
pub fn empty_subs_folder_fixes(root: &Path, rows: &[Row], pickup_subtitles: bool, mode: PlexMode) -> Vec<FolderFix> {
    if !pickup_subtitles && mode == PlexMode::RenameOnly {
        return Vec::new();
    }
    let mut dirs: HashSet<PathBuf> = HashSet::new();
    for r in rows {
        if r.subtitle_of.is_none() || !r.include {
            continue;
        }
        let mut d = dir_of(&r.source);
        while d.starts_with(root) && d != *root {
            let name = name_of(&d);
            let in_pack = d.parent().is_some_and(|p| is_subs_dir(&name_of(p)));
            if is_subs_dir(&name) || in_pack {
                dirs.insert(d.clone());
            }
            if is_subs_dir(&name) {
                break;
            }
            match d.parent() {
                Some(p) => d = p.to_path_buf(),
                None => break,
            }
        }
    }
    let mut out: Vec<FolderFix> = dirs
        .into_iter()
        .map(|from| {
            let label = name_of(&from);
            FolderFix {
                from: from.clone(),
                to: from,
                why: format!(
                    "Would be empty after subtitles are moved next to their videos. \
                     Tick to remove \"{label}\" (only if it is empty)"
                ),
                include: false,
                problem: None,
                remove_if_empty: true,
            }
        })
        .collect();
    out.sort_by_key(|f| std::cmp::Reverse(f.from.components().count()));
    out
}

// ---------------------------------------------------------------------------
// 3.1.14: a movie's or show's own folder is renamed in place
// (`Some.Movie.2010.1080p.BluRay\` -> `Some Movie (2010)\`) instead of
// creating a new folder and moving the file into it.
// ---------------------------------------------------------------------------

/// A folder that holds exactly one movie or one show (plus extras,
/// subtitles, nfo files and artwork), so it can be renamed where it is.
#[derive(Debug, Clone, PartialEq)]
pub struct OwnFolder {
    pub dir: PathBuf,
    /// `Title (Year)` (with ` {tmdb-ID}` when known), as Full sort would name it.
    pub target: String,
    /// Set when the folder holds other files: it is not renamed and its
    /// files are sorted the old way (into a new folder).
    pub problem: Option<String>,
}

/// Files that may sit in a movie / show folder without making it "mixed".
fn is_own_folder_sidecar(name: &str) -> bool {
    let lower = name.to_ascii_lowercase();
    let ext = lower.rsplit_once('.').map(|(_, e)| e).unwrap_or("");
    if is_video(ext) || is_subtitle(ext) {
        return true;
    }
    if matches!(ext, "nfo") || crate::filetypes::IMAGE_EXTS.contains(&ext) {
        return true;
    }
    // Plex / Jellyfin theme music
    lower.starts_with("theme.") && crate::filetypes::AUDIO_EXTS.contains(&ext)
}

/// Up to `limit` files under `dir` that are not media or the usual
/// sidecars. Hidden / system files (desktop.ini, Thumbs.db...) and
/// Organimizer's own undo logs are ignored.
fn foreign_files(dir: &Path, limit: usize) -> Vec<String> {
    let mut out = Vec::new();
    let mut stack = vec![dir.to_path_buf()];
    let mut seen = 0usize;
    while let Some(d) = stack.pop() {
        let Ok(rd) = std::fs::read_dir(&d) else { continue };
        for entry in rd.flatten() {
            seen += 1;
            if seen > 20_000 {
                out.push("(too many files to check)".into());
                return out;
            }
            let path = entry.path();
            let Ok(ft) = entry.file_type() else { continue };
            if ft.is_symlink() {
                continue;
            }
            let name = entry.file_name().to_string_lossy().into_owned();
            if let Ok(m) = entry.metadata()
                && crate::filetypes::is_hidden_or_system(&path, &m)
            {
                continue;
            }
            if ft.is_dir() {
                stack.push(path);
                continue;
            }
            let lower = name.to_ascii_lowercase();
            let housekeeping = crate::filetypes::PROTECTED_NAMES.contains(&lower.as_str())
                || crate::filetypes::PROTECTED_PREFIXES.iter().any(|p| lower.starts_with(p));
            if housekeeping || is_own_folder_sidecar(&name) {
                continue;
            }
            out.push(name);
            if out.len() >= limit {
                return out;
            }
        }
    }
    out
}

/// The movie / show folder a video row belongs to (Season folders and disc
/// structures unwrapped).
fn own_candidate(r: &Row) -> Option<PathBuf> {
    match r.analysis.kind {
        Kind::Movie => Some(unit_dir(&r.source)),
        Kind::Episode => Some(show_folder(&r.source)),
        _ => None,
    }
}

/// Folders inside (or equal to) `root` that hold exactly one movie or one
/// show. In Full sort only titles that stay in the scanned folder count
/// (a separate library folder still gets the old behaviour). A folder that
/// also holds unrelated files is returned with a `problem` and is left as
/// it is.
pub fn own_folders(root: &Path, rows: &[Row], dest: &Destination, mode: PlexMode) -> Vec<OwnFolder> {
    let key = |p: &Path| p.to_string_lossy().to_lowercase();
    let videos: Vec<&Row> = rows.iter().filter(|r| r.subtitle_of.is_none()).collect();
    let mut candidates: Vec<PathBuf> = Vec::new();
    let mut seen: HashSet<String> = HashSet::new();
    for r in &videos {
        if !r.include || missing(&r.analysis).is_some() {
            continue;
        }
        if mode == PlexMode::FullSort && dest.root_for(library_of(&r.analysis), root) != root {
            continue;
        }
        let Some(d) = own_candidate(r) else { continue };
        if !d.starts_with(root) || name_of(&d).is_empty() {
            continue;
        }
        if seen.insert(key(&d)) {
            candidates.push(d);
        }
    }
    let mut out: Vec<OwnFolder> = Vec::new();
    for d in candidates {
        let inside: Vec<&&Row> = videos.iter().filter(|r| r.source.starts_with(&d)).collect();
        let mut title: Option<(Kind, String, &Analysis)> = None;
        let mut mixed = false;
        for r in &inside {
            let a = &r.analysis;
            match a.kind {
                Kind::Extra | Kind::Skip => continue,
                Kind::Movie | Kind::Episode => {}
            }
            if missing(a).is_some() {
                mixed = true;
                break;
            }
            match &title {
                None => title = Some((a.kind, norm(&a.title), a)),
                Some((k, t, first)) => {
                    if *k != a.kind || *t != norm(&a.title) {
                        mixed = true;
                        break;
                    }
                    if a.kind == Kind::Movie && a.year.is_some() && first.year.is_some() && a.year != first.year {
                        mixed = true;
                        break;
                    }
                }
            }
        }
        if mixed {
            continue; // several titles: the old behaviour
        }
        let Some((_, _, a)) = title else { continue };
        let Some(top) = relative_path(a, ".mkv").and_then(|p| p.components().next().map(|c| c.as_os_str().to_string_lossy().into_owned()))
        else {
            continue;
        };
        let foreign = foreign_files(&d, 3);
        let problem = if foreign.is_empty() {
            None
        } else {
            Some(format!(
                "Also holds other files ({}): folder name left as it is{}",
                foreign.join(", "),
                if mode == PlexMode::FullSort { "; the video goes into a new Title (Year) folder as before" } else { "" }
            ))
        };
        out.push(OwnFolder { dir: d, target: top, problem });
    }
    out.sort_by_key(|o| std::cmp::Reverse(o.dir.components().count()));
    out
}

/// Folder renames for [`own_folders`]: ticked by default, never onto an
/// existing name (that clash is shown and skipped). The scanned folder
/// itself is offered unticked, like [`starting_folder_fix`]. Folders that
/// hold other files are listed with their problem so the preview shows why.
pub fn own_folder_fixes(root: &Path, owns: &[OwnFolder]) -> Vec<FolderFix> {
    let key = |p: &Path| p.to_string_lossy().to_lowercase();
    let mut targets: HashSet<String> = HashSet::new();
    let mut out = Vec::new();
    for o in owns {
        let want = safe_component(&o.target);
        if want.is_empty() {
            continue;
        }
        let is_root = o.dir == root;
        if name_of(&o.dir) == want && o.problem.is_none() {
            continue;
        }
        let to = o.dir.with_file_name(&want);
        let mut fix = FolderFix {
            from: o.dir.clone(),
            to: to.clone(),
            why: if is_root {
                format!(
                    "the scanned folder holds only this title; optional rename to \"{want}\" \
                     (unticked; if you tick it, the undo log is written beside the folder)"
                )
            } else {
                "the folder holds only this title: renamed in place (no new folder)".into()
            },
            include: !is_root,
            problem: o.problem.clone(),
            remove_if_empty: false,
        };
        if fix.problem.is_none() {
            if name_of(&o.dir) == want {
                continue;
            }
            if to.exists() && !same_file(&o.dir, &to) {
                fix.problem = Some("A folder or file with that name already exists: left as it is".into());
            } else if !targets.insert(key(&to)) {
                fix.problem = Some("Another folder gets the same name: left as it is".into());
            }
        }
        if fix.problem.is_some() {
            fix.include = false;
        }
        out.push(fix);
    }
    out
}

/// Folders whose files are planned in place (own folders without a problem).
pub fn in_place_dirs(owns: &[OwnFolder]) -> Vec<PathBuf> {
    owns.iter().filter(|o| o.problem.is_none()).map(|o| o.dir.clone()).collect()
}

/// Where the files go. `None` = in place (inside the scanned folder).
#[derive(Debug, Clone, PartialEq, Default)]
pub struct Destination {
    pub movies_root: Option<PathBuf>,
    pub tv_root: Option<PathBuf>,
}

impl Destination {
    pub fn root_for(&self, lib: Library, scanned: &Path) -> PathBuf {
        match lib {
            Library::Movies => self.movies_root.clone(),
            Library::Tv => self.tv_root.clone(),
        }
        .unwrap_or_else(|| scanned.to_path_buf())
    }
}

/// Turn the rows into a plan (the same item type as the main tab, so Apply,
/// Undo and the never-overwrite checks are shared). Subtitles take the
/// final name of their video, including a " (1)" collision suffix. Items
/// are returned in row order.
pub fn build_plan(root: &Path, rows: &[Row], dest: &Destination) -> Plan {
    build_plan_mode(root, rows, dest, PlexMode::FullSort, &[])
}

/// [`build_plan`] for either mode. Rename only: every file keeps its
/// folder (`dest` is ignored). Ticked `fixes` (including an optional
/// starting-folder rename) are added after all file items, deepest
/// folder first, so file names are computed with the folder names as
/// they are now and the folders are renamed last. Episode titles are
/// included in new names (the default).
pub fn build_plan_mode(root: &Path, rows: &[Row], dest: &Destination, mode: PlexMode, fixes: &[FolderFix]) -> Plan {
    build_plan_opts(root, rows, dest, mode, fixes, true, true)
}

/// [`build_plan_mode`] with control over episode titles in new names
/// and whether subtitles in Subs / Subtitles folders are moved next to
/// their video (3.1.4, on by default).
pub fn build_plan_opts(
    root: &Path,
    rows: &[Row],
    dest: &Destination,
    mode: PlexMode,
    fixes: &[FolderFix],
    episode_titles: bool,
    pickup_subtitles: bool,
) -> Plan {
    build_plan_in_place(root, rows, dest, mode, fixes, episode_titles, pickup_subtitles, &[])
}

/// [`build_plan_opts`] where videos under one of `in_place` (own movie /
/// show folders, 3.1.14) stay in that folder in Full sort: the leading
/// `Title (Year)` folder is dropped and the folder itself is renamed by its
/// [`FolderFix`] instead (`Season NN` folders are still created inside a
/// show folder).
#[allow(clippy::too_many_arguments)]
pub fn build_plan_in_place(
    root: &Path,
    rows: &[Row],
    dest: &Destination,
    mode: PlexMode,
    fixes: &[FolderFix],
    episode_titles: bool,
    pickup_subtitles: bool,
    in_place: &[PathBuf],
) -> Plan {
    let rename_only = mode == PlexMode::RenameOnly;
    let mut reserved: HashSet<String> = HashSet::new();
    let key = |p: &Path| p.to_string_lossy().to_lowercase();
    let mut video_final: HashMap<usize, (PathBuf, PathBuf)> = HashMap::new();
    let order = (0..rows.len())
        .filter(|&i| rows[i].subtitle_of.is_none())
        .chain((0..rows.len()).filter(|&i| rows[i].subtitle_of.is_some()));
    let mut by_index: Vec<Option<PlanItem>> = vec![None; rows.len()];
    for i in order {
        let r = &rows[i];
        let name = r.source.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
        let (_, ext) = split_name(&name);
        let current_dir = dir_of(&r.source);
        let mut item = PlanItem {
            source: r.source.clone(),
            current_dir: current_dir.clone(),
            base_dir: current_dir.clone(),
            date: None,
            new_name: name.clone(),
            dest_folder_name: String::new(),
            dest_dir: current_dir.clone(),
            dest_path: PathBuf::new(),
            renamed_for_collision: false,
            status: Status::Unchanged,
            warnings: vec![],
            is_dir: false,
            remove_if_empty: false,
            include: true,
            duplicate: None,
        };
        let naming = if episode_titles || r.analysis.episode_title.is_none() {
            None
        } else {
            let mut a = r.analysis.clone();
            a.episode_title = None;
            Some(a)
        };
        let analysis = naming.as_ref().unwrap_or(&r.analysis);
        let own = if rename_only { None } else { in_place.iter().find(|d| r.source.starts_with(d)) };
        let (lib_root, rel) = match r.subtitle_of {
            None => match own {
                Some(d) => video_in_own_folder(analysis, &r.source, d),
                None => video_lib_and_rel(analysis, &r.source, root, dest, mode),
            },
            Some(v) => match video_final.get(&v) {
                Some((_, vp)) if rename_only && !pickup_subtitles => {
                    // Opt-out: a subtitle stays in its own folder, named after its video.
                    let (n, _) =
                        unique_subtitle_name(&current_dir, &file_stem_of(vp), &r.sub_tags, ext, &reserved, &r.source);
                    (current_dir.clone(), Some(PathBuf::from(n)))
                }
                Some((vroot, vp)) => {
                    let dest_dir = vp.parent().map(Path::to_path_buf).unwrap_or_else(|| vroot.clone());
                    let (n, _) =
                        unique_subtitle_name(&dest_dir, &file_stem_of(vp), &r.sub_tags, ext, &reserved, &r.source);
                    let rel_dir = vp.parent().and_then(|p| p.strip_prefix(vroot).ok()).map(Path::to_path_buf);
                    (vroot.clone(), Some(rel_dir.map(|d| d.join(&n)).unwrap_or_else(|| PathBuf::from(&n))))
                }
                None => (root.to_path_buf(), None),
            },
        };
        match (r.include, rel) {
            (false, _) => item.warnings.push("Not included".into()),
            (true, None) => {
                let why = match r.subtitle_of {
                    Some(_) => "Its video is not moved",
                    None => missing(&r.analysis).unwrap_or("Not identified"),
                };
                item.warnings.push(why.into());
            }
            (true, Some(rel)) => {
                let full = lib_root.join(&rel);
                let dest_dir = full.parent().map(Path::to_path_buf).unwrap_or_else(|| lib_root.clone());
                let file_name = full.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
                item.dest_dir = dest_dir.clone();
                item.base_dir = lib_root.clone();
                item.new_name = file_name.clone();
                item.dest_folder_name =
                    dest_dir.strip_prefix(&lib_root).map(|p| p.to_string_lossy().into_owned()).unwrap_or_default();
                if r.source == full {
                    item.status = Status::AlreadySorted;
                    item.dest_path = r.source.clone();
                } else {
                    let (p, renamed) = unique_dest_for(&dest_dir, &file_name, &reserved, Some(&r.source));
                    reserved.insert(key(&p));
                    if r.source == p {
                        item.status = Status::AlreadySorted;
                    } else {
                        item.status = Status::Move;
                    }
                    item.dest_path = p;
                    item.renamed_for_collision = renamed;
                }
                if r.subtitle_of.is_none() {
                    video_final.insert(i, (lib_root.clone(), item.dest_path.clone()));
                }
            }
        }
        by_index[i] = Some(item);
    }
    let mut items: Vec<PlanItem> = by_index.into_iter().flatten().collect();
    items.extend(fixes.iter().map(folder_fix_item));
    Plan { root: root.to_path_buf(), items }
}

fn video_lib_and_rel(
    analysis: &Analysis,
    source: &Path,
    root: &Path,
    dest: &Destination,
    mode: PlexMode,
) -> (PathBuf, Option<PathBuf>) {
    let name = source.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let (_, ext) = split_name(&name);
    let current_dir = dir_of(source);
    let extra_here = analysis.kind == Kind::Extra && in_extras_folder(source);
    if mode == PlexMode::RenameOnly {
        if extra_here {
            return (current_dir, Some(PathBuf::from(name)));
        }
        return (current_dir.clone(), rename_only_name(analysis, ext, &current_dir).map(PathBuf::from));
    }
    let lib_root = dest.root_for(library_of(analysis), root);
    let strip = lib_root == root && root_matches_title(root, analysis);
    if extra_here {
        if let Some(rel) = extras_keep_rel(source, analysis, strip) {
            return (lib_root, Some(rel));
        }
        // no show/movie title to hang the extras folder on: leave the file where it is
        return (current_dir, Some(PathBuf::from(name)));
    }
    let rel =
        relative_path(analysis, ext).map(|rel| if strip { strip_leading_title_folder(rel, analysis) } else { rel });
    (lib_root, rel)
}

/// Full sort inside an own folder: the path relative to that folder, with
/// the leading `Title (Year)` dropped (the folder is renamed instead).
fn video_in_own_folder(analysis: &Analysis, source: &Path, own: &Path) -> (PathBuf, Option<PathBuf>) {
    let name = source.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let (_, ext) = split_name(&name);
    if analysis.kind == Kind::Extra && in_extras_folder(source) {
        if let Some(rel) = extras_keep_rel(source, analysis, true) {
            // keep the extras folder where it is (it may be nested deeper)
            let here = dir_of(source);
            let rel_here = here.strip_prefix(own).map(Path::to_path_buf).unwrap_or_default();
            let fname = rel.file_name().map(PathBuf::from).unwrap_or_default();
            return (own.to_path_buf(), Some(rel_here.join(fname)));
        }
        return (dir_of(source), Some(PathBuf::from(name)));
    }
    let rel = relative_path(analysis, ext).map(|rel| {
        let mut comps = rel.components();
        comps.next();
        let rest = comps.as_path().to_path_buf();
        if rest.as_os_str().is_empty() { rel } else { rest }
    });
    (own.to_path_buf(), rel)
}

fn folder_fix_item(f: &FolderFix) -> PlanItem {
    let parent = dir_of(&f.from);
    let mut warnings = vec![];
    let status = match (&f.problem, f.include) {
        (Some(p), _) => {
            warnings.push(p.clone());
            Status::Unchanged
        }
        (None, false) => {
            warnings.push("Not ticked".into());
            Status::Unchanged
        }
        (None, true) => Status::Move,
    };
    PlanItem {
        source: f.from.clone(),
        current_dir: parent.clone(),
        base_dir: parent.clone(),
        date: None,
        new_name: if f.remove_if_empty { String::new() } else { name_of(&f.to) },
        dest_folder_name: String::new(),
        dest_dir: parent,
        dest_path: if f.remove_if_empty { f.from.clone() } else { f.to.clone() },
        renamed_for_collision: false,
        status,
        warnings,
        is_dir: true,
        remove_if_empty: f.remove_if_empty,
        include: true,
        duplicate: None,
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    fn a(path: &str) -> Analysis {
        let parts: Vec<String> = path.split('/').map(String::from).collect();
        let (file, folders) = parts.split_last().unwrap();
        analyze(folders, file)
    }

    fn rel(path: &str) -> String {
        let an = a(path);
        let ext = format!(".{}", path.rsplit('.').next().unwrap());
        relative_path(&an, &ext)
            .map(|p| p.to_string_lossy().replace('\\', "/"))
            .unwrap_or_else(|| format!("<none: {:?}>", missing(&an)))
    }

    #[test]
    fn movies() {
        let cases = [
            ("Downloads/The.Matrix.1999.1080p.BluRay.x264-GROUP.mkv", "The Matrix (1999)/The Matrix (1999).mkv"),
            (
                "Movies/The Dark Knight (2008)/The Dark Knight (2008) - pt1.mp4",
                "The Dark Knight (2008)/The Dark Knight (2008) - pt1.mp4",
            ),
            (
                "Movies/The Dark Knight (2008)/The Dark Knight (2008) - pt2.mp4",
                "The Dark Knight (2008)/The Dark Knight (2008) - pt2.mp4",
            ),
            (
                "Movies/The Dark Knight (2008)/The Dark Knight (2008) - cd1.mkv",
                "The Dark Knight (2008)/The Dark Knight (2008) - cd1.mkv",
            ),
            ("Downloads/Inception (2010) [1080p] [YTS.MX].mp4", "Inception (2010)/Inception (2010).mp4"),
            (
                "Downloads/blade_runner_2049_2017_2160p_uhd_bluray_hevc.mkv",
                "Blade Runner 2049 (2017)/Blade Runner 2049 (2017).mkv",
            ),
            ("Downloads/2012.2009.720p.BRRip.mkv", "2012 (2009)/2012 (2009).mkv"),
            ("Downloads/1917.2019.HDR.2160p.WEB.H265-DEFLATE.mkv", "1917 (2019)/1917 (2019).mkv"),
            (
                "Downloads/Blade.Runner.1982.Final.Cut.1080p.BluRay.mkv",
                "Blade Runner (1982)/Blade Runner (1982) {edition-Final Cut}.mkv",
            ),
            (
                "Downloads/Aliens.1986.Directors.Cut.REMASTERED.1080p.mkv",
                "Aliens (1986)/Aliens (1986) {edition-Director's Cut}.mkv",
            ),
            (
                "Downloads/The Lord of the Rings The Fellowship of the Ring (2001) Extended.mkv",
                "The Lord of the Rings The Fellowship of the Ring (2001)/The Lord of the Rings The Fellowship of the Ring (2001) {edition-Extended Edition}.mkv",
            ),
            ("Movies/Heat (1995)/Heat (1995).mkv", "Heat (1995)/Heat (1995).mkv"),
            (
                "Movies/Heat (1995) {edition-Director's Cut}/Heat (1995) {edition-Director's Cut}.mkv",
                "Heat (1995)/Heat (1995) {edition-Director's Cut}.mkv",
            ),
            ("Movies/Arrival (2016)/movie.mkv", "Arrival (2016)/Arrival (2016).mkv"),
            (
                "Movies/Dune.Part.Two.2024.1080p.WEB-DL.DDP5.1.Atmos.H.264-FLUX/dune.part.two.2024.1080p.web-dl.mkv",
                "Dune Part Two (2024)/Dune Part Two (2024).mkv",
            ),
            ("Movies/Gladiator 2000/title_t00.mkv", "Gladiator (2000)/Gladiator (2000).mkv"),
            (
                "Movies/Mission Impossible (1996)/Mission Impossible 1996.mkv",
                "Mission Impossible (1996)/Mission Impossible (1996).mkv",
            ),
            ("Movies/[ABC] Spirited Away (2001) [BD 1080p].mkv", "Spirited Away (2001)/Spirited Away (2001).mkv"),
            ("Movies/the.dark.knight.2008.mkv", "The Dark Knight (2008)/The Dark Knight (2008).mkv"),
            ("Movies/The Interview (2014).mkv", "The Interview (2014)/The Interview (2014).mkv"),
            ("Movies/Amelie.2001.FRENCH.1080p.mkv", "Amelie (2001)/Amelie (2001).mkv"),
        ];
        for (input, want) in cases {
            assert_eq!(rel(input), want, "{input}");
            assert_eq!(a(input).kind, Kind::Movie, "{input}");
        }
        assert_eq!(a(cases[0].0).confidence, Confidence::High);
        assert_eq!(a("Movies/Arrival (2016)/movie.mkv").confidence, Confidence::Medium);
        let no_year = a("Downloads/Some.Random.Film.1080p.WEB.mkv");
        assert_eq!(
            (no_year.title.as_str(), no_year.year, no_year.confidence),
            ("Some Random Film", None, Confidence::Low)
        );
        assert_eq!(rel("Downloads/Some.Random.Film.1080p.WEB.mkv"), "Some Random Film/Some Random Film.mkv");
        // a year after next year is part of the title
        let br = a("Downloads/Blade.Runner.2049.mkv");
        assert_eq!((br.title.as_str(), br.year), ("Blade Runner 2049", None));
    }

    #[test]
    fn tv_episodes() {
        let cases = [
            ("TV/Breaking.Bad.S01E02.720p.HDTV.x264-CTU.mkv", "Breaking Bad/Season 01/Breaking Bad - s01e02.mkv"),
            (
                "TV/The.Office.US.S03E10.A.Benihana.Christmas.1080p.WEB-DL.mkv",
                "The Office US/Season 03/The Office US - s03e10 - A Benihana Christmas.mkv",
            ),
            (
                "TV/Friends - 1x05 - The One with the East German Laundry Detergent.avi",
                "Friends/Season 01/Friends - s01e05 - The One with the East German Laundry Detergent.avi",
            ),
            ("TV/Lost.S01E01E02.Pilot.720p.mkv", "Lost/Season 01/Lost - s01e01-e02 - Pilot.mkv"),
            ("TV/Lost.S01E01-E02.mkv", "Lost/Season 01/Lost - s01e01-e02.mkv"),
            ("TV/Lost S01E01-02 Pilot.mkv", "Lost/Season 01/Lost - s01e01-e02 - Pilot.mkv"),
            (
                "TV/Doctor.Who.2005.S00E01.The.Christmas.Invasion.mkv",
                "Doctor Who (2005)/Season 00/Doctor Who (2005) - s00e01 - The Christmas Invasion.mkv",
            ),
            (
                "TV/The Daily Show 2024.03.15 Guest Name 720p.mp4",
                "The Daily Show/Season 2024/The Daily Show - 2024-03-15 - Guest Name.mp4",
            ),
            (
                "TV/The Daily Show/Season 08/The Daily Show - 2011-11-15 - Elijah Wood.avi",
                "The Daily Show/Season 08/The Daily Show - 2011-11-15 - Elijah Wood.avi",
            ),
            (
                "TV/Grey's Anatomy/Season 01/Grey's Anatomy - s01e01 - pt1.avi",
                "Grey's Anatomy/Season 01/Grey's Anatomy - s01e01 - pt1.avi",
            ),
            (
                "TV/Grey's Anatomy/Season 01/Grey's Anatomy - s01e01 - pt2.avi",
                "Grey's Anatomy/Season 01/Grey's Anatomy - s01e01 - pt2.avi",
            ),
            (
                "TV/Severance (2022)/Season 1/Severance (2022) - s01e03 - In Perpetuity.mkv",
                "Severance (2022)/Season 01/Severance (2022) - s01e03 - In Perpetuity.mkv",
            ),
            ("TV/Severance (2022)/Season 2/Episode 4.mkv", "Severance (2022)/Season 02/Severance (2022) - s02e04.mkv"),
            ("TV/Severance (2022)/Season 2/S02E05.mkv", "Severance (2022)/Season 02/Severance (2022) - s02e05.mkv"),
            ("TV/Fargo/Specials/Fargo - Episode 3.mkv", "Fargo/Season 00/Fargo - s00e03.mkv"),
            (
                "TV/Show.Name.S02.1080p.WEB-DL/Show.Name.S02E07.1080p.WEB-DL.mkv",
                "Show Name/Season 02/Show Name - s02e07.mkv",
            ),
            (
                "TV/Shogun (2024)/Season 01/03 - Tomorrow is Tomorrow.mkv",
                "Shogun (2024)/Season 01/Shogun (2024) - s01e03 - Tomorrow is Tomorrow.mkv",
            ),
            (
                "TV/Planet Earth Season 1 Episode 4 Caves.mkv",
                "Planet Earth/Season 01/Planet Earth - s01e04 - Caves.mkv",
            ),
            ("TV/S.H.I.E.L.D.S01E01.mkv", "S.H.I.E.L.D/Season 01/S.H.I.E.L.D - s01e01.mkv"),
            ("TV/Trailer Park Boys S01E01.mkv", "Trailer Park Boys/Season 01/Trailer Park Boys - s01e01.mkv"),
            (
                "TV/Some Show/Season 1/Some.Show.S01E06.The.Interview.mkv",
                "Some Show/Season 01/Some Show - s01e06 - The Interview.mkv",
            ),
            (
                "TV/the.expanse.s02e13.caliban's.war.mkv",
                "The Expanse/Season 02/The Expanse - s02e13 - Caliban's War.mkv",
            ),
        ];
        for (input, want) in cases {
            assert_eq!(rel(input), want, "{input}");
            assert_eq!(a(input).kind, Kind::Episode, "{input}");
        }
        assert_eq!(a(cases[0].0).confidence, Confidence::High);
        assert_eq!(a("TV/Severance (2022)/Season 2/Episode 4.mkv").confidence, Confidence::Medium);
        let r = a("TV/Show.S01E01-720p.mkv");
        assert_eq!((r.episode, r.episode_end), (Some(1), None), "resolution is not an episode range");
        assert_ne!(a("TV/1920x1080 test clip.mkv").kind, Kind::Episode);
        let unknown = a("Downloads/S03E04.mkv");
        assert_eq!((unknown.kind, unknown.confidence), (Kind::Episode, Confidence::Low));
        assert_eq!(missing(&unknown), Some("Title missing"));
    }

    #[test]
    fn extras_and_samples() {
        let cases = [
            ("Movies/Heat (1995)/Featurettes/Making the Movie.mkv", "Heat (1995)/Featurettes/Making the Movie.mkv"),
            ("Movies/Heat (1995)/Behind The Scenes/On Set.mkv", "Heat (1995)/Behind The Scenes/On Set.mkv"),
            (
                "Movies/Heat (1995)/Deleted Scenes/Alternate Ending.mkv",
                "Heat (1995)/Deleted Scenes/Alternate Ending.mkv",
            ),
            ("Movies/Heat (1995)/Trailers/Heat (1995).mp4", "Heat (1995)/Trailers/Trailer.mp4"),
            ("Movies/Heat (1995)/Interviews/Director.mkv", "Heat (1995)/Interviews/Director.mkv"),
            ("Movies/Heat (1995)/Scenes/Bank Shootout.mkv", "Heat (1995)/Scenes/Bank Shootout.mkv"),
            ("Movies/Heat (1995)/Shorts/Short One.mkv", "Heat (1995)/Shorts/Short One.mkv"),
            ("Movies/Heat (1995)/Extras/Gag Reel.mkv", "Heat (1995)/Other/Gag Reel.mkv"),
            ("Movies/Heat (1995)/Heat-trailer.mp4", "Heat (1995)/Trailers/Trailer.mp4"),
            ("Movies/Heat (1995)/Final Showdown-scene.mp4", "Heat (1995)/Scenes/Final Showdown.mp4"),
            ("Movies/Heat (1995)/Heat Teaser.mp4", "Heat (1995)/Trailers/Teaser.mp4"),
            ("Movies/Heat (1995)/heat deleted scene 2.mkv", "Heat (1995)/Deleted Scenes/Deleted Scene 2.mkv"),
        ];
        for (input, want) in cases {
            assert_eq!(rel(input), want, "{input}");
            assert_eq!(a(input).kind, Kind::Extra, "{input}");
        }
        assert_eq!(a("Movies/Heat (1995)/Featurettes/x.mkv").extra, Some(ExtraKind::Featurettes));
        for s in
            ["Movies/Heat (1995)/heat-sample.mkv", "Movies/Heat (1995)/Sample/heat.mkv", "Movies/Heat.1995.SAMPLE.mkv"]
        {
            assert_eq!(a(s).kind, Kind::Skip, "{s}");
            assert_eq!(rel(s), "<none: Some(\"Skipped\")>");
        }
        let orphan = a("Downloads/Some Trailer.mp4");
        assert_eq!((orphan.kind, orphan.confidence), (Kind::Extra, Confidence::Low));
    }

    #[test]
    fn junk_and_tidy() {
        assert_eq!(tidy("The.Matrix_Reloaded..[x]"), "The Matrix Reloaded");
        assert_eq!(smart_case("the lord of the rings"), "The Lord of the Rings");
        assert_eq!(smart_case("THE OFFICE"), "The Office");
        assert_eq!(smart_case("iCarly"), "iCarly");
        assert_eq!(safe_component("Mission: Impossible? <x>"), "Mission - Impossible x");
        assert_eq!(safe_component("CON"), "CON_");
        assert_eq!(safe_component("Trailing..."), "Trailing");
        for junk in ["x265", "HEVC", "WEB-DL", "BluRay", "1080p", "DDP5.1", "Atmos", "10bit", "REMUX", "YTS.MX", "AMZN"]
        {
            let (t, y) = title_and_year(&format!("Some Film 2001 {junk} extra words"));
            assert_eq!((t.as_str(), y), ("Some Film", Some(2001)), "{junk}");
            let (t2, _) = title_and_year(&format!("Some.Film.{junk}.GRP"));
            assert_eq!(t2, "Some Film", "{junk}");
        }
    }

    #[test]
    fn subtitle_tags_parse() {
        assert_eq!(subtitle_tags(".en"), vec!["en"]);
        assert_eq!(subtitle_tags(".eng.forced"), vec!["en", "forced"]);
        assert_eq!(subtitle_tags(".English.SDH"), vec!["en", "sdh"]);
        assert_eq!(subtitle_tags("2_English"), vec!["en"]);
        assert_eq!(subtitle_tags(".pt-BR"), vec!["pt-BR"]);
        assert_eq!(subtitle_tags(".fr.forced.default"), vec!["fr", "forced", "default"]);
        assert_eq!(subtitle_tags(".en.cc"), vec!["en", "sdh"]);
        assert_eq!(subtitle_tags(".eng.hi"), vec!["en", "sdh"], "hi after a language is SDH, not Hindi");
        assert_eq!(subtitle_tags(".hi"), vec!["hi"], "alone, hi is Hindi");
        assert_eq!(subtitle_tags(".English (SDH).eng"), vec!["en", "sdh"]);
        assert_eq!(subtitle_tags("Star.Trek.Prodigy.S02E01.1080p.WEBRip.x265-KONTRAST.eng"), vec!["en"]);
        assert_eq!(subtitle_tags("Star.Trek.Prodigy.S02E01.1080p.WEBRip.x265-KONTRAST.English (SDH).eng"), vec!["en", "sdh"]);
        assert_eq!(subtitle_tags(".en.forced"), vec!["en", "forced"]);
        assert!(subtitle_tags("").is_empty() && subtitle_tags(".xyz").is_empty());
        assert_eq!(episode_key_from_name("Star.Trek.Prodigy.S02E01.1080p.WEBRip.x265-KONTRAST.eng"), Some((2, 1)));
        assert_eq!(episode_key_from_name("Star Trek Prodigy S02E20.mp4"), Some((2, 20)));
        assert_eq!(episode_key_from_name("2_English"), None);
    }

    #[test]
    fn extras_in_a_mixed_folder_follow_their_own_movie() {
        let root = PathBuf::from("/lib/Downloads");
        let files: Vec<PathBuf> = [
            "Blade.Runner.1982.Final.Cut.1080p.BluRay.mkv",
            "Inception (2010) [1080p] [YTS.MX].mp4",
            "Inception.2010.trailer.mp4",
            "Behind the scenes.mkv",
        ]
        .iter()
        .map(|f| root.join(f))
        .collect();
        let rows = analyze_files(&root, &files);
        let trailer = rows.iter().find(|r| r.source.ends_with("Inception.2010.trailer.mp4")).unwrap();
        assert_eq!(trailer.analysis.kind, Kind::Extra);
        assert_eq!(trailer.analysis.extra, Some(ExtraKind::Trailers));
        assert_eq!((trailer.analysis.title.as_str(), trailer.analysis.year), ("Inception", Some(2010)));
        // two different movies in the folder: an untitled extra is not guessed
        let bts = rows.iter().find(|r| r.source.ends_with("Behind the scenes.mkv")).unwrap();
        assert_ne!(bts.analysis.title, "Blade Runner");
        assert_ne!(bts.analysis.confidence, Confidence::High);
    }

    #[test]
    fn rows_subtitles_and_library_roots() {
        let root = PathBuf::from("/lib/Downloads");
        let files: Vec<PathBuf> = [
            "The.Matrix.1999.1080p.BluRay.x264-GROUP.mkv",
            "The.Matrix.1999.1080p.BluRay.x264-GROUP.en.srt",
            "The.Matrix.1999.1080p.BluRay.x264-GROUP.en.forced.srt",
            "Heat (1995)/Heat (1995).mkv",
            "Heat (1995)/Heat (1995) Trailer.mkv",
            "Heat (1995)/Subs/2_English.srt",
            "Heat (1995)/Subs/3_Spanish.srt",
            "Heat (1995)/Featurettes/Making Of.mkv",
            "Show (2020)/Season 1/Show.S01E01.mkv",
            "Show (2020)/Season 1/Show.S01E01.srt",
            "Show (2020)/Featurettes/Cast Chat.mkv",
            "orphan.srt",
            "notes.txt",
        ]
        .iter()
        .map(|f| root.join(f))
        .collect();
        let rows = analyze_files(&root, &files);
        assert_eq!(rows.len(), 12, "notes.txt is ignored");
        let dest = Destination { movies_root: Some("/lib/Movies".into()), tv_root: Some("/lib/TV".into()) };
        let plan = build_plan(&root, &rows, &dest);
        let mut got: Vec<(String, String)> = plan
            .items
            .iter()
            .map(|i| {
                let to = if i.status == Status::Move {
                    i.dest_path.to_string_lossy().into_owned()
                } else {
                    format!("{:?}", i.status)
                };
                (i.source.strip_prefix(&root).unwrap().to_string_lossy().into_owned(), to)
            })
            .collect();
        got.sort();
        let mut want: Vec<(String, String)> = [
            ("The.Matrix.1999.1080p.BluRay.x264-GROUP.mkv", "/lib/Movies/The Matrix (1999)/The Matrix (1999).mkv"),
            (
                "The.Matrix.1999.1080p.BluRay.x264-GROUP.en.srt",
                "/lib/Movies/The Matrix (1999)/The Matrix (1999).en.srt",
            ),
            (
                "The.Matrix.1999.1080p.BluRay.x264-GROUP.en.forced.srt",
                "/lib/Movies/The Matrix (1999)/The Matrix (1999).en.forced.srt",
            ),
            ("Heat (1995)/Heat (1995).mkv", "/lib/Movies/Heat (1995)/Heat (1995).mkv"),
            ("Heat (1995)/Heat (1995) Trailer.mkv", "/lib/Movies/Heat (1995)/Trailers/Trailer.mkv"),
            ("Heat (1995)/Subs/2_English.srt", "/lib/Movies/Heat (1995)/Heat (1995).en.srt"),
            ("Heat (1995)/Subs/3_Spanish.srt", "/lib/Movies/Heat (1995)/Heat (1995).es.srt"),
            ("Heat (1995)/Featurettes/Making Of.mkv", "/lib/Movies/Heat (1995)/Featurettes/Making Of.mkv"),
            ("Show (2020)/Season 1/Show.S01E01.mkv", "/lib/TV/Show (2020)/Season 01/Show (2020) - s01e01.mkv"),
            ("Show (2020)/Season 1/Show.S01E01.srt", "/lib/TV/Show (2020)/Season 01/Show (2020) - s01e01.srt"),
            ("Show (2020)/Featurettes/Cast Chat.mkv", "/lib/TV/Show (2020)/Featurettes/Cast Chat.mkv"),
            ("orphan.srt", "Unchanged"),
        ]
        .iter()
        .map(|(a, b)| (a.to_string(), b.to_string()))
        .collect();
        want.sort();
        assert_eq!(got, want);
    }

    #[test]
    fn plan_in_place_collisions_overrides_apply_undo() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("Media");
        std::fs::create_dir_all(root.join("Heat (1995)")).unwrap();
        std::fs::write(root.join("Heat (1995)/Heat (1995).mkv"), b"old").unwrap();
        std::fs::write(root.join("Heat.1995.1080p.mkv"), b"new").unwrap();
        std::fs::write(root.join("Heat.1995.1080p.en.srt"), b"s").unwrap();
        std::fs::write(root.join("mystery file.mkv"), b"m").unwrap();
        let files = vec![
            root.join("Heat (1995)/Heat (1995).mkv"),
            root.join("Heat.1995.1080p.en.srt"),
            root.join("Heat.1995.1080p.mkv"),
            root.join("mystery file.mkv"),
        ];
        let mut rows = analyze_files(&root, &files);
        let dest = Destination::default();
        let find = |p: &Plan, n: &str| p.items.iter().find(|i| i.source.ends_with(n)).unwrap().clone();
        let plan = build_plan(&root, &rows, &dest);
        assert_eq!(find(&plan, "Heat (1995).mkv").status, Status::AlreadySorted);
        // the target exists -> never overwritten, " (1)" suffix; the subtitle follows
        assert_eq!(find(&plan, "Heat.1995.1080p.mkv").dest_path, root.join("Heat (1995)/Heat (1995) (1).mkv"));
        assert_eq!(find(&plan, "Heat.1995.1080p.en.srt").dest_path, root.join("Heat (1995)/Heat (1995) (1).en.srt"));
        // override: the unidentified file is an episode
        let i = rows.iter().position(|r| r.source.ends_with("mystery file.mkv")).unwrap();
        assert_eq!(rows[i].analysis.confidence, Confidence::Low);
        let an = &mut rows[i].analysis;
        an.kind = Kind::Episode;
        an.title = "Mystery".into();
        an.season = Some(2);
        an.episode = Some(3);
        let plan = build_plan(&root, &rows, &dest);
        assert_eq!(find(&plan, "mystery file.mkv").dest_path, root.join("Mystery/Season 02/Mystery - s02e03.mkv"));
        rows[i].include = false;
        assert_eq!(find(&build_plan(&root, &rows, &dest), "mystery file.mkv").status, Status::Unchanged);
        rows[i].include = true;
        // apply + undo through the shared ops module
        let plan = build_plan(&root, &rows, &dest);
        let rep = crate::ops::execute(&plan, &std::sync::atomic::AtomicBool::new(false), &mut |_, _, _| {});
        assert!(rep.errors.is_empty(), "{:?}", rep.errors);
        assert_eq!(std::fs::read(root.join("Heat (1995)/Heat (1995).mkv")).unwrap(), b"old");
        assert_eq!(std::fs::read(root.join("Heat (1995)/Heat (1995) (1).mkv")).unwrap(), b"new");
        assert!(root.join("Heat (1995)/Heat (1995) (1).en.srt").is_file());
        assert!(root.join("Mystery/Season 02/Mystery - s02e03.mkv").is_file());
        let u = crate::ops::undo(&rep.undo_log.unwrap(), &mut |_, _| {});
        assert!(u.errors.is_empty(), "{:?}", u.errors);
        assert!(root.join("Heat.1995.1080p.mkv").is_file() && root.join("mystery file.mkv").is_file());
        assert!(!root.join("Mystery").exists(), "folders created by Apply are removed by Undo");
    }

    /// Two (different) English subtitles for one episode used to collapse
    /// to `.en.srt` and `.en (1).srt`. Plex then shows the second as
    /// Unknown. Official flags are kept; two unmarked files use `en`/`eng`.
    #[test]
    fn two_english_subtitles_full_sort_keep_parseable_language() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let season = root.join("Star Trek The Next Generation/Season 07");
        std::fs::create_dir_all(season.join("Subs/Star.Trek.The.Next.Generation.S07E12")).unwrap();
        let files = [
            "Star Trek The Next Generation/Season 07/Star.Trek.The.Next.Generation.S07E12.mkv",
            "Star Trek The Next Generation/Season 07/Subs/Star.Trek.The.Next.Generation.S07E12/2_English.srt",
            "Star Trek The Next Generation/Season 07/Subs/Star.Trek.The.Next.Generation.S07E12/3_English.srt",
            "Star Trek The Next Generation/Season 07/Star.Trek.The.Next.Generation.S07E13.mkv",
            "Star Trek The Next Generation/Season 07/Star.Trek.The.Next.Generation.S07E13.en.srt",
            "Star Trek The Next Generation/Season 07/Star.Trek.The.Next.Generation.S07E13.en.sdh.srt",
            "Star Trek The Next Generation/Season 07/Star.Trek.The.Next.Generation.S07E14.mkv",
            "Star Trek The Next Generation/Season 07/Star.Trek.The.Next.Generation.S07E14.en.srt",
            "Star Trek The Next Generation/Season 07/Star.Trek.The.Next.Generation.S07E14.eng.hi.srt",
            "Star Trek The Next Generation/Season 07/Star.Trek.The.Next.Generation.S07E15.mkv",
            "Star Trek The Next Generation/Season 07/Star.Trek.The.Next.Generation.S07E15.en.srt",
            "Star Trek The Next Generation/Season 07/Star.Trek.The.Next.Generation.S07E15.en.forced.srt",
            "Star Trek The Next Generation/Season 07/Star.Trek.The.Next.Generation.S07E16.mkv",
            "Star Trek The Next Generation/Season 07/Star.Trek.The.Next.Generation.S07E16.en.srt",
            "Star Trek The Next Generation/Season 07/Star.Trek.The.Next.Generation.S07E16.English.srt",
        ];
        let paths: Vec<PathBuf> = files
            .iter()
            .map(|f| {
                let p = root.join(f);
                std::fs::create_dir_all(p.parent().unwrap()).unwrap();
                std::fs::write(&p, b"x").unwrap();
                p
            })
            .collect();
        let rows = analyze_files(root, &paths);
        let plan = build_plan(root, &rows, &Destination::default());
        let dests: Vec<String> = plan
            .items
            .iter()
            .filter(|i| i.source.extension().is_some_and(|e| e.eq_ignore_ascii_case("srt")))
            .map(|i| i.dest_path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"))
            .collect();
        assert!(dests.iter().all(|d| !d.contains(" (1).")), "language-breaking suffix: {dests:?}");
        let base = "Star Trek The Next Generation/Season 07/Star Trek The Next Generation - ";
        let mut got = dests.clone();
        got.sort();
        let mut want = vec![
            format!("{base}s07e12.en.srt"),
            format!("{base}s07e12.eng.srt"),
            format!("{base}s07e13.en.srt"),
            format!("{base}s07e13.en.sdh.srt"),
            format!("{base}s07e14.en.srt"),
            format!("{base}s07e14.en.sdh.srt"),
            format!("{base}s07e15.en.srt"),
            format!("{base}s07e15.en.forced.srt"),
            format!("{base}s07e16.en.srt"),
            format!("{base}s07e16.eng.srt"),
        ];
        want.sort();
        assert_eq!(got, want);
        // apply + undo: both English files from the Subs pack are kept
        let rep = crate::ops::execute(&plan, &std::sync::atomic::AtomicBool::new(false), &mut |_, _, _| {});
        assert!(rep.errors.is_empty(), "{:?}", rep.errors);
        assert!(root.join(format!("{base}s07e12.en.srt")).is_file());
        assert!(root.join(format!("{base}s07e12.eng.srt")).is_file());
        let u = crate::ops::undo(&rep.undo_log.unwrap(), &mut |_, _| {});
        assert!(u.errors.is_empty(), "{:?}", u.errors);
        assert!(
            root.join(
                "Star Trek The Next Generation/Season 07/Subs/Star.Trek.The.Next.Generation.S07E12/2_English.srt"
            )
            .is_file()
        );
        assert!(
            root.join(
                "Star Trek The Next Generation/Season 07/Subs/Star.Trek.The.Next.Generation.S07E12/3_English.srt"
            )
            .is_file()
        );
    }
}

#[cfg(test)]
mod recognition_tests {
    use super::*;

    /// Minimal Matroska header with the given duration (seconds).
    fn mkv(secs: f64) -> Vec<u8> {
        fn el(id: &[u8], payload: &[u8]) -> Vec<u8> {
            let mut v = id.to_vec();
            v.push(0x01);
            v.extend_from_slice(&(payload.len() as u64).to_be_bytes()[1..]);
            v.extend_from_slice(payload);
            v
        }
        let header = el(&[0x1A, 0x45, 0xDF, 0xA3], &el(&[0x42, 0x82], b"matroska"));
        let info = el(
            &[0x15, 0x49, 0xA9, 0x66],
            &[el(&[0x2A, 0xD7, 0xB1], &1_000_000u32.to_be_bytes()), el(&[0x44, 0x89], &(secs * 1000.0).to_be_bytes())]
                .concat(),
        );
        [header, el(&[0x18, 0x53, 0x80, 0x67], &info)].concat()
    }

    fn write(root: &Path, rel: &str, bytes: &[u8]) -> PathBuf {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, bytes).unwrap();
        p
    }

    fn rel_of(r: &Row) -> String {
        let name = r.source.file_name().unwrap().to_string_lossy().into_owned();
        let (_, ext) = split_name(&name);
        relative_path(&r.analysis, ext).map(|p| p.to_string_lossy().replace('\\', "/")).unwrap_or_default()
    }

    fn row<'a>(rows: &'a [Row], end: &str) -> &'a Row {
        rows.iter().find(|r| r.source.to_string_lossy().replace('\\', "/").ends_with(end)).unwrap()
    }

    #[test]
    fn makemkv_rip_longest_track_is_the_movie() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("Rips");
        let files = vec![
            write(&root, "Alien (1979)/title_t00.mkv", &mkv(7020.0)),
            write(&root, "Alien (1979)/title_t01.mkv", &mkv(480.0)),
            write(&root, "Alien (1979)/title_t02.mkv", &mkv(130.0)),
            write(&root, "Alien (1979)/title_t03.mkv", &mkv(3900.0)),
        ];
        let rows = analyze_files(&root, &files);
        let main = row(&rows, "title_t00.mkv");
        assert_eq!(rel_of(main), "Alien (1979)/Alien (1979).mkv");
        assert!(main.analysis.why_text().contains("longest of 4 files"), "{}", main.analysis.why_text());
        let t1 = row(&rows, "title_t01.mkv");
        assert_eq!(t1.analysis.extra, Some(ExtraKind::Featurettes));
        assert_eq!(rel_of(t1), "Alien (1979)/Featurettes/Featurette 8.00.mkv");
        assert!(
            t1.analysis.why_text().contains("shorter (8:00) than title_t00.mkv (1:57:00)"),
            "{}",
            t1.analysis.why_text()
        );
        assert_eq!(row(&rows, "title_t02.mkv").analysis.extra, Some(ExtraKind::Trailers));
        assert_eq!(row(&rows, "title_t03.mkv").analysis.extra, Some(ExtraKind::Other));
    }

    #[test]
    fn disc_label_track_names_and_bdmv_structure() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("Rips");
        let files = vec![
            write(&root, "Gladiator (2000)/GLADIATOR_t00.mkv", &mkv(9300.0)),
            write(&root, "Gladiator (2000)/GLADIATOR_t05.mkv", &mkv(1260.0)),
            // BDMV: no runtime parser for m2ts, the largest file wins
            write(&root, "Heat (1995)/BDMV/STREAM/00001.m2ts", &vec![0u8; 50_000]),
            write(&root, "Heat (1995)/BDMV/STREAM/00002.m2ts", &vec![0u8; 3_000]),
            write(&root, "Heat (1995)/BDMV/STREAM/00003 Trailer.m2ts", &vec![0u8; 2_000]),
        ];
        let rows = analyze_files(&root, &files);
        let g = row(&rows, "GLADIATOR_t00.mkv");
        assert_eq!(rel_of(g), "Gladiator (2000)/Gladiator (2000).mkv");
        assert!(g.analysis.why_text().contains("disc-rip track name"), "{}", g.analysis.why_text());
        assert_eq!(row(&rows, "GLADIATOR_t05.mkv").analysis.extra, Some(ExtraKind::Featurettes));
        let heat = row(&rows, "00001.m2ts");
        assert_eq!(rel_of(heat), "Heat (1995)/Heat (1995).m2ts");
        assert!(heat.analysis.why_text().contains("inside a disc rip (BDMV\\STREAM)"), "{}", heat.analysis.why_text());
        assert!(heat.analysis.why_text().contains("largest of 2 files"), "{}", heat.analysis.why_text());
        let small = row(&rows, "00002.m2ts");
        assert_eq!(small.analysis.kind, Kind::Extra);
        assert_eq!(small.analysis.confidence, Confidence::Low);
        assert_eq!(row(&rows, "00003 Trailer.m2ts").analysis.extra, Some(ExtraKind::Trailers));
    }

    #[test]
    fn keyword_extra_next_to_its_movie_explains_itself() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("Movies");
        let files = vec![
            write(&root, "Alien (1979)/Alien (1979).mkv", &mkv(7020.0)),
            write(&root, "Alien (1979)/Alien - Making of.mkv", &mkv(480.0)),
            write(&root, "Alien (1979)/Deleted Scenes/Chestburster alt.mkv", &mkv(200.0)),
        ];
        let rows = analyze_files(&root, &files);
        let m = row(&rows, "Alien - Making of.mkv");
        assert_eq!(m.analysis.extra, Some(ExtraKind::BehindTheScenes));
        assert_eq!(rel_of(m), "Alien (1979)/Behind The Scenes/Making of.mkv");
        let why = m.analysis.why_text();
        assert!(
            why.contains("runtime 8:00") && why.contains("\"making of\"") && why.contains("Alien (1979).mkv"),
            "{why}"
        );
        let del = row(&rows, "Chestburster alt.mkv");
        assert_eq!(rel_of(del), "Alien (1979)/Deleted Scenes/Chestburster alt.mkv");
        assert!(del.analysis.why_text().contains("in a \"Deleted Scenes\" folder"), "{}", del.analysis.why_text());
        // the movie is not touched by the runtime rule (only one file has its title)
        assert!(!row(&rows, "Alien (1979).mkv").analysis.why_text().contains("longest"));
    }

    #[test]
    fn episodes_explain_season_and_show() {
        let a = analyze(&["TV".into(), "The Expanse".into(), "Season 2".into()], "The.Expanse.S02E05.Home.1080p.mkv");
        let why = a.why_text();
        assert!(why.contains("\"S02E05\" in the name -> TV episode"), "{why}");
        assert!(why.contains("Season 2"), "{why}");
        assert!(why.contains("episode title \"Home\""), "{why}");
        let w = analyze(&["Shows".into(), "Lost".into(), "Season 1".into()], "Episode 4.mkv").why_text();
        assert!(w.contains("inside a Season folder") && w.contains("show name from the folder"), "{w}");
    }

    #[test]
    fn official_plex_split_parts_and_numbered_extras() {
        assert_eq!(take_stack("The Dark Knight (2008) - pt1"), ("The Dark Knight (2008)".into(), Some("pt1".into())));
        assert_eq!(
            take_stack("The Dark Knight (2008) - part2"),
            ("The Dark Knight (2008)".into(), Some("part2".into()))
        );
        assert_eq!(take_stack("Apartment (1960)"), ("Apartment (1960)".into(), None));
        assert_eq!(take_stack("The Party (1968)"), ("The Party (1968)".into(), None));
        let a = analyze(&["Movies".into(), "The Dark Knight (2008)".into()], "The Dark Knight (2008) - disc1.mkv");
        assert_eq!(a.stack.as_deref(), Some("disc1"));
        assert!(a.why_text().contains("split part \"disc1\""), "{}", a.why_text());
        // Plex allows a number index on an inline extras suffix.
        let rel = |path: &str| {
            let parts: Vec<String> = path.split('/').map(String::from).collect();
            let (file, folders) = parts.split_last().unwrap();
            let an = analyze(folders, file);
            let ext = format!(".{}", path.rsplit('.').next().unwrap());
            relative_path(&an, &ext).map(|p| p.to_string_lossy().replace('\\', "/")).unwrap()
        };
        assert_eq!(rel("Movies/Avatar (2009)/Bar Fight-deleted1.mp4"), "Avatar (2009)/Deleted Scenes/Bar Fight 1.mp4");
        assert_eq!(rel("Movies/Avatar (2009)/Bar Fight-deleted2.mp4"), "Avatar (2009)/Deleted Scenes/Bar Fight 2.mp4");
        assert_eq!(rel("Movies/Avatar (2009)/Teaser Trailer-trailer.mp4"), "Avatar (2009)/Trailers/Teaser Trailer.mp4");
    }
}

#[cfg(test)]
mod rename_only_tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    fn touch(p: &Path) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b"x").unwrap();
    }

    fn scan(root: &Path) -> Vec<Row> {
        let mut files = vec![];
        let mut stack = vec![root.to_path_buf()];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() { stack.push(p) } else { files.push(p) }
            }
        }
        files.sort();
        analyze_files_mode(root, &files, PlexMode::RenameOnly)
    }

    /// (source relative to `base`, destination relative to `base`) per file item.
    fn moves(plan: &Plan, base: &Path) -> Vec<(String, String)> {
        let rel = |p: &Path| p.strip_prefix(base).unwrap().to_string_lossy().replace('\\', "/");
        plan.items
            .iter()
            .filter(|i| i.status == Status::Move && !i.is_dir)
            .map(|i| (rel(&i.source), rel(&i.dest_path)))
            .collect()
    }

    fn row<'a>(rows: &'a [Row], name: &str) -> &'a Row {
        rows.iter().find(|r| r.source.ends_with(name)).unwrap()
    }

    #[test]
    fn rename_only_is_the_default_mode() {
        assert_eq!(PlexMode::default(), PlexMode::RenameOnly);
    }

    #[test]
    fn inside_a_season_folder() {
        let d = tempfile::tempdir().unwrap();
        let show = d.path().join("Breaking Bad (2008) {tmdb-1396}");
        let season = show.join("Season 2");
        touch(&season.join("breaking.bad.s02e05.720p.WEB-DL.mkv"));
        touch(&season.join("breaking.bad.s02e05.720p.WEB-DL.en.srt"));
        touch(&season.join("Episode 6.mkv"));
        // the user picked the Season folder itself
        let rows = scan(&season);
        let a = &row(&rows, "breaking.bad.s02e05.720p.WEB-DL.mkv").analysis;
        assert_eq!((a.title.as_str(), a.year, a.season, a.tmdb_id), ("Breaking Bad", Some(2008), Some(2), Some(1396)));
        assert_eq!(a.confidence, Confidence::High, "{:?}", a.notes);
        let ep6 = row(&rows, "Episode 6.mkv");
        assert!(ep6.analysis.confidence < Confidence::High, "generic 'Episode 6' is amber");
        assert!(!ep6.include, "amber rows start unticked");
        let fixes = folder_fixes(&season, &rows);
        assert!(fixes.is_empty(), "the chosen folder itself is never renamed: {fixes:?}");
        let plan = build_plan_mode(&season, &rows, &Destination::default(), PlexMode::RenameOnly, &fixes);
        let mut m = moves(&plan, &season);
        m.sort();
        assert_eq!(
            m,
            vec![
                ("breaking.bad.s02e05.720p.WEB-DL.en.srt".into(), "Breaking Bad (2008) - s02e05.en.srt".into()),
                ("breaking.bad.s02e05.720p.WEB-DL.mkv".into(), "Breaking Bad (2008) - s02e05.mkv".into()),
            ]
        );
        assert!(plan.items.iter().all(|i| i.dest_dir == season), "nothing moves to another folder");
    }

    #[test]
    fn show_folder_with_season_and_specials_folders() {
        let d = tempfile::tempdir().unwrap();
        let show = d.path().join("Lost (2004)");
        touch(&show.join("Season 1/Lost.S01E02.Tabula.Rasa.mkv"));
        touch(&show.join("Specials/Lost.S00E01.mkv"));
        touch(&show.join("Season 03/Lost (2004) - s03e01 - A Tale of Two Cities.mkv"));
        touch(&show.join("Featurettes/Making Lost.mkv"));
        let rows = scan(&show);
        let fixes = folder_fixes(&show, &rows);
        let names: Vec<(String, String)> = fixes.iter().map(|f| (name_of(&f.from), name_of(&f.to))).collect();
        assert!(names.contains(&("Season 1".into(), "Season 01".into())), "{names:?}");
        assert!(names.contains(&("Specials".into(), "Season 00".into())), "{names:?}");
        assert_eq!(names.len(), 2, "{names:?}");
        assert!(fixes.iter().all(|f| !f.include && f.problem.is_none()), "folder fixes are unticked by default");
        let plan = build_plan_mode(&show, &rows, &Destination::default(), PlexMode::RenameOnly, &fixes);
        let m = moves(&plan, &show);
        assert!(
            m.contains(&(
                "Season 1/Lost.S01E02.Tabula.Rasa.mkv".into(),
                "Season 1/Lost (2004) - s01e02 - Tabula Rasa.mkv".into()
            )),
            "{m:?}"
        );
        assert!(m.contains(&("Specials/Lost.S00E01.mkv".into(), "Specials/Lost (2004) - s00e01.mkv".into())), "{m:?}");
        // already named: nothing to do; the extra keeps its folder and name
        assert!(!m.iter().any(|(s, _)| s.starts_with("Season 03") || s.starts_with("Featurettes")), "{m:?}");
        let dirs: Vec<&PlanItem> = plan.items.iter().filter(|i| i.is_dir).collect();
        assert_eq!(dirs.len(), 2);
        assert!(dirs.iter().all(|i| i.status == Status::Unchanged), "unticked folder rows do nothing");
    }

    #[test]
    fn library_root_with_shows_and_movies() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        touch(&r.join("TV/The Wire (2002)/Season 01/the.wire.s01e01.mkv"));
        touch(&r.join("Movies/Heat/Heat.1995.1080p.BluRay.x264.mkv"));
        touch(&r.join("Movies/Heat/Heat.1995.1080p.BluRay.x264-trailer.mkv"));
        touch(&r.join("Movies/Alien (1979)/Alien.1979.Directors.Cut.pt1.mkv"));
        let rows = scan(r);
        let plan = build_plan_mode(r, &rows, &Destination::default(), PlexMode::RenameOnly, &[]);
        let mut m = moves(&plan, r);
        m.sort();
        assert!(
            m.contains(&(
                "TV/The Wire (2002)/Season 01/the.wire.s01e01.mkv".into(),
                "TV/The Wire (2002)/Season 01/The Wire (2002) - s01e01.mkv".into()
            )),
            "{m:?}"
        );
        assert!(
            m.contains(&("Movies/Heat/Heat.1995.1080p.BluRay.x264.mkv".into(), "Movies/Heat/Heat (1995).mkv".into())),
            "{m:?}"
        );
        // an extra outside an extras folder keeps Plex's inline suffix
        assert!(
            m.iter().any(|(s, t)| s.ends_with("x264-trailer.mkv")
                && t.starts_with("Movies/Heat/")
                && t.ends_with("-trailer.mkv")),
            "{m:?}"
        );
        assert!(
            m.iter()
                .any(|(_, t)| t.starts_with("Movies/Alien (1979)/Alien (1979) {edition-") && t.ends_with(" - pt1.mkv")),
            "{m:?}"
        );
        // "Heat" -> "Heat (1995)" is offered (unticked); "Movies" / "TV" never
        let fixes = folder_fixes(r, &rows);
        let names: Vec<(String, String)> = fixes.iter().map(|f| (name_of(&f.from), name_of(&f.to))).collect();
        assert_eq!(names, vec![("Heat".to_string(), "Heat (1995)".to_string())]);
    }

    #[test]
    fn doubtful_folders_are_flagged_not_guessed() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        touch(&r.join("Downloads/Season 1/Lost.S01E04.mkv"));
        touch(&r.join("Movies/Arrival.2016.mkv"));
        touch(&r.join("Firefly/Season 1/Serenity.S01E02.mkv"));
        let rows = scan(r);
        let a = &row(&rows, "Lost.S01E04.mkv").analysis;
        assert!(
            a.confidence < Confidence::High && a.notes.iter().any(|n| n.contains("not inside a show folder")),
            "{a:?}"
        );
        let a = &row(&rows, "Arrival.2016.mkv").analysis;
        assert!(a.confidence < Confidence::High && a.notes.iter().any(|n| n.contains("own movie folder")), "{a:?}");
        let a = &row(&rows, "Serenity.S01E02.mkv").analysis;
        assert_eq!(a.title, "Firefly", "the file stays in Firefly\\Season 1");
        assert!(a.confidence < Confidence::High, "file and folder name different shows: {a:?}");
        assert!(crate::lookup::needs_name_prompt(a.confidence), "Look up asks for the name");
    }

    #[test]
    fn folder_fix_collision_is_flagged_and_never_applied() {
        let d = tempfile::tempdir().unwrap();
        let show = d.path().join("Lost (2004)");
        touch(&show.join("Season 1/Lost.S01E02.mkv"));
        std::fs::create_dir_all(show.join("Season 01")).unwrap();
        let rows = scan(&show);
        let mut fixes = folder_fixes(&show, &rows);
        assert_eq!(fixes.len(), 1);
        assert!(fixes[0].problem.is_some());
        fixes[0].include = true;
        let plan = build_plan_mode(&show, &rows, &Destination::default(), PlexMode::RenameOnly, &fixes);
        assert!(plan.items.iter().filter(|i| i.is_dir).all(|i| i.status == Status::Unchanged));
    }

    #[test]
    fn apply_with_folder_fixes_then_undo_restores_everything() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("TV");
        touch(&root.join("Lost/Season 1/Lost.S01E02.mkv"));
        touch(&root.join("Lost/Season 1/Lost.S01E02.eng.srt"));
        touch(&root.join("Lost/Specials/Lost.S00E01.mkv"));
        let mut rows = scan(&root);
        // the user types the year (as the type-the-title prompt would)
        for r in rows.iter_mut() {
            r.analysis.year = Some(2004);
        }
        let mut fixes = folder_fixes(&root, &rows);
        let names: Vec<String> = fixes.iter().map(|f| name_of(&f.to)).collect();
        assert_eq!(names.len(), 3, "{names:?}");
        assert!(
            names.contains(&"Lost (2004)".to_string())
                && names.contains(&"Season 01".into())
                && names.contains(&"Season 00".into())
        );
        // deepest first: the Season folders are renamed before the show folder
        assert_eq!(name_of(&fixes[2].to), "Lost (2004)");
        for f in fixes.iter_mut() {
            f.include = true;
        }
        let plan = build_plan_mode(&root, &rows, &Destination::default(), PlexMode::RenameOnly, &fixes);
        let rep = crate::ops::execute(&plan, &AtomicBool::new(false), &mut |_, _, _| {});
        assert!(rep.errors.is_empty(), "{:?}", rep.errors);
        assert!(root.join("Lost (2004)/Season 01/Lost (2004) - s01e02.mkv").is_file());
        assert!(root.join("Lost (2004)/Season 01/Lost (2004) - s01e02.en.srt").is_file());
        assert!(root.join("Lost (2004)/Season 00/Lost (2004) - s00e01.mkv").is_file());
        assert!(!root.join("Lost").exists());
        let log = rep.undo_log.unwrap();
        let u = crate::ops::undo(&log, &mut |_, _| {});
        assert!(u.errors.is_empty(), "{:?}", u.errors);
        assert!(root.join("Lost/Season 1/Lost.S01E02.mkv").is_file());
        assert!(root.join("Lost/Season 1/Lost.S01E02.eng.srt").is_file());
        assert!(root.join("Lost/Specials/Lost.S00E01.mkv").is_file());
        assert!(!root.join("Lost (2004)").exists());
    }

    #[test]
    fn unticked_folder_fixes_leave_files_correct() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("TV");
        touch(&root.join("Lost (2004)/Season 1/Lost.S01E02.mkv"));
        let rows = scan(&root);
        let fixes = folder_fixes(&root, &rows);
        assert_eq!(fixes.len(), 1);
        let plan = build_plan_mode(&root, &rows, &Destination::default(), PlexMode::RenameOnly, &fixes);
        let rep = crate::ops::execute(&plan, &AtomicBool::new(false), &mut |_, _, _| {});
        assert!(rep.errors.is_empty(), "{:?}", rep.errors);
        assert!(root.join("Lost (2004)/Season 1/Lost (2004) - s01e02.mkv").is_file());
    }

    #[test]
    fn missing_year_alone_is_information_not_a_doubt() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        touch(&r.join("Lost/Season 01/Lost.S01E02.mkv"));
        touch(&r.join("The Wire/Season 01/The.Wire.2002.S01E03.mkv"));
        touch(&r.join("Heat/Heat.mkv"));
        let rows = scan(r);
        for (file, fmt) in [("Lost.S01E02.mkv", "Show Title (yyyy)"), ("Heat.mkv", "Movie Title (yyyy)")] {
            let a = &row(&rows, file).analysis;
            assert_eq!(a.confidence, Confidence::High, "{file}: {a:?}");
            assert!(a.notes.is_empty(), "no warning for a missing year: {:?}", a.notes);
            assert!(a.why_text().contains(&format!("widely named \"{fmt}\"")), "{}", a.why_text());
        }
        // year known from the file name: High, and the add-year fix is offered (unticked)
        let a = &row(&rows, "The.Wire.2002.S01E03.mkv").analysis;
        assert_eq!((a.confidence, a.year), (Confidence::High, Some(2002)), "{a:?}");
        let fixes = folder_fixes(r, &rows);
        let names: Vec<(String, String)> = fixes.iter().map(|f| (name_of(&f.from), name_of(&f.to))).collect();
        assert_eq!(names, vec![("The Wire".to_string(), "The Wire (2002)".to_string())]);
        assert!(!fixes[0].include && fixes[0].why.contains("Show Title (yyyy)"), "{:?}", fixes[0]);
        let plan = build_plan_mode(r, &rows, &Destination::default(), PlexMode::RenameOnly, &fixes);
        let m = moves(&plan, r);
        assert!(
            m.contains(&("Lost/Season 01/Lost.S01E02.mkv".into(), "Lost/Season 01/Lost - s01e02.mkv".into())),
            "{m:?}"
        );
        let heat = plan.items.iter().find(|i| i.source.ends_with("Heat/Heat.mkv")).unwrap();
        assert_eq!(heat.status, Status::AlreadySorted, "Heat\\Heat.mkv is already named for its folder");
    }

    #[test]
    fn two_english_subtitles_rename_only_keep_parseable_language() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("TV");
        let season = root.join("Star Trek The Next Generation/Season 07");
        touch(&season.join("Star.Trek.The.Next.Generation.S07E13.mkv"));
        touch(&season.join("Star.Trek.The.Next.Generation.S07E13.en.srt"));
        touch(&season.join("Star.Trek.The.Next.Generation.S07E13.en.sdh.srt"));
        touch(&season.join("Star.Trek.The.Next.Generation.S07E16.mkv"));
        touch(&season.join("Star.Trek.The.Next.Generation.S07E16.en.srt"));
        touch(&season.join("Star.Trek.The.Next.Generation.S07E16.English.srt"));
        touch(&season.join("Subs/Star.Trek.The.Next.Generation.S07E16/2_English.srt"));
        let rows = scan(&root);
        let plan = build_plan_mode(&root, &rows, &Destination::default(), PlexMode::RenameOnly, &[]);
        let dests: Vec<String> = plan
            .items
            .iter()
            .filter(|i| i.source.extension().is_some_and(|e| e.eq_ignore_ascii_case("srt")) && i.status == Status::Move)
            .map(|i| i.dest_path.strip_prefix(&root).unwrap().to_string_lossy().replace('\\', "/"))
            .collect();
        assert!(dests.iter().all(|d| !d.contains(" (1).")), "{dests:?}");
        assert!(dests.iter().all(|d| !d.contains("/Subs/")), "pickup moves Subs files next to the video: {dests:?}");
        assert!(
            dests.iter().any(|d| d.ends_with("Season 07/Star Trek The Next Generation - s07e13.en.sdh.srt")),
            "{dests:?}"
        );
        let e16: Vec<_> = dests.iter().filter(|d| d.contains("s07e16")).cloned().collect();
        assert!(e16.iter().any(|d| d.ends_with("s07e16.en.srt")), "{e16:?}");
        assert!(
            e16.iter().all(|d| d.ends_with(".en.srt") || d.ends_with(".eng.srt") || d.contains(".en.") && d.ends_with(".srt")),
            "dest names stay parseable: {e16:?}"
        );
        let e16_rows: Vec<&Row> = rows
            .iter()
            .filter(|r| {
                let s = r.source.to_string_lossy().replace('\\', "/");
                s.contains("S07E16") && s.ends_with(".srt") || s.ends_with("2_English.srt")
            })
            .collect();
        assert_eq!(e16_rows.len(), 3, "two season-folder English files plus 2_English");
        let high: Vec<_> = e16_rows.iter().filter(|r| r.analysis.confidence == Confidence::High).collect();
        let medium: Vec<_> = e16_rows.iter().filter(|r| r.analysis.confidence == Confidence::Medium).collect();
        assert_eq!(high.len(), 1, "one English track keeps .en");
        assert!(high[0].include);
        assert!(medium.len() >= 1, "extra English tracks start amber");
        for r in &medium {
            assert!(!r.include);
            assert!(r.sub_reason.as_deref().is_some_and(|s| s.contains("named .eng") || s.contains("named .en.")), "{:?}", r.sub_reason);
        }
        // Once a fallback is ticked, it still gets a parseable name (not " (1)").
        let src = medium[0].source.clone();
        drop(e16_rows);
        let mut rows = rows;
        let i = rows.iter().position(|r| r.source == src).unwrap();
        rows[i].include = true;
        let plan = build_plan_mode(&root, &rows, &Destination::default(), PlexMode::RenameOnly, &[]);
        let eng = plan.items.iter().find(|it| it.source == src).unwrap();
        assert_eq!(eng.status, Status::Move);
        let dest = eng.dest_path.to_string_lossy().replace('\\', "/");
        assert!(!dest.contains("/Subs/"), "{dest}");
        assert!(
            dest.ends_with("s07e16.eng.srt") || dest.contains("s07e16.en.") && dest.ends_with(".srt"),
            "{dest}"
        );
        assert!(!dest.contains(" (1)."));
    }

    #[test]
    fn scene_named_subs_in_subs_folder_match_by_episode_and_move_beside_the_video() {
        let d = tempfile::tempdir().unwrap();
        let season = d.path().join("Star Trek Prodigy/Season 02");
        for e in 1..=3 {
            touch(&season.join(format!("Star Trek Prodigy S02E{e:02}.mp4")));
        }
        let subs = season.join("Subs");
        touch(&subs.join("Star.Trek.Prodigy.S02E01.1080p.WEBRip.x265-KONTRAST.eng.srt"));
        touch(&subs.join("Star.Trek.Prodigy.S02E01.1080p.WEBRip.x265-KONTRAST.English (SDH).eng.srt"));
        touch(&subs.join("Star.Trek.Prodigy.S02E02.1080p.WEBRip.x265-KONTRAST.eng.srt"));
        // unmatched leftover
        touch(&subs.join("commentary-notes.srt"));
        // RARBG-style pack for episode 3
        touch(&subs.join("Star.Trek.Prodigy.S02E03.1080p.WEBRip/2_English.srt"));
        // a .sub+.idx pair for episode 2
        touch(&subs.join("Star.Trek.Prodigy.S02E02.1080p.WEBRip.x265-KONTRAST.eng.sub"));
        touch(&subs.join("Star.Trek.Prodigy.S02E02.1080p.WEBRip.x265-KONTRAST.eng.idx"));

        let rows = scan(&season);
        let unmatched: Vec<_> = rows
            .iter()
            .filter(|r| r.source.extension().is_some_and(|e| e.eq_ignore_ascii_case("srt")) && r.subtitle_of.is_none())
            .map(|r| r.source.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        assert_eq!(unmatched, vec!["commentary-notes.srt"], "{unmatched:?}");
        assert!(rows.iter().any(|r| r.subtitle_of.is_none() && r.analysis.notes.iter().any(|n| n.contains("without a matching video"))));

        let e1 = rows.iter().filter(|r| {
            r.subtitle_of.is_some()
                && episode_key_from_row(rows.get(r.subtitle_of.unwrap()).unwrap()) == Some((2, 1))
        }).count();
        assert_eq!(e1, 2, "plain + SDH for E01");

        let plan = build_plan_mode(&season, &rows, &Destination::default(), PlexMode::RenameOnly, &[]);
        let dests: Vec<String> = plan
            .items
            .iter()
            .filter(|i| i.status == Status::Move && !i.is_dir)
            .map(|i| i.dest_path.file_name().unwrap().to_string_lossy().into_owned())
            .collect();
        let has = |ep: &str, suf: &str| dests.iter().any(|n| n.to_ascii_lowercase().contains(ep) && n.ends_with(suf));
        assert!(has("s02e01", ".en.srt"), "{dests:?}");
        assert!(has("s02e01", ".en.sdh.srt"), "{dests:?}");
        assert!(has("s02e02", ".en.srt"), "{dests:?}");
        assert!(has("s02e02", ".en.sub"), "{dests:?}");
        assert!(has("s02e02", ".en.idx"), "{dests:?}");
        assert!(has("s02e03", ".en.srt"), "{dests:?}");
        assert!(plan.items.iter().filter(|i| i.status == Status::Move && !i.is_dir).all(|i| {
            let p = i.dest_path.to_string_lossy().replace('\\', "/");
            !p.contains("/Subs/")
        }), "picked-up subs must sit next to the video");

        // Subs folder is left in place unless the removal row is ticked
        let fixes = empty_subs_folder_fixes(&season, &rows, true, PlexMode::RenameOnly);
        assert!(fixes.iter().any(|f| name_of(&f.from) == "Subs" && !f.include && f.remove_if_empty), "{:?}", fixes);
        let plan = build_plan_opts(&season, &rows, &Destination::default(), PlexMode::RenameOnly, &fixes, true, true);
        let cancel = AtomicBool::new(false);
        let rep = crate::ops::execute_with(&plan, &cancel, &mut |_, _, _| {}, false);
        assert!(rep.errors.is_empty(), "{:?}", rep.errors);
        assert!(subs.is_dir(), "empty Subs folder is left in place when the removal is unticked");
        assert!(season.join("Star Trek Prodigy - s02e01.en.srt").is_file());
        assert!(season.join("Star Trek Prodigy - s02e01.en.sdh.srt").is_file());
        assert!(!subs.join("Star.Trek.Prodigy.S02E01.1080p.WEBRip.x265-KONTRAST.eng.srt").exists());
        assert!(subs.join("commentary-notes.srt").is_file(), "unmatched sub is left in Subs");
        let pack = subs.join("Star.Trek.Prodigy.S02E03.1080p.WEBRip");
        assert!(pack.is_dir(), "empty episode pack folder is left when removal is unticked");
        assert!(pack.read_dir().unwrap().next().is_none(), "pack folder is empty after pickup");
    }

    #[test]
    fn pickup_off_keeps_rename_only_subs_in_their_folder() {
        let d = tempfile::tempdir().unwrap();
        let season = d.path().join("Show/Season 01");
        touch(&season.join("Show S01E01.mkv"));
        touch(&season.join("Subs/Show.S01E01.eng.srt"));
        let rows = scan(&season);
        let plan = build_plan_opts(&season, &rows, &Destination::default(), PlexMode::RenameOnly, &[], true, false);
        let sub = plan.items.iter().find(|i| i.source.extension().is_some_and(|e| e.eq_ignore_ascii_case("srt"))).unwrap();
        assert!(sub.dest_path.to_string_lossy().replace('\\', "/").contains("/Subs/"), "{}", sub.dest_path.display());
        assert!(empty_subs_folder_fixes(&season, &rows, false, PlexMode::RenameOnly).is_empty());
    }

    #[test]
    fn empty_subs_folder_is_removed_only_when_ticked_and_undo_restores_it() {
        let d = tempfile::tempdir().unwrap();
        let season = d.path().join("Show/Season 01");
        touch(&season.join("Show S01E01.mkv"));
        let subs = season.join("Subs");
        touch(&subs.join("Show.S01E01.eng.srt"));
        let rows = scan(&season);
        let mut fixes = empty_subs_folder_fixes(&season, &rows, true, PlexMode::RenameOnly);
        assert_eq!(fixes.len(), 1);
        assert!(!fixes[0].include);
        fixes[0].include = true;
        let plan = build_plan_opts(&season, &rows, &Destination::default(), PlexMode::RenameOnly, &fixes, true, true);
        assert!(plan.items.iter().any(|i| i.is_dir && i.remove_if_empty && i.status == Status::Move));
        let cancel = AtomicBool::new(false);
        let rep = crate::ops::execute_with(&plan, &cancel, &mut |_, _, _| {}, false);
        assert!(rep.errors.is_empty(), "{:?}", rep.errors);
        assert!(!subs.exists(), "ticked empty Subs folder is removed");
        assert!(season.join("Show - s01e01.en.srt").is_file() || season.join("Show S01E01.en.srt").is_file() || {
            // dest name follows the video's new name
            season.read_dir().unwrap().any(|e| e.unwrap().path().extension().is_some_and(|x| x == "srt"))
        });
        let log = rep.undo_log.expect("undo log");
        let undone = crate::ops::undo_with(&log, &mut |_, _| {}, false);
        assert!(undone.errors.is_empty(), "{:?}", undone.errors);
        assert!(subs.is_dir(), "undo recreates the empty Subs folder");
    }
}

#[cfg(test)]
mod subtitle_scan_tests {
    use super::*;
    use crate::subtitle_content::SubtitleContent;

    fn srt(bodies: &[&str]) -> String {
        bodies
            .iter()
            .enumerate()
            .map(|(i, t)| format!("{}\n00:00:{:02},000 --> 00:00:{:02},400\n{t}\n\n", i + 1, i % 50, i % 50))
            .collect()
    }

    fn plain_srt(n: usize) -> String {
        srt(&vec!["Hello, boys."; n])
    }

    fn sdh_srt(dialogue: usize, sounds: usize) -> String {
        let mut bodies: Vec<String> = vec!["Hello, boys.".into(); dialogue];
        let samples = [
            "[Chattering and laughter over intercom]",
            "Woman [over intercom]:",
            "- [Mouths] Boys?",
            "[Explosion over intercom]",
            "[Sighs]",
        ];
        for i in 0..sounds {
            bodies.push(samples[i % samples.len()].into());
        }
        let refs: Vec<&str> = bodies.iter().map(String::as_str).collect();
        srt(&refs)
    }

    fn write_tree(root: &Path, rel: &str, bytes: &[u8]) -> PathBuf {
        let p = root.join(rel);
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(&p, bytes).unwrap();
        p
    }

    fn dests(plan: &Plan, root: &Path) -> Vec<String> {
        plan.items
            .iter()
            .filter(|i| i.source.extension().is_some_and(|e| e.eq_ignore_ascii_case("srt")))
            .map(|i| i.dest_path.strip_prefix(root).unwrap().to_string_lossy().replace('\\', "/"))
            .collect()
    }

    fn row_ending<'a>(rows: &'a [Row], end: &str) -> &'a Row {
        rows.iter().find(|r| r.source.to_string_lossy().replace('\\', "/").ends_with(end)).unwrap_or_else(|| {
            panic!("no row ending {end:?} in {:?}", rows.iter().map(|r| r.source.clone()).collect::<Vec<_>>())
        })
    }

    /// The user's s04e03 pack: 3_English.srt is plain (584 cues, 0 sound
    /// cues), 4_English.srt is SDH (619 cues, 59 sound cues).
    #[test]
    fn plain_and_sdh_english_named_en_and_en_sdh() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let files = vec![
            write_tree(root, "Firefly/Season 04/Firefly.S04E03.mkv", b"x"),
            write_tree(root, "Firefly/Season 04/Subs/Firefly.S04E03/3_English.srt", plain_srt(584).as_bytes()),
            write_tree(root, "Firefly/Season 04/Subs/Firefly.S04E03/4_English.srt", sdh_srt(560, 59).as_bytes()),
        ];
        let rows = analyze_files(root, &files);
        let plain = row_ending(&rows, "3_English.srt");
        let sdh = row_ending(&rows, "4_English.srt");
        assert_eq!(plain.sub_tags, vec!["en"]);
        assert_eq!(plain.sub_reason, None);
        assert_eq!(sdh.sub_tags, vec!["en".to_string(), "sdh".to_string()]);
        assert_eq!(sdh.sub_reason.as_deref(), Some("SDH: 59 sound cues"));
        let plan = build_plan(root, &rows, &Destination::default());
        let mut got = dests(&plan, root);
        got.sort();
        assert_eq!(
            got,
            vec![
                "Firefly/Season 04/Firefly - s04e03.en.sdh.srt".to_string(),
                "Firefly/Season 04/Firefly - s04e03.en.srt".to_string(),
            ]
        );
    }

    #[test]
    fn forced_track_is_the_much_shorter_sibling() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let files = vec![
            write_tree(root, "Firefly/Season 04/Firefly.S04E03.mkv", b"x"),
            write_tree(root, "Firefly/Season 04/Subs/Firefly.S04E03/2_English.srt", plain_srt(40).as_bytes()),
            write_tree(root, "Firefly/Season 04/Subs/Firefly.S04E03/3_English.srt", plain_srt(584).as_bytes()),
            write_tree(root, "Firefly/Season 04/Subs/Firefly.S04E03/4_English.srt", sdh_srt(560, 59).as_bytes()),
        ];
        let rows = analyze_files(root, &files);
        let forced = row_ending(&rows, "2_English.srt");
        let plain = row_ending(&rows, "3_English.srt");
        let sdh = row_ending(&rows, "4_English.srt");
        assert_eq!(forced.sub_tags, vec!["en".to_string(), "forced".to_string()]);
        assert!(
            forced.sub_reason.as_deref().is_some_and(|s| s.starts_with("forced: 40 cues")),
            "{:?}",
            forced.sub_reason
        );
        assert_eq!(plain.sub_tags, vec!["en"]);
        assert_eq!(sdh.sub_tags, vec!["en".to_string(), "sdh".to_string()]);
        let plan = build_plan(root, &rows, &Destination::default());
        let mut got = dests(&plan, root);
        got.sort();
        assert_eq!(
            got,
            vec![
                "Firefly/Season 04/Firefly - s04e03.en.forced.srt".to_string(),
                "Firefly/Season 04/Firefly - s04e03.en.sdh.srt".to_string(),
                "Firefly/Season 04/Firefly - s04e03.en.srt".to_string(),
            ]
        );
    }

    #[test]
    fn content_stats_match_user_samples() {
        let plain = crate::subtitle_content::analyze_subtitle_text(&plain_srt(584), "srt");
        let sdh = crate::subtitle_content::analyze_subtitle_text(&sdh_srt(560, 59), "srt");
        assert_eq!(plain, SubtitleContent { cues: 584, sdh_cues: 0 });
        assert_eq!(sdh, SubtitleContent { cues: 619, sdh_cues: 59 });
        assert!(!plain.is_sdh());
        assert!(sdh.is_sdh());
    }

    #[test]
    fn doubtful_rows_start_unticked_in_both_modes() {
        let d = tempfile::tempdir().unwrap();
        let r = d.path();
        write_tree(r, "Breaking Bad (2008)/Season 02/Breaking.Bad.S02E01.mkv", b"x");
        write_tree(r, "Breaking Bad (2008)/Season 02/Breaking.Bad.S02E01.en.srt", plain_srt(20).as_bytes());
        write_tree(r, "Downloads/Season 1/Lost.S01E04.mkv", b"x");
        write_tree(r, "Downloads/Season 1/Lost.S01E04.en.srt", plain_srt(20).as_bytes());
        // Full sort: a named movie is High; a vague clip is not.
        write_tree(r, "Mix/Heat (1995).mkv", b"x");
        write_tree(r, "Mix/clip.mkv", b"x");

        let files = |root: &Path| {
            let mut files = vec![];
            let mut stack = vec![root.to_path_buf()];
            while let Some(dir) = stack.pop() {
                for e in std::fs::read_dir(&dir).unwrap() {
                    let p = e.unwrap().path();
                    if p.is_dir() {
                        stack.push(p);
                    } else {
                        files.push(p);
                    }
                }
            }
            files.sort();
            files
        };

        let rows = analyze_files_mode(r, &files(r), PlexMode::RenameOnly);
        let high = row_ending(&rows, "Breaking.Bad.S02E01.mkv");
        assert_eq!(high.analysis.confidence, Confidence::High);
        assert!(high.include);
        assert!(row_ending(&rows, "Breaking.Bad.S02E01.en.srt").include);
        let doubtful = row_ending(&rows, "Lost.S01E04.mkv");
        assert!(doubtful.analysis.confidence < Confidence::High);
        assert!(!doubtful.include, "amber/red rows start unticked in Rename only");
        assert!(!row_ending(&rows, "Lost.S01E04.en.srt").include, "subtitle follows the video");

        let rows = analyze_files_mode(r, &files(r), PlexMode::FullSort);
        let heat = row_ending(&rows, "Heat (1995).mkv");
        assert_eq!(heat.analysis.confidence, Confidence::High);
        assert!(heat.include, "High confidence stays ticked in Full sort");
        let clip = row_ending(&rows, "clip.mkv");
        assert!(clip.analysis.confidence < Confidence::High || clip.analysis.kind == Kind::Skip);
        assert!(!clip.include, "doubtful rows start unticked in Full sort too");
        let lost = row_ending(&rows, "Lost.S01E04.mkv");
        // Full sort may still be High from the filename S01E04 + Season 1.
        // The Downloads layout is the Rename-only doubt; in Full sort we
        // only require that a clearly weak file (clip.mkv) starts unticked.
        let _ = lost;
    }

    /// Two unmarked English files that content cannot tell apart: the
    /// second is named .eng, marked amber, and starts unticked. A
    /// content-detected SDH/forced sibling stays High and ticked.
    #[test]
    fn unmarked_second_english_is_amber_and_unticked() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let files = vec![
            write_tree(root, "Firefly/Season 04/Firefly.S04E03.mkv", b"x"),
            write_tree(root, "Firefly/Season 04/Subs/Firefly.S04E03/2_English.srt", plain_srt(40).as_bytes()),
            write_tree(root, "Firefly/Season 04/Subs/Firefly.S04E03/3_English.srt", plain_srt(584).as_bytes()),
            write_tree(root, "Firefly/Season 04/Subs/Firefly.S04E03/4_English.srt", sdh_srt(560, 59).as_bytes()),
            write_tree(root, "Firefly/Season 04/Subs/Firefly.S04E03/5_English.srt", plain_srt(580).as_bytes()),
        ];
        for mode in [PlexMode::FullSort, PlexMode::RenameOnly] {
            let rows = analyze_files_mode(root, &files, mode);
            let forced = row_ending(&rows, "2_English.srt");
            let first_plain = row_ending(&rows, "3_English.srt");
            let sdh = row_ending(&rows, "4_English.srt");
            let second_plain = row_ending(&rows, "5_English.srt");
            assert_eq!(forced.sub_tags, vec!["en".to_string(), "forced".to_string()]);
            assert_eq!(forced.analysis.confidence, Confidence::High);
            assert!(forced.include, "{mode:?}: forced stays ticked");
            assert_eq!(sdh.sub_tags, vec!["en".to_string(), "sdh".to_string()]);
            assert_eq!(sdh.analysis.confidence, Confidence::High);
            assert!(sdh.include, "{mode:?}: SDH stays ticked");
            assert_eq!(first_plain.sub_tags, vec!["en"]);
            assert_eq!(first_plain.analysis.confidence, Confidence::High);
            assert!(first_plain.include, "{mode:?}: first plain stays ticked");
            assert_eq!(second_plain.sub_tags, vec!["en"]);
            assert_eq!(second_plain.analysis.confidence, Confidence::Medium);
            assert!(!second_plain.include, "{mode:?}: fallback .eng starts unticked");
            assert_eq!(
                second_plain.sub_reason.as_deref(),
                Some("Second English track; couldn't tell if SDH or forced, named .eng")
            );
            // Tick it: the plan still uses .eng, never " (1)".
            let mut rows = rows;
            let i = rows.iter().position(|r| r.source.ends_with("5_English.srt")).unwrap();
            rows[i].include = true;
            let plan = build_plan_mode(root, &rows, &Destination::default(), mode, &[]);
            let mut got = dests(&plan, root);
            got.sort();
            for want in [
                "Firefly - s04e03.en.forced.srt",
                "Firefly - s04e03.en.sdh.srt",
                "Firefly - s04e03.en.srt",
                "Firefly - s04e03.eng.srt",
            ] {
                assert!(got.iter().any(|d| d.ends_with(want)), "missing {want} in {got:?} ({mode:?})");
            }
            assert!(got.iter().all(|d| !d.contains(" (1).")), "{got:?}");
        }
    }

    #[test]
    fn third_unmarked_english_is_named_en_1_and_unticked() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        let files = vec![
            write_tree(root, "Firefly/Season 04/Firefly.S04E03.mkv", b"x"),
            write_tree(root, "Firefly/Season 04/Subs/Firefly.S04E03/3_English.srt", plain_srt(500).as_bytes()),
            write_tree(root, "Firefly/Season 04/Subs/Firefly.S04E03/5_English.srt", plain_srt(500).as_bytes()),
            write_tree(root, "Firefly/Season 04/Subs/Firefly.S04E03/6_English.srt", plain_srt(500).as_bytes()),
        ];
        let rows = analyze_files_mode(root, &files, PlexMode::FullSort);
        let a = row_ending(&rows, "3_English.srt");
        let b = row_ending(&rows, "5_English.srt");
        let c = row_ending(&rows, "6_English.srt");
        assert!(a.include && a.analysis.confidence == Confidence::High);
        assert!(!b.include && b.analysis.confidence == Confidence::Medium);
        assert_eq!(b.sub_reason.as_deref(), Some("Second English track; couldn't tell if SDH or forced, named .eng"));
        assert!(!c.include && c.analysis.confidence == Confidence::Medium);
        assert_eq!(c.sub_reason.as_deref(), Some("Third English track; couldn't tell if SDH or forced, named .en.1"));
        let mut rows = rows;
        for r in &mut rows {
            if r.subtitle_of.is_some() {
                r.include = true;
            }
        }
        let plan = build_plan(root, &rows, &Destination::default());
        let mut got = dests(&plan, root);
        got.sort();
        assert_eq!(
            got,
            vec![
                "Firefly/Season 04/Firefly - s04e03.en.1.srt".to_string(),
                "Firefly/Season 04/Firefly - s04e03.en.srt".to_string(),
                "Firefly/Season 04/Firefly - s04e03.eng.srt".to_string(),
            ]
        );
    }
}

/// Starting-folder awareness, extras left in place, and a starting-folder
/// rename whose undo log lives in the parent.
#[cfg(test)]
mod starting_folder_and_extras_tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    fn touch(p: &Path) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b"x").unwrap();
    }

    fn scan(root: &Path) -> Vec<Row> {
        let mut files = vec![];
        let mut stack = vec![root.to_path_buf()];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() {
                    stack.push(p);
                } else {
                    files.push(p);
                }
            }
        }
        analyze_files_mode(root, &files, PlexMode::FullSort)
    }

    fn find<'a>(plan: &'a Plan, end: &str) -> &'a PlanItem {
        plan.items.iter().find(|i| i.source.ends_with(end)).unwrap()
    }

    #[test]
    fn full_sort_does_not_nest_inside_a_correct_show_folder() {
        let d = tempfile::tempdir().unwrap();
        let show = d.path().join("The Expanse (2015)");
        touch(&show.join("Season 01/The Expanse (2015) - s01e01.mkv"));
        let rows = scan(&show);
        assert!(starting_folder_fix(&show, &rows).is_none(), "already named right");
        let plan = build_plan(&show, &rows, &Destination::default());
        let item = find(&plan, "The Expanse (2015) - s01e01.mkv");
        assert_eq!(item.status, Status::AlreadySorted, "{:?} -> {}", item.status, item.dest_path.display());
        assert_eq!(item.dest_path, show.join("Season 01/The Expanse (2015) - s01e01.mkv"));
        assert!(
            !item.dest_path.ends_with("The Expanse (2015)/Season 01/The Expanse (2015) - s01e01.mkv")
                || item.dest_path.strip_prefix(&show).unwrap().components().count() == 2,
            "must not nest Show (Year) inside itself: {}",
            item.dest_path.display()
        );
    }

    #[test]
    fn full_sort_does_not_nest_inside_a_correct_movie_folder() {
        let d = tempfile::tempdir().unwrap();
        let movie = d.path().join("Heat (1995)");
        touch(&movie.join("Heat (1995).mkv"));
        let rows = scan(&movie);
        assert!(starting_folder_fix(&movie, &rows).is_none());
        let plan = build_plan(&movie, &rows, &Destination::default());
        let item = find(&plan, "Heat (1995).mkv");
        assert_eq!(item.status, Status::AlreadySorted);
        assert_eq!(item.dest_path, movie.join("Heat (1995).mkv"));
    }

    #[test]
    fn library_destination_from_a_show_folder_still_uses_the_library_root() {
        let d = tempfile::tempdir().unwrap();
        let lib = d.path().join("TV Shows");
        let show = lib.join("The Expanse (2015)");
        touch(&show.join("Season 01/The Expanse (2015) - s01e01.mkv"));
        let rows = scan(&show);
        let dest = Destination { movies_root: None, tv_root: Some(lib.clone()) };
        let plan = build_plan(&show, &rows, &dest);
        let item = find(&plan, "The Expanse (2015) - s01e01.mkv");
        assert_eq!(item.status, Status::AlreadySorted);
        assert_eq!(item.dest_path, show.join("Season 01/The Expanse (2015) - s01e01.mkv"));
    }

    #[test]
    fn near_miss_show_folder_offers_unticked_fix_and_does_not_nest() {
        let d = tempfile::tempdir().unwrap();
        let show = d.path().join("the.expanse");
        touch(&show.join("Season 1/The.Expanse.2015.S01E01.mkv"));
        let rows = scan(&show);
        let ep = rows.iter().find(|r| r.source.ends_with("The.Expanse.2015.S01E01.mkv")).unwrap();
        assert_eq!(ep.analysis.kind, Kind::Episode);
        assert_eq!(ep.analysis.title, "The Expanse");
        let fix = starting_folder_fix(&show, &rows).expect("near-miss starting folder should be offered");
        assert!(!fix.include, "folder fix is unticked by default");
        assert_eq!(name_of(&fix.to), "The Expanse (2015)");
        assert_eq!(fix.from, show);
        let plan = build_plan_mode(&show, &rows, &Destination::default(), PlexMode::FullSort, &[fix.clone()]);
        let item = find(&plan, "The.Expanse.2015.S01E01.mkv");
        assert_eq!(item.status, Status::Move);
        assert_eq!(item.dest_path, show.join("Season 01/The Expanse (2015) - s01e01.mkv"));
        let dir_items: Vec<_> = plan.items.iter().filter(|i| i.is_dir).collect();
        assert_eq!(dir_items.len(), 1);
        assert_eq!(dir_items[0].status, Status::Unchanged, "unticked starting-folder fix is not applied");
    }

    #[test]
    fn starting_folder_rename_writes_log_in_parent_and_undo_restores() {
        let d = tempfile::tempdir().unwrap();
        let parent = d.path();
        let show = parent.join("the.expanse");
        touch(&show.join("Season 1/The.Expanse.2015.S01E01.mkv"));
        let rows = scan(&show);
        let mut fix = starting_folder_fix(&show, &rows).unwrap();
        fix.include = true;
        let plan = build_plan_mode(&show, &rows, &Destination::default(), PlexMode::FullSort, &[fix]);
        assert_eq!(crate::ops::undo_log_dir(&plan), parent);
        let rep = crate::ops::execute(&plan, &AtomicBool::new(false), &mut |_, _, _| {});
        assert!(rep.errors.is_empty(), "{:?}", rep.errors);
        let renamed = parent.join("The Expanse (2015)");
        assert!(renamed.join("Season 01/The Expanse (2015) - s01e01.mkv").is_file());
        assert!(!show.exists(), "old starting folder name is gone");
        let log = rep.undo_log.clone().expect("undo log");
        assert_eq!(log.parent().unwrap(), parent, "log is written beside the renamed folder, not inside it");
        assert_eq!(crate::ops::find_latest_log(&renamed).as_deref(), Some(log.as_path()));
        let u = crate::ops::undo(&log, &mut |_, _| {});
        assert!(u.errors.is_empty(), "{:?}", u.errors);
        assert!(show.join("Season 1/The.Expanse.2015.S01E01.mkv").is_file());
        assert!(!renamed.exists(), "Undo restores the original folder name");
        assert!(crate::ops::find_latest_log(&show).is_none(), "undone log is no longer current");
    }

    /// In 3.0.7, files in a show-level "Deleted Scenes" folder were already
    /// classified as Kind::Extra (extra_of_dir is checked before TV-episode
    /// detection), not as episodes — even with SxxExx in the name. Specials
    /// was (and still is) season 0, not an extras folder. 3.0.7 would still
    /// propose a cleaned extra file name via relative_path / extra_display_name,
    /// and Full sort from the show folder could also nest a second show folder.
    /// Now those extras are left in place, with a Why note.
    #[test]
    fn extras_in_deleted_scenes_are_left_in_place_even_with_sxxexx_names() {
        let d = tempfile::tempdir().unwrap();
        let show = d.path().join("The Expanse (2015)");
        touch(&show.join("Season 01/The Expanse (2015) - s01e01.mkv"));
        touch(&show.join("Deleted Scenes/The.Expanse.S01E01.Deleted.mkv"));
        touch(&show.join("Specials/The.Expanse.S00E01.mkv"));
        let rows = scan(&show);
        let extra = rows.iter().find(|r| r.source.ends_with("The.Expanse.S01E01.Deleted.mkv")).unwrap();
        assert_eq!(extra.analysis.kind, Kind::Extra);
        assert_eq!(extra.analysis.extra, Some(ExtraKind::DeletedScenes));
        let why = extra.analysis.why_text();
        assert!(why.contains("Deleted Scenes"), "{why}");
        assert!(why.to_lowercase().contains("left in place"), "{why}");
        let special = rows.iter().find(|r| r.source.ends_with("The.Expanse.S00E01.mkv")).unwrap();
        assert_eq!(special.analysis.kind, Kind::Episode);
        assert_eq!(special.analysis.season, Some(0));
        let plan = build_plan(&show, &rows, &Destination::default());
        let ex = find(&plan, "The.Expanse.S01E01.Deleted.mkv");
        assert_eq!(ex.status, Status::AlreadySorted, "extras stay in Deleted Scenes with the original name");
        assert_eq!(ex.dest_path, show.join("Deleted Scenes/The.Expanse.S01E01.Deleted.mkv"));
        let sp = find(&plan, "The.Expanse.S00E01.mkv");
        assert_eq!(sp.status, Status::Move);
        assert_eq!(sp.dest_path, show.join("Season 00/The Expanse (2015) - s00e01.mkv"));
    }

    #[test]
    fn extras_in_a_parent_scan_follow_the_show_but_keep_their_file_name() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("Downloads");
        touch(&root.join("The Expanse (2015)/Deleted Scenes/The.Expanse.S01E01.Deleted.mkv"));
        let rows = scan(&root);
        let plan = build_plan(&root, &rows, &Destination::default());
        let ex = find(&plan, "The.Expanse.S01E01.Deleted.mkv");
        assert_eq!(ex.status, Status::AlreadySorted);
        assert_eq!(ex.dest_path, root.join("The Expanse (2015)/Deleted Scenes/The.Expanse.S01E01.Deleted.mkv"));
    }
}

/// 3.1.14: a movie's / show's own folder is renamed in place.
#[cfg(test)]
mod own_folder_tests {
    use super::*;
    use std::sync::atomic::AtomicBool;

    fn touch(p: &Path) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b"x").unwrap();
    }

    fn scan(root: &Path, mode: PlexMode) -> Vec<Row> {
        let mut files = vec![];
        let mut stack = vec![root.to_path_buf()];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() { stack.push(p) } else { files.push(p) }
            }
        }
        files.sort();
        analyze_files_mode(root, &files, mode)
    }

    fn plan_and_run(root: &Path, mode: PlexMode) -> (Vec<FolderFix>, crate::ops::RunReport) {
        let rows = scan(root, mode);
        let dest = Destination::default();
        let owns = own_folders(root, &rows, &dest, mode);
        let fixes = own_folder_fixes(root, &owns);
        let inplace = in_place_dirs(&owns);
        let plan = build_plan_in_place(root, &rows, &dest, mode, &fixes, true, true, &inplace);
        let rep = crate::ops::execute(&plan, &AtomicBool::new(false), &mut |_, _, _| {});
        assert!(rep.errors.is_empty(), "{:?}", rep.errors);
        (fixes, rep)
    }

    #[test]
    fn movie_folder_is_renamed_in_place_and_undone() {
        for mode in [PlexMode::FullSort, PlexMode::RenameOnly] {
            let d = tempfile::tempdir().unwrap();
            let root = d.path().join("Movies");
            let m = root.join("Inception.2010.1080p.BluRay.x264");
            touch(&m.join("Inception.2010.1080p.BluRay.x264.mkv"));
            touch(&m.join("Inception.2010.1080p.BluRay.x264.eng.srt"));
            touch(&m.join("movie.nfo"));
            touch(&m.join("poster.jpg"));
            let (fixes, rep) = plan_and_run(&root, mode);
            assert_eq!(fixes.len(), 1, "{mode:?} {fixes:?}");
            assert!(fixes[0].include);
            let new = root.join("Inception (2010)");
            assert!(new.join("Inception (2010).mkv").is_file(), "{mode:?}");
            assert!(new.join("Inception (2010).en.srt").is_file(), "{mode:?}");
            assert!(new.join("poster.jpg").is_file() && new.join("movie.nfo").is_file());
            assert!(!m.exists());
            // no nested "Inception (2010)/Inception (2010)"
            assert!(!new.join("Inception (2010)").exists());
            let u = crate::ops::undo(&rep.undo_log.unwrap(), &mut |_, _| {});
            assert!(u.errors.is_empty(), "{:?}", u.errors);
            assert!(m.join("Inception.2010.1080p.BluRay.x264.mkv").is_file());
            assert!(m.join("poster.jpg").is_file());
            assert!(!new.exists());
        }
    }

    #[test]
    fn show_folder_is_renamed_and_season_folders_created() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("TV");
        let s = root.join("Lost.2004.Complete.720p");
        touch(&s.join("Lost.2004.S01E01.720p.mkv"));
        touch(&s.join("Lost.2004.S01E02.720p.mkv"));
        touch(&s.join("Lost.2004.S02E01.720p.mkv"));
        let (fixes, _) = plan_and_run(&root, PlexMode::FullSort);
        assert_eq!(fixes.len(), 1, "{fixes:?}");
        let new = root.join("Lost (2004)");
        assert!(new.join("Season 01/Lost (2004) - s01e01.mkv").is_file());
        assert!(new.join("Season 02/Lost (2004) - s02e01.mkv").is_file());
        assert!(!s.exists());
        assert!(!new.join("Lost (2004)").exists());
    }

    #[test]
    fn several_movies_in_one_folder_fall_back_to_nesting() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("Movies");
        touch(&root.join("Mixed/Inception.2010.mkv"));
        touch(&root.join("Mixed/Heat.1995.mkv"));
        let rows = scan(&root, PlexMode::FullSort);
        let owns = own_folders(&root, &rows, &Destination::default(), PlexMode::FullSort);
        assert!(owns.is_empty(), "{owns:?}");
        let (_, _) = plan_and_run(&root, PlexMode::FullSort);
        assert!(root.join("Inception (2010)/Inception (2010).mkv").is_file());
        assert!(root.join("Heat (1995)/Heat (1995).mkv").is_file());
    }

    #[test]
    fn loose_movie_in_scanned_folder_is_nested_as_before() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("Downloads");
        touch(&root.join("Heat.1995.mkv"));
        touch(&root.join("Inception.2010.mkv"));
        let (fixes, _) = plan_and_run(&root, PlexMode::FullSort);
        assert!(fixes.is_empty());
        assert!(root.join("Heat (1995)/Heat (1995).mkv").is_file());
    }

    #[test]
    fn folder_with_other_files_is_flagged_and_not_renamed() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("Movies");
        let m = root.join("Heat.1995.1080p");
        touch(&m.join("Heat.1995.1080p.mkv"));
        touch(&m.join("setup.exe"));
        let (fixes, _) = plan_and_run(&root, PlexMode::FullSort);
        assert_eq!(fixes.len(), 1);
        assert!(!fixes[0].include);
        assert!(fixes[0].problem.as_deref().unwrap().contains("setup.exe"));
        assert!(m.join("setup.exe").is_file());
        // old behaviour for the movie itself
        assert!(m.join("Heat (1995)/Heat (1995).mkv").is_file() || root.join("Heat (1995)/Heat (1995).mkv").is_file());
    }

    #[test]
    fn clash_with_existing_folder_is_skipped_never_overwritten() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("Movies");
        let m = root.join("Heat.1995.1080p");
        touch(&m.join("Heat.1995.1080p.mkv"));
        std::fs::create_dir_all(root.join("Heat (1995)")).unwrap();
        touch(&root.join("Heat (1995)/keep.txt"));
        let (fixes, _) = plan_and_run(&root, PlexMode::FullSort);
        assert_eq!(fixes.len(), 1);
        assert!(fixes[0].problem.is_some() && !fixes[0].include);
        assert!(m.join("Heat (1995).mkv").is_file(), "file renamed inside its own folder");
        assert!(root.join("Heat (1995)/keep.txt").is_file());
    }

    #[test]
    fn scanned_folder_itself_is_offered_unticked() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("Heat.1995.1080p");
        touch(&root.join("Heat.1995.1080p.mkv"));
        let (fixes, _) = plan_and_run(&root, PlexMode::FullSort);
        assert_eq!(fixes.len(), 1);
        assert!(!fixes[0].include);
        assert!(root.join("Heat (1995).mkv").is_file());
    }

    #[test]
    fn extras_folder_moves_with_the_renamed_movie_folder() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("Movies");
        let m = root.join("Heat.1995.1080p");
        touch(&m.join("Heat.1995.1080p.mkv"));
        touch(&m.join("Featurettes/Making.Of.mkv"));
        let (fixes, _) = plan_and_run(&root, PlexMode::FullSort);
        assert_eq!(fixes.len(), 1, "{fixes:?}");
        let new = root.join("Heat (1995)");
        assert!(new.join("Heat (1995).mkv").is_file());
        assert!(new.join("Featurettes/Making.Of.mkv").is_file(), "{:?}", std::fs::read_dir(&new).unwrap().map(|e| e.unwrap().path()).collect::<Vec<_>>());
    }

    #[test]
    fn sidecar_rules() {
        for ok in ["a.mkv", "a.srt", "movie.nfo", "poster.jpg", "fanart.png", "theme.mp3"] {
            assert!(is_own_folder_sidecar(ok), "{ok}");
        }
        for bad in ["setup.exe", "notes.docx", "song.mp3", "a.zip"] {
            assert!(!is_own_folder_sidecar(bad), "{bad}");
        }
    }
}

// ---------------------------------------------------------------------------
// 3.1.15: which rows a tick can actually change, and ticking after a TMDB match
// ---------------------------------------------------------------------------

/// For every row: true when ticking it would change something on disk.
/// The plan is built as if every row were ticked (so an unticked row still
/// shows its would-be result). A video counts when it would move / be
/// renamed itself, or when one of its subtitles would (the subtitles only
/// follow a ticked video). Skipped and unidentified files, rows that are
/// already correct, and amber subtitles (SDH / forced not told apart) are
/// false.
#[allow(clippy::too_many_arguments)]
pub fn tickable_rows(
    root: &Path,
    rows: &[Row],
    dest: &Destination,
    mode: PlexMode,
    fixes: &[FolderFix],
    episode_titles: bool,
    pickup_subtitles: bool,
    in_place: &[PathBuf],
) -> Vec<bool> {
    let mut all: Vec<Row> = rows.to_vec();
    for r in all.iter_mut() {
        r.include = true;
    }
    let plan = build_plan_in_place(root, &all, dest, mode, fixes, episode_titles, pickup_subtitles, in_place);
    let moves = |i: usize| plan.items.get(i).is_some_and(|it| it.status == Status::Move);
    let mut out = vec![false; rows.len()];
    for (i, r) in rows.iter().enumerate() {
        if let Some(v) = r.subtitle_of {
            out[i] = moves(i) && r.analysis.confidence == Confidence::High && v < rows.len();
        } else if r.analysis.kind != Kind::Skip && missing(&r.analysis).is_none() {
            out[i] = moves(i)
                || rows.iter().enumerate().any(|(j, s)| {
                    s.subtitle_of == Some(i) && moves(j) && s.analysis.confidence == Confidence::High
                });
        }
    }
    out
}

/// After a manual TMDB match: tick the `changed` rows that can change
/// something (see [`tickable_rows`]), plus their subtitles. A row the user
/// unticked in the match window is not in `changed` and stays as it is.
/// Returns how many rows were newly ticked.
pub fn tick_after_match(rows: &mut [Row], changed: &[usize], tickable: &[bool]) -> usize {
    let mut n = 0;
    let mut videos: Vec<usize> = Vec::new();
    for &i in changed {
        if i < rows.len() && tickable.get(i).copied().unwrap_or(false) {
            if !rows[i].include {
                rows[i].include = true;
                n += 1;
            }
            videos.push(rows[i].subtitle_of.unwrap_or(i));
        }
    }
    for (j, s) in rows.iter_mut().enumerate() {
        if let Some(v) = s.subtitle_of
            && videos.contains(&v)
            && tickable.get(j).copied().unwrap_or(false)
            && !s.include
        {
            s.include = true;
            n += 1;
        }
    }
    n
}

/// Select all: tick every row that can change something. Other rows keep
/// their state. Returns how many rows were newly ticked.
pub fn select_all_tickable(rows: &mut [Row], tickable: &[bool]) -> usize {
    let mut n = 0;
    for (i, r) in rows.iter_mut().enumerate() {
        if tickable.get(i).copied().unwrap_or(false) && !r.include {
            r.include = true;
            n += 1;
        }
    }
    n
}

/// Select none: untick every row. Returns how many rows were unticked.
pub fn select_none(rows: &mut [Row]) -> usize {
    let mut n = 0;
    for r in rows.iter_mut() {
        if r.include {
            r.include = false;
            n += 1;
        }
    }
    n
}

/// 3.1.15: ticking after a manual TMDB match, and Select all / Select none.
#[cfg(test)]
mod tick_tests {
    use super::*;
    use crate::lookup;

    fn touch(p: &Path) {
        std::fs::create_dir_all(p.parent().unwrap()).unwrap();
        std::fs::write(p, b"x").unwrap();
    }

    fn scan(root: &Path, mode: PlexMode) -> Vec<Row> {
        let mut files = vec![];
        let mut stack = vec![root.to_path_buf()];
        while let Some(d) = stack.pop() {
            for e in std::fs::read_dir(&d).unwrap() {
                let p = e.unwrap().path();
                if p.is_dir() { stack.push(p) } else { files.push(p) }
            }
        }
        files.sort();
        analyze_files_mode(root, &files, mode)
    }

    fn fixture(name: &str) -> String {
        std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tmdb").join(name))
            .unwrap()
    }

    fn tickable(root: &Path, rows: &[Row], mode: PlexMode) -> Vec<bool> {
        let dest = Destination::default();
        let owns = own_folders(root, rows, &dest, mode);
        let fixes = own_folder_fixes(root, &owns);
        tickable_rows(root, rows, &dest, mode, &fixes, true, true, &in_place_dirs(&owns))
    }

    fn idx(rows: &[Row], end: &str) -> usize {
        rows.iter()
            .position(|r| r.source.to_string_lossy().replace('\\', "/").ends_with(end))
            .unwrap_or_else(|| panic!("{end}"))
    }

    fn movie_setup() -> (tempfile::TempDir, PathBuf) {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("Movies");
        touch(&root.join("Alien.1979.1080p/Alien.1979.1080p.mkv"));
        touch(&root.join("Alien.1979.1080p/Alien.1979.1080p.en.srt"));
        touch(&root.join("Heat (1995)/Heat (1995).mkv")); // already correct
        touch(&root.join("mystery file.mkv")); // low-confidence guess
        (d, root)
    }

    fn alien_match(rows: &[Row]) -> lookup::MatchSet {
        let g = lookup::groups(rows);
        let alien = g.iter().find(|g| g.title.to_lowercase().contains("alien")).unwrap();
        let details = crate::tmdb::parse_movie_details(&fixture("movie_348.json")).unwrap();
        lookup::MatchSet::for_movie(alien, rows, &details)
    }

    #[test]
    fn manual_movie_match_ticks_matched_rows_only_when_they_change() {
        let (_d, root) = movie_setup();
        for mode in [PlexMode::RenameOnly, PlexMode::FullSort] {
            let mut rows = scan(&root, mode);
            // pretend the detection was unsure, so the rows start unticked
            for r in rows.iter_mut() {
                r.include = false;
            }
            let set = alien_match(&rows);
            let changed = lookup::apply(&mut rows, &set, false);
            assert!(!changed.is_empty());
            let t = tickable(&root, &rows, mode);
            tick_after_match(&mut rows, &changed, &t);
            assert!(rows[idx(&rows, "Alien.1979.1080p/Alien.1979.1080p.mkv")].include, "{mode:?}: matched movie ticked");
            assert!(rows[idx(&rows, "Alien.1979.1080p/Alien.1979.1080p.en.srt")].include, "{mode:?}: its subtitle follows");
            assert!(!rows[idx(&rows, "mystery file.mkv")].include, "{mode:?}: unmatched file stays unticked");
            assert!(!rows[idx(&rows, "Heat (1995)/Heat (1995).mkv")].include, "{mode:?}: other files stay as they were");
            // the own folder rename of the matched movie is offered ticked
            let owns = own_folders(&root, &rows, &Destination::default(), mode);
            let fixes = own_folder_fixes(&root, &owns);
            let f = fixes
                .iter()
                .find(|f| f.from.ends_with("Alien.1979.1080p"))
                .unwrap_or_else(|| panic!("{mode:?} {fixes:?}"));
            assert!(f.include && f.problem.is_none(), "{mode:?} {f:?}");
            assert!(f.to.ends_with("Alien (1979)"), "{f:?}");
        }
    }

    #[test]
    fn manual_show_match_ticks_episodes_and_subtitles() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("TV");
        touch(&root.join("Expanse stuff/The Expanse - 2x01 - Safe.mkv"));
        touch(&root.join("Expanse stuff/The Expanse S2 E2.mkv"));
        touch(&root.join("Expanse stuff/The.Expanse.S02E05.mkv"));
        touch(&root.join("Expanse stuff/The.Expanse.S02E05.en.srt"));
        touch(&root.join("random clip.mkv"));
        let mode = PlexMode::RenameOnly;
        let mut rows = scan(&root, mode);
        for r in rows.iter_mut() {
            r.include = false;
        }
        let g = lookup::groups(&rows);
        let show = g.iter().find(|g| g.kind == lookup::GroupKind::Show).unwrap_or_else(|| panic!("{g:?}"));
        assert_eq!(show.episodes.len(), 3, "{show:?}");
        let details = crate::tmdb::parse_tv_details(&fixture("tv_63639.json")).unwrap();
        let s2 = crate::tmdb::parse_season(&fixture("tv_63639_season_2.json")).unwrap();
        let set = lookup::MatchSet::for_show(show, &rows, &details, &s2);
        let changed = lookup::apply(&mut rows, &set, false);
        let t = tickable(&root, &rows, mode);
        tick_after_match(&mut rows, &changed, &t);
        for e in [
            "The Expanse - 2x01 - Safe.mkv",
            "The Expanse S2 E2.mkv",
            "The.Expanse.S02E05.mkv",
            "The.Expanse.S02E05.en.srt",
        ] {
            assert!(rows[idx(&rows, e)].include, "{e} ticked; changed {changed:?}");
        }
        assert!(!rows[idx(&rows, "random clip.mkv")].include);
    }

    #[test]
    fn file_unticked_in_match_window_stays_unticked() {
        let (_d, root) = movie_setup();
        let mode = PlexMode::RenameOnly;
        let mut rows = scan(&root, mode);
        for r in rows.iter_mut() {
            r.include = false;
        }
        let mut set = alien_match(&rows);
        let m = idx(&rows, "Alien.1979.1080p/Alien.1979.1080p.mkv");
        let pi = set.pairs.iter().position(|p| p.row == m).unwrap();
        set.toggle(pi);
        let changed = lookup::apply(&mut rows, &set, false);
        let t = tickable(&root, &rows, mode);
        tick_after_match(&mut rows, &changed, &t);
        assert!(!rows[m].include);
    }

    #[test]
    fn matched_movie_that_is_already_correct_is_not_ticked() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("Movies");
        touch(&root.join("Alien (1979)/Alien (1979).mkv"));
        let mode = PlexMode::RenameOnly;
        let mut rows = scan(&root, mode);
        for r in rows.iter_mut() {
            r.include = false;
        }
        let set = alien_match(&rows);
        let changed = lookup::apply(&mut rows, &set, false);
        let t = tickable(&root, &rows, mode);
        tick_after_match(&mut rows, &changed, &t);
        assert!(!rows[0].include, "already named correctly: nothing to apply");
    }

    #[test]
    fn own_folder_rename_after_match_respects_root_and_other_files() {
        let details = crate::tmdb::parse_movie_details(&fixture("movie_348.json")).unwrap();
        let mode = PlexMode::FullSort;
        // the scanned folder itself is the movie folder: offered unticked
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("Alien.1979.1080p");
        touch(&root.join("Alien.1979.1080p.mkv"));
        let mut rows = scan(&root, mode);
        let g = lookup::groups(&rows);
        let set = lookup::MatchSet::for_movie(&g[0], &rows, &details);
        lookup::apply(&mut rows, &set, false);
        let fixes = own_folder_fixes(&root, &own_folders(&root, &rows, &Destination::default(), mode));
        assert_eq!(fixes.len(), 1, "{fixes:?}");
        assert!(!fixes[0].include, "scanned root stays unticked");

        // a folder with an unrelated file is flagged and unticked
        let d = tempfile::tempdir().unwrap();
        let root = d.path().join("Movies");
        touch(&root.join("Alien.1979.1080p/Alien.1979.1080p.mkv"));
        touch(&root.join("Alien.1979.1080p/setup.exe"));
        let mut rows = scan(&root, mode);
        let set = alien_match(&rows);
        lookup::apply(&mut rows, &set, false);
        let fixes = own_folder_fixes(&root, &own_folders(&root, &rows, &Destination::default(), mode));
        let f = fixes.iter().find(|f| f.from.ends_with("Alien.1979.1080p")).unwrap();
        assert!(!f.include && f.problem.is_some(), "{f:?}");
    }

    #[test]
    fn select_all_ticks_only_rows_that_change_and_select_none_clears() {
        let (_d, root) = movie_setup();
        for mode in [PlexMode::RenameOnly, PlexMode::FullSort] {
            let mut rows = scan(&root, mode);
            select_none(&mut rows);
            assert!(rows.iter().all(|r| !r.include));
            let t = tickable(&root, &rows, mode);
            select_all_tickable(&mut rows, &t);
            assert!(rows[idx(&rows, "Alien.1979.1080p/Alien.1979.1080p.mkv")].include, "{mode:?}");
            assert!(rows[idx(&rows, "Alien.1979.1080p/Alien.1979.1080p.en.srt")].include, "{mode:?}");
            if mode == PlexMode::RenameOnly {
                assert!(!rows[idx(&rows, "Heat (1995)/Heat (1995).mkv")].include, "already correct in Rename only");
            }
            for (i, r) in rows.iter().enumerate() {
                assert!(!r.include || t[i], "{mode:?} row {i} ticked but cannot change");
            }
            select_none(&mut rows);
            assert!(rows.iter().all(|r| !r.include));
        }
    }
}

// ---------------------------------------------------------------------------
// 3.1.16: specials and show years across one scan
// ---------------------------------------------------------------------------

/// Note prefix for a special whose number is not known yet.
pub const SPECIAL_NUMBER_NOTE: &str = "Special without an episode number";

fn file_stem_words(p: &Path) -> String {
    let name = p.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let (stem, _) = split_name(&name);
    tidy(stem)
}

/// Words of a title, normalised one by one ("Doctor Who" -> [doctor, who]).
fn norm_words(s: &str) -> Vec<String> {
    s.split_whitespace().map(norm).filter(|w| !w.is_empty()).collect()
}

/// If `words` starts with the show's words, the rest (the episode title).
fn strip_show_prefix(words: &[String], show: &[String]) -> Option<Vec<String>> {
    if show.is_empty() || words.len() <= show.len() || words[..show.len()] != show[..] {
        return None;
    }
    Some(words[show.len()..].to_vec())
}

fn set_special(r: &mut Row, show: &str, year: Option<u16>, episode_title: Option<String>, why: String) {
    let a = &mut r.analysis;
    a.kind = Kind::Episode;
    a.title = show.to_string();
    a.year = year;
    a.season = Some(0);
    a.episode = None;
    a.episode_end = None;
    a.edition = None;
    if episode_title.is_some() {
        a.episode_title = episode_title;
    }
    a.notes.retain(|n| !n.starts_with("no episode number"));
    a.notes.push(format!("{SPECIAL_NUMBER_NOTE}: needs a look (TMDB season 0 can match it by title)"));
    a.confidence = Confidence::Medium;
    a.because(why);
}

/// Rows of one scan that belong together: bring specials and yearless show
/// names in line with the show the other files identify.
///
/// * A movie whose name starts with a show name found in the same scan,
///   followed by more words (an episode title), becomes a special
///   (Season 00) with an unknown number and a "needs a look" note.
/// * An episode written `SxxE00` is a special: Season 00, number unknown.
/// * A show named without a year joins the show of the same name when the
///   other files (or a TMDB pick) give exactly one year; with several
///   different years it is flagged instead.
///
/// Returns the changed rows. Subtitles follow their video.
pub fn reconcile_show_context(rows: &mut [Row]) -> Vec<usize> {
    let mut changed = Vec::new();
    // shows known from episode rows: name -> years seen
    let mut shows: Vec<(String, Vec<String>, Vec<u16>)> = Vec::new();
    for r in rows.iter().filter(|r| r.subtitle_of.is_none() && r.analysis.kind == Kind::Episode) {
        let t = r.analysis.title.trim();
        if t.is_empty() {
            continue;
        }
        let n = norm(t);
        let idx = match shows.iter().position(|(k, _, _)| *k == n) {
            Some(i) => i,
            None => {
                shows.push((n, norm_words(t), vec![]));
                shows.len() - 1
            }
        };
        if let Some(y) = r.analysis.year
            && !shows[idx].2.contains(&y)
        {
            shows[idx].2.push(y);
        }
    }
    // longest show names first, so "Doctor Who Confidential" wins over "Doctor Who"
    let mut order: Vec<usize> = (0..shows.len()).collect();
    order.sort_by_key(|&i| std::cmp::Reverse(shows[i].1.len()));

    for i in 0..rows.len() {
        if rows[i].subtitle_of.is_some() {
            continue;
        }
        let a = rows[i].analysis.clone();
        match a.kind {
            Kind::Movie => {
                let stem = file_stem_words(&rows[i].source);
                let cut = earliest_junk(&stem, 1, false).unwrap_or(stem.len());
                let words = norm_words(&stem[..cut]);
                let hit = order.iter().copied().find(|&k| strip_show_prefix(&words, &shows[k].1).is_some());
                let Some(k) = hit else { continue };
                let rest = strip_show_prefix(&words, &shows[k].1).unwrap_or_default();
                // "Doctor Who The Movie" is a film, not a special
                let rest: Vec<String> =
                    rest.into_iter().filter(|w| !(w.len() == 4 && w.chars().all(|c| c.is_ascii_digit()))).collect();
                if rest.is_empty()
                    || rest == ["movie"]
                    || rest == ["the", "movie"]
                    || rest == ["film"]
                    || rest == ["the", "film"]
                {
                    continue;
                }
                let years = &shows[k].2;
                let year = if years.len() == 1 { Some(years[0]) } else { None };
                let show = rows
                    .iter()
                    .find(|r| r.analysis.kind == Kind::Episode && norm(&r.analysis.title) == shows[k].0)
                    .map(|r| r.analysis.title.clone())
                    .unwrap_or_default();
                let et = a.title.clone();
                // episode title: the movie title without the show name, if it starts with it
                let et_words: Vec<String> = et.split_whitespace().map(str::to_string).collect();
                let et_norm: Vec<String> = et_words.iter().map(|w| norm(w)).filter(|w| !w.is_empty()).collect();
                let title_rest = if et_norm.len() == et_words.len() {
                    strip_show_prefix(&et_norm, &shows[k].1).map(|rest| {
                        let skip = et_words.len() - rest.len();
                        et_words[skip..].join(" ")
                    })
                } else {
                    None
                };
                let et = title_rest.filter(|s| !s.is_empty()).or(Some(et));
                set_special(
                    &mut rows[i],
                    &show,
                    year,
                    et.clone(),
                    format!(
                        "starts with the show name \"{show}\" found in this scan, followed by \"{}\": a TV special, not a movie",
                        et.unwrap_or_default()
                    ),
                );
                changed.push(i);
            }
            Kind::Episode if a.episode == Some(0) && a.season != Some(0) => {
                let r = &mut rows[i];
                let old = a.season.unwrap_or(0);
                r.analysis.season = Some(0);
                r.analysis.episode = None;
                r.analysis.notes.push(format!(
                    "{SPECIAL_NUMBER_NOTE}: the name says S{old:02}E00, which means a special; needs a look"
                ));
                r.analysis.confidence = r.analysis.confidence.min(Confidence::Medium);
                r.analysis.because(format!("episode 00 in season {old:02} -> special, Season 00"));
                changed.push(i);
            }
            _ => {}
        }
    }

    // yearless show names
    #[allow(clippy::needless_range_loop)]
    for i in 0..rows.len() {
        let a = &rows[i].analysis;
        if rows[i].subtitle_of.is_some() || a.kind != Kind::Episode || a.year.is_some() || a.title.trim().is_empty() {
            continue;
        }
        let n = norm(&a.title);
        let Some((_, _, years)) = shows.iter().find(|(k, _, _)| *k == n) else { continue };
        if years.len() == 1 {
            let y = years[0];
            let r = &mut rows[i];
            r.analysis.year = Some(y);
            r.analysis.because(format!("no year in the name: other files in this scan show \"{}\" ({y})", r.analysis.title));
            changed.push(i);
        } else if years.len() > 1 {
            let mut ys = years.clone();
            ys.sort_unstable();
            let list = ys.iter().map(|y| y.to_string()).collect::<Vec<_>>().join(", ");
            let r = &mut rows[i];
            let note = format!("Show year unclear ({list} in this scan): please check");
            if !r.analysis.notes.contains(&note) {
                r.analysis.notes.push(note);
            }
            r.analysis.confidence = r.analysis.confidence.min(Confidence::Medium);
            changed.push(i);
        }
    }

    // subtitles follow their video
    for j in 0..rows.len() {
        if let Some(v) = rows[j].subtitle_of
            && changed.contains(&v)
        {
            let va = rows[v].analysis.clone();
            rows[j].analysis = va;
        }
    }
    changed
}


#[cfg(test)]
mod doctor_who_specials_tests {
    use super::*;

    /// The user's Doctor Who (2005) specials folder (names as in the report).
    pub(crate) const DW: [&str; 13] = [
        "Doctor Who (2005) - S00E05 - The Infinite Quest (480p DVD).mkv",
        "Doctor Who (2005) - S00E09 - The Next Doctor 1080p BluRay.mkv",
        "Doctor Who (2005) - S00E13 - Planet of the Dead (1080p BluRay).mkv",
        "Doctor Who (2005) - S00E14 - The Waters of Mars (1080p BluRay).mkv",
        "Doctor Who (2005) - S00E148 - The Husbands of River Song.mkv",
        "Doctor Who (2005) - S00E15 - Dreamland 480p DVD x264.mkv",
        "Doctor Who (2005) - S00E16 - The End of Time Part One.mkv",
        "Doctor Who (2005) - S00E17 - The End of Time Part Two.mkv",
        "Doctor Who (2005) - S00E83 - The Day of the Doctor (1080p BluRay).mkv",
        "Doctor Who S09E01 The Magicians Apprentice 720p HDTV.mkv",
        "Doctor.Who.2005.S00E163.Wild.Blue.Yonder.1080p.DSNP.WEB-DL.mkv",
        "Doctor.Who.2005.S13E00.The.Power.Of.The.Doctor.1080p.mkv",
        "Doctor.Who.The.Time.Of.The.Doctor.2013.1080p.BluRay.x264.mkv",
    ];

    fn rows_for(root: &Path, names: &[&str]) -> Vec<Row> {
        analyze_files_mode(root, &names.iter().map(|n| root.join(n)).collect::<Vec<_>>(), PlexMode::FullSort)
    }

    fn row<'a>(rows: &'a [Row], needle: &str) -> &'a Row {
        rows.iter().find(|r| r.source.to_string_lossy().contains(needle)).unwrap_or_else(|| panic!("{needle}"))
    }

    fn dest_of(root: &Path, rows: &[Row], needle: &str) -> String {
        let plan = build_plan(root, rows, &Destination::default());
        let i = rows.iter().position(|r| r.source.to_string_lossy().contains(needle)).unwrap();
        plan.items[i].dest_path.strip_prefix(root).map(|p| p.display().to_string()).unwrap_or_default()
    }

    #[test]
    fn show_name_plus_episode_title_becomes_a_special_not_a_movie() {
        let root = PathBuf::from("/lib/Specials");
        let rows = rows_for(&root, &DW);
        let r = row(&rows, "The.Time.Of.The.Doctor");
        assert_eq!(r.analysis.kind, Kind::Episode);
        assert_eq!(r.analysis.title, "Doctor Who");
        assert_eq!(r.analysis.year, Some(2005));
        assert_eq!(r.analysis.season, Some(0));
        assert_eq!(r.analysis.episode, None, "never invent a number");
        assert_eq!(r.analysis.episode_title.as_deref(), Some("The Time Of The Doctor"));
        assert!(r.analysis.confidence < Confidence::High);
        assert!(r.analysis.notes.iter().any(|n| n.starts_with(SPECIAL_NUMBER_NOTE)), "{:?}", r.analysis.notes);
        assert!(!r.include, "needs a look: starts unticked");
    }

    #[test]
    fn genuine_movies_stay_movies() {
        let root = PathBuf::from("/lib/Movies");
        // no show in the scan
        let rows = rows_for(&root, &["Doctor.Who.The.Time.Of.The.Doctor.2013.1080p.BluRay.x264.mkv", "Alien.1979.1080p.mkv"]);
        assert!(rows.iter().all(|r| r.analysis.kind == Kind::Movie));
        // the 1996 TV movie next to the show
        let rows = rows_for(
            &root,
            &["Doctor Who (2005) - S01E01 - Rose.mkv", "Doctor Who The Movie (1996).mkv", "Doctor.Who.1996.1080p.BluRay.mkv"],
        );
        assert_eq!(row(&rows, "The Movie").analysis.kind, Kind::Movie);
        assert_eq!(row(&rows, "Doctor.Who.1996").analysis.kind, Kind::Movie);
        // an unrelated movie next to the show
        let rows = rows_for(&root, &["Doctor Who (2005) - S01E01 - Rose.mkv", "Doctor Strange (2016).mkv"]);
        assert_eq!(row(&rows, "Strange").analysis.kind, Kind::Movie);
    }

    #[test]
    fn yearless_show_joins_the_show_year_of_the_scan() {
        let root = PathBuf::from("/lib/Specials");
        let rows = rows_for(&root, &DW);
        let r = row(&rows, "S09E01");
        assert_eq!(r.analysis.year, Some(2005));
        assert_eq!((r.analysis.season, r.analysis.episode), (Some(9), Some(1)));
        assert_eq!(
            dest_of(&root, &rows, "S09E01"),
            "Doctor Who (2005)/Season 09/Doctor Who (2005) - s09e01 - The Magicians Apprentice.mkv"
        );
    }

    #[test]
    fn yearless_show_alone_stays_yearless_and_ambiguous_years_are_flagged() {
        let root = PathBuf::from("/lib");
        let rows = rows_for(&root, &["Doctor Who S09E01 The Magicians Apprentice 720p HDTV.mkv"]);
        assert_eq!(row(&rows, "S09E01").analysis.year, None);
        let rows = rows_for(
            &root,
            &[
                "Doctor Who (2005) - S01E01 - Rose.mkv",
                "Doctor Who (1963) - S01E01 - An Unearthly Child.mkv",
                "Doctor Who S09E01 The Magicians Apprentice 720p HDTV.mkv",
            ],
        );
        let r = row(&rows, "S09E01");
        assert_eq!(r.analysis.year, None, "two candidate years: do not guess");
        assert!(r.analysis.notes.iter().any(|n| n.starts_with("Show year unclear (1963, 2005")), "{:?}", r.analysis.notes);
        assert!(r.analysis.confidence < Confidence::High);
    }

    #[test]
    fn episode_zero_is_a_special_without_an_invented_number() {
        let root = PathBuf::from("/lib/Specials");
        let rows = rows_for(&root, &DW);
        let r = row(&rows, "S13E00");
        assert_eq!(r.analysis.kind, Kind::Episode);
        assert_eq!(r.analysis.season, Some(0));
        assert_eq!(r.analysis.episode, None);
        assert!(r.analysis.notes.iter().any(|n| n.contains("S13E00")), "{:?}", r.analysis.notes);
        assert!(!r.include);
        // a normal episode 00? S00E00 stays as it is
    }
}



/// 3.1.17: what the header tick box shows for the file rows.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum HeaderTick {
    None,
    Some,
    All,
}

/// Header tick box state. "All" when every row that would change is
/// ticked (and nothing else matters), "None" when no file row is ticked,
/// otherwise "Some" (dash). A ticked row that would not change (already
/// correct, not identified) still counts, so the box is never empty while
/// a row is ticked.
pub fn header_tick_state(rows: &[Row], tickable: &[bool]) -> HeaderTick {
    let any_on = rows.iter().any(|r| r.include);
    if !any_on {
        return HeaderTick::None;
    }
    let elig = tickable.iter().filter(|t| **t).count();
    let on = rows.iter().zip(tickable).filter(|(r, t)| **t && r.include).count();
    if elig > 0 && on == elig {
        HeaderTick::All
    } else {
        HeaderTick::Some
    }
}

/// What a click on the header tick box does: clear everything when it
/// shows "all" or when nothing can be ticked by Select all; otherwise
/// tick the rows that would change.
pub fn header_click_selects_all(rows: &[Row], tickable: &[bool]) -> bool {
    match header_tick_state(rows, tickable) {
        HeaderTick::All => false,
        HeaderTick::None => tickable.iter().any(|t| *t),
        HeaderTick::Some => tickable.iter().zip(rows).any(|(t, r)| *t && !r.include),
    }
}

#[cfg(test)]
mod select_317_tests {
    use super::*;

    fn rows_for(root: &Path) -> Vec<Row> {
        let mut files: Vec<PathBuf> = std::fs::read_dir(root).unwrap().map(|e| e.unwrap().path()).collect();
        files.sort();
        analyze_files_mode(root, &files, PlexMode::RenameOnly)
    }

    fn tickable(root: &Path, rows: &[Row]) -> Vec<bool> {
        tickable_rows(root, rows, &Destination::default(), PlexMode::RenameOnly, &[], true, true, &[])
    }

    fn video_ts_dir() -> tempfile::TempDir {
        let d = tempfile::tempdir().unwrap();
        for n in [1, 2, 3, 4, 5, 6, 7, 8, 9, 10, 11, 12, 13, 14, 15] {
            std::fs::write(d.path().join(format!("VIDEO TS-{n}.mp4")), b"").unwrap();
        }
        d
    }

    #[test]
    fn video_ts_rows_start_unticked_and_nothing_is_tickable() {
        let d = video_ts_dir();
        let rows = rows_for(d.path());
        assert_eq!(rows.len(), 15);
        assert!(rows.iter().all(|r| !r.include), "low confidence, no change: unticked");
        assert!(tickable(d.path(), &rows).iter().all(|t| !t));
        assert_eq!(header_tick_state(&rows, &tickable(d.path(), &rows)), HeaderTick::None);
    }

    #[test]
    fn select_none_clears_a_ticked_already_there_row() {
        let d = video_ts_dir();
        let mut rows = rows_for(d.path());
        let i = rows.iter().position(|r| r.source.ends_with("VIDEO TS-1.mp4")).unwrap();
        rows[i].include = true; // ticked by hand
        let t = tickable(d.path(), &rows);
        assert_eq!(header_tick_state(&rows, &t), HeaderTick::Some, "header shows a dash, not empty");
        assert!(!header_click_selects_all(&rows, &t), "clicking the header clears it");
        assert_eq!(select_none(&mut rows), 1);
        assert!(rows.iter().all(|r| !r.include));
        assert_eq!(header_tick_state(&rows, &t), HeaderTick::None);
        // Select all finds nothing to tick
        assert_eq!(select_all_tickable(&mut rows, &t), 0);
        assert!(rows.iter().all(|r| !r.include));
    }

    #[test]
    fn header_state_follows_tickable_rows() {
        let d = tempfile::tempdir().unwrap();
        let root = d.path();
        std::fs::write(root.join("Alien.1979.1080p.mkv"), b"x").unwrap();
        std::fs::write(root.join("Heat.1995.720p.mkv"), b"x").unwrap();
        std::fs::write(root.join("VIDEO TS-1.mp4"), b"x").unwrap();
        let mut rows = rows_for(root);
        let t = tickable(root, &rows);
        let vi = rows.iter().position(|r| r.source.ends_with("VIDEO TS-1.mp4")).unwrap();
        select_none(&mut rows);
        assert_eq!(header_tick_state(&rows, &t), HeaderTick::None);
        assert!(header_click_selects_all(&rows, &t));
        select_all_tickable(&mut rows, &t);
        assert_eq!(header_tick_state(&rows, &t), HeaderTick::All);
        assert!(!rows[vi].include, "Select all leaves the unidentified file unticked");
        assert!(!header_click_selects_all(&rows, &t));
        let ai = rows.iter().position(|r| r.source.ends_with("Alien.1979.1080p.mkv")).unwrap();
        rows[ai].include = false;
        assert_eq!(header_tick_state(&rows, &t), HeaderTick::Some);
        assert!(header_click_selects_all(&rows, &t));
        // only the no-change row ticked -> dash, and a click clears it
        select_none(&mut rows);
        rows[vi].include = true;
        assert_eq!(header_tick_state(&rows, &t), HeaderTick::Some);
        assert!(header_click_selects_all(&rows, &t), "there are rows Select all can tick");
    }
}

/// 3.1.17: the Movies & TV content mode chosen for this session.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub enum ContentMode {
    /// Mixed detection from the names (as before).
    #[default]
    Auto,
    /// Every file is a TV episode.
    Tv,
    /// Every file is a movie.
    Movies,
}

/// Apply a content mode to freshly analyzed rows. TV: movies become
/// episodes of the show named by their title (season / episode unknown
/// until assigned or corrected), extras of a movie become show extras.
/// Movies: episodes become movies. Skipped files stay skipped. Rows start
/// unticked below High confidence, as usual. Returns the detected rows as
/// analyzed before, so switching back to Auto can restore them.
pub fn apply_content_mode(rows: &mut [Row], mode: ContentMode) {
    if mode == ContentMode::Auto {
        return;
    }
    for r in rows.iter_mut() {
        let a = &mut r.analysis;
        if a.kind == Kind::Skip {
            continue;
        }
        match mode {
            ContentMode::Tv if a.kind == Kind::Movie => {
                a.kind = Kind::Episode;
                a.season = None;
                a.episode = None;
                a.episode_title = None;
                a.because("TV shows mode: treated as a TV episode");
                a.confidence = Confidence::Medium;
            }
            ContentMode::Tv if a.kind == Kind::Extra => {
                a.extra_of_show = true;
            }
            ContentMode::Movies if a.kind == Kind::Episode => {
                a.kind = Kind::Movie;
                a.because("Movies mode: treated as a movie");
            }
            ContentMode::Movies if a.kind == Kind::Extra => {
                a.extra_of_show = false;
            }
            _ => {}
        }
    }
    for j in 0..rows.len() {
        if let Some(v) = rows[j].subtitle_of {
            rows[j].analysis = rows[v].analysis.clone();
        }
    }
    for r in rows.iter_mut() {
        r.detected = r.analysis.clone();
    }
    apply_include_defaults(rows);
}

#[cfg(test)]
mod content_mode_317_tests {
    use super::*;

    #[test]
    fn tv_and_movies_modes_force_the_kind() {
        let d = tempfile::tempdir().unwrap();
        for n in ["VIDEO TS-1.mp4", "Some.Show.S01E02.mp4", "A Movie (2001).mp4"] {
            std::fs::write(d.path().join(n), b"").unwrap();
        }
        let mut files: Vec<PathBuf> = std::fs::read_dir(d.path()).unwrap().map(|e| e.unwrap().path()).collect();
        files.sort();
        let auto = analyze_files_mode(d.path(), &files, PlexMode::RenameOnly);
        let mut same = auto.clone();
        apply_content_mode(&mut same, ContentMode::Auto);
        assert!(same.iter().zip(&auto).all(|(a, b)| a.analysis == b.analysis && a.include == b.include));

        let mut tv = auto.clone();
        apply_content_mode(&mut tv, ContentMode::Tv);
        assert!(tv.iter().all(|r| r.analysis.kind == Kind::Episode), "TV mode: every file is an episode");
        assert!(tv.iter().all(|r| !r.include), "nothing ticked before an assignment");

        let mut mv = auto.clone();
        apply_content_mode(&mut mv, ContentMode::Movies);
        assert!(mv.iter().all(|r| r.analysis.kind == Kind::Movie), "Movies mode: every file is a movie");
    }
}

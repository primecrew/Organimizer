//! TMDB lookup for the Plex tab, pure logic (no network, no GUI):
//!
//! 1. **Analyze**: the scanned rows are grouped into "what you have" items:
//!    a movie with its extras and subtitles, or a TV show per season with
//!    its episodes ([`groups`], [`Group::summary`]).
//! 2. **Look up**: [`Group::query`] is what is searched on TMDB.
//! 3. **Match**: the user's files (left) are paired with TMDB entries
//!    (right): [`MatchSet`] auto-matches, the user reassigns / unticks.
//! 4. **Apply**: [`apply`] writes the confirmed names into the rows, marked
//!    "from TMDB"; the normal preview / apply / undo then runs.
//!
//! Self-contained so the whole feature can be backed out: the GUI part is
//! `gui_lookup.rs`, the HTTP part lives in `tmdb.rs`.

use crate::plex::{self, Confidence, ExtraKind, Kind, Row};
use crate::tmdb::{Episode, MovieDetails, SearchKind, TvDetails, Video};

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum GroupKind {
    Movie,
    Show,
}

/// One "what you have" item.
#[derive(Debug, Clone, PartialEq)]
pub struct Group {
    pub kind: GroupKind,
    pub title: String,
    pub year: Option<u16>,
    /// Shows: the season of these episodes (None = mixed / unknown).
    pub season: Option<u32>,
    /// Row indices: main movie file(s), episodes, extras, subtitles.
    pub main: Vec<usize>,
    pub episodes: Vec<usize>,
    pub extras: Vec<usize>,
    pub subtitles: Vec<usize>,
}

fn plural(n: usize, one: &str, many: &str) -> String {
    format!("{n} {}", if n == 1 { one } else { many })
}

impl Group {
    /// "Looks like: Alien (1979) - 1 movie, 6 extras, 2 subtitles" /
    /// "Looks like: The Expanse - Season 2, 13 episodes".
    pub fn summary(&self) -> String {
        let mut parts = vec![];
        let name = plex::name_with_year(&self.title, self.year);
        let head = match (self.kind, self.season) {
            (GroupKind::Show, Some(0)) => format!("{name} - Specials"),
            (GroupKind::Show, Some(s)) => format!("{name} - Season {s}"),
            _ => name,
        };
        match self.kind {
            GroupKind::Movie => parts.push(plural(self.main.len(), "movie", "movies")),
            GroupKind::Show => parts.push(plural(self.episodes.len(), "episode", "episodes")),
        }
        if !self.extras.is_empty() {
            parts.push(plural(self.extras.len(), "extra", "extras"));
        }
        if !self.subtitles.is_empty() {
            parts.push(plural(self.subtitles.len(), "subtitle", "subtitles"));
        }
        let sep = if self.kind == GroupKind::Show { ", " } else { " - " };
        format!("Looks like: {head}{sep}{}", parts.join(", "))
    }

    /// What is searched on TMDB: kind, title and year (when known).
    pub fn query(&self) -> (SearchKind, String, Option<u16>) {
        let kind = match self.kind {
            GroupKind::Movie => SearchKind::Movie,
            GroupKind::Show => SearchKind::Tv,
        };
        (kind, query_text(&self.title), self.year)
    }

    /// All rows of the group (for "already confirmed" checks etc.).
    pub fn rows(&self) -> impl Iterator<Item = usize> + '_ {
        self.main.iter().chain(&self.episodes).chain(&self.extras).chain(&self.subtitles).copied()
    }
}

/// Search text: the title without edition words or punctuation that
/// confuses the search ("S.H.I.E.L.D" stays, "Alien: Director's Cut" -> "Alien").
pub fn query_text(title: &str) -> String {
    let t = title.trim();
    let lower = t.to_lowercase();
    let mut cut = t.len();
    for w in [" director's cut", " directors cut", " extended", " remastered", " unrated", " theatrical"] {
        if let Some(i) = lower.find(w) {
            cut = cut.min(i);
        }
    }
    t[..cut].trim_end_matches([' ', '-', ':', ',']).trim().to_string()
}

/// Group the scanned rows. Movies by title + year, shows by name + season;
/// extras join the movie / show they belong to; subtitles follow their
/// video's group. Skipped files and rows without a title are left out.
pub fn groups(rows: &[Row]) -> Vec<Group> {
    let mut out: Vec<Group> = vec![];
    let key = |kind: GroupKind, title: &str, year: Option<u16>, season: Option<u32>| {
        (kind, plex::norm(title), if kind == GroupKind::Movie { year } else { None }, season)
    };
    let mut keys: Vec<(GroupKind, String, Option<u16>, Option<u32>)> = vec![];
    let mut find_or_add = |out: &mut Vec<Group>, kind, title: &str, year, season| -> usize {
        let k = key(kind, title, year, season);
        if let Some(i) = keys.iter().position(|x| *x == k) {
            return i;
        }
        keys.push(k);
        out.push(Group {
            kind,
            title: title.to_string(),
            year,
            season,
            main: vec![],
            episodes: vec![],
            extras: vec![],
            subtitles: vec![],
        });
        out.len() - 1
    };
    let mut group_of_row: Vec<Option<usize>> = vec![None; rows.len()];
    // main videos first so extras find them
    for (i, r) in rows.iter().enumerate() {
        let a = &r.analysis;
        if r.subtitle_of.is_some() || a.title.trim().is_empty() {
            continue;
        }
        match a.kind {
            Kind::Movie => {
                let g = find_or_add(&mut out, GroupKind::Movie, &a.title, a.year, None);
                out[g].main.push(i);
                group_of_row[i] = Some(g);
            }
            Kind::Episode if a.air_date.is_none() || a.season.is_some() => {
                let g = find_or_add(&mut out, GroupKind::Show, &a.title, a.year, a.season);
                out[g].episodes.push(i);
                if out[g].year.is_none() {
                    out[g].year = a.year;
                }
                group_of_row[i] = Some(g);
            }
            _ => {}
        }
    }
    for (i, r) in rows.iter().enumerate() {
        let a = &r.analysis;
        if r.subtitle_of.is_some() || a.kind != Kind::Extra || a.title.trim().is_empty() {
            continue;
        }
        let n = plex::norm(&a.title);
        let g = if a.extra_of_show {
            // the show's first season group
            out.iter()
                .enumerate()
                .filter(|(_, g)| g.kind == GroupKind::Show && plex::norm(&g.title) == n)
                .min_by_key(|(_, g)| g.season.unwrap_or(u32::MAX))
                .map(|(j, _)| j)
                .unwrap_or_else(|| find_or_add(&mut out, GroupKind::Show, &a.title, a.year, None))
        } else {
            find_or_add(&mut out, GroupKind::Movie, &a.title, a.year, None)
        };
        out[g].extras.push(i);
        group_of_row[i] = Some(g);
    }
    for (i, r) in rows.iter().enumerate() {
        if let Some(g) = r.subtitle_of.and_then(|v| group_of_row.get(v).copied().flatten()) {
            out[g].subtitles.push(i);
        }
    }
    out.retain(|g| !(g.main.is_empty() && g.episodes.is_empty() && g.extras.is_empty()));
    out.sort_by(|a, b| {
        (a.kind == GroupKind::Show, plex::norm(&a.title), a.season).cmp(&(
            b.kind == GroupKind::Show,
            plex::norm(&b.title),
            b.season,
        ))
    });
    out
}

/// The group a row is in (for the per-row "Look up" button).
pub fn group_of(groups: &[Group], row: usize) -> Option<usize> {
    groups.iter().position(|g| g.rows().any(|r| r == row))
}

/// A group's lookup confidence is "high" only when at least one
/// title-bearing file (the movie, or an episode) was recognized with
/// [`Confidence::High`]. Medium and Low are "not high": the filename may be
/// a poor TMDB query, so the user is asked to type the name first.
///
/// Extras and subtitles are ignored (they often have weaker names). If the
/// group has no movie/episode files, the best extra is used, otherwise Low.
pub fn group_confidence(rows: &[Row], group: &Group) -> Confidence {
    let ids = if !group.main.is_empty() {
        &group.main
    } else if !group.episodes.is_empty() {
        &group.episodes
    } else {
        &group.extras
    };
    ids.iter().filter_map(|&i| rows.get(i).map(|r| r.analysis.confidence)).max().unwrap_or(Confidence::Low)
}

/// True when the group's recognition is not [`Confidence::High`] (i.e.
/// Medium or Low). That is the threshold for the "type the name" prompt.
pub fn needs_name_prompt(confidence: Confidence) -> bool {
    confidence < Confidence::High
}

/// True when a finished search came back with no matches (errors are
/// shown in the results window instead; they do not open the prompt).
pub fn results_need_name_prompt(results: &Result<Vec<crate::tmdb::Match>, String>) -> bool {
    matches!(results, Ok(list) if list.is_empty())
}

/// Earliest 4-digit year accepted in the manual search prompt.
pub const MIN_SEARCH_YEAR: u16 = 1870;

/// Latest accepted year: next calendar year (same rule as [`crate::max_year`]).
pub fn max_search_year() -> u16 {
    crate::max_year() as u16
}

/// A title, optional year and Movie / TV choice the user typed (or a
/// remembered override for the folder).
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct ManualQuery {
    pub title: String,
    pub year: Option<u16>,
    pub kind: crate::tmdb::SearchKind,
}

impl ManualQuery {
    /// Prefill from what the filenames/folders suggested.
    pub fn from_group(group: &Group) -> Self {
        let (kind, title, year) = group.query();
        ManualQuery { title, year, kind }
    }

    /// What [`crate::tmdb::search`] should be called with.
    pub fn search_parts(&self) -> (crate::tmdb::SearchKind, String, Option<u16>) {
        (self.kind, self.title.clone(), self.year)
    }
}

/// Parse the year box: empty is fine; otherwise exactly four digits from
/// [`MIN_SEARCH_YEAR`] through [`max_search_year`].
pub fn parse_manual_year(s: &str) -> Result<Option<u16>, String> {
    let t = s.trim();
    if t.is_empty() {
        return Ok(None);
    }
    let max = max_search_year();
    if t.len() == 4
        && t.chars().all(|c| c.is_ascii_digit())
        && let Ok(y) = t.parse::<u16>()
        && (MIN_SEARCH_YEAR..=max).contains(&y)
    {
        return Ok(Some(y));
    }
    Err(format!("Year must be empty or a 4-digit year from {MIN_SEARCH_YEAR} to {max}."))
}

/// Validate the prompt fields. The title must not be empty after trimming.
pub fn manual_query(title: &str, year: &str, kind: crate::tmdb::SearchKind) -> Result<ManualQuery, String> {
    let title = title.trim().to_string();
    if title.is_empty() {
        return Err("Type the movie or TV show name.".into());
    }
    Ok(ManualQuery { title, year: parse_manual_year(year)?, kind })
}

/// Session key for a typed override: the folder that holds the group's
/// title-bearing files. A later Look up of the same folder reuses the name.
pub fn override_key(rows: &[Row], group: &Group) -> String {
    let i = group.main.first().or(group.episodes.first()).or(group.extras.first()).copied();
    i.and_then(|i| rows.get(i))
        .and_then(|r| r.source.parent())
        .map(|p| p.to_string_lossy().into_owned())
        .unwrap_or_default()
}

/// Folder -> last typed query, for this session only.
#[derive(Debug, Default, Clone)]
pub struct SessionOverrides {
    map: std::collections::HashMap<String, ManualQuery>,
}

impl SessionOverrides {
    pub fn get(&self, key: &str) -> Option<&ManualQuery> {
        if key.is_empty() { None } else { self.map.get(key) }
    }

    /// Remember a successful typed search. Cancel does not call this, so
    /// the preview and the stored overrides stay as they were.
    pub fn remember(&mut self, key: String, query: ManualQuery) {
        if !key.is_empty() {
            self.map.insert(key, query);
        }
    }
}

/// A TMDB entry on the right side of the match window.
#[derive(Debug, Clone, PartialEq)]
pub enum Target {
    /// The movie itself.
    Movie { title: String, year: Option<u16>, runtime: Option<u32> },
    /// A TMDB video (name hint for an extra).
    Video { name: String, kind: ExtraKind },
    /// An episode of the show.
    Episode(Episode),
}

impl Target {
    pub fn label(&self) -> String {
        match self {
            Target::Movie { title, year, runtime } => format!(
                "Movie: {}{}",
                plex::name_with_year(title, *year),
                runtime.map(|m| format!(" - {}:{:02}", m / 60, m % 60)).unwrap_or_default()
            ),
            Target::Video { name, kind } => format!("{}: {name}", kind.singular()),
            Target::Episode(e) => format!(
                "s{:02}e{:02} - {}{}",
                e.season,
                e.episode,
                if e.name.is_empty() { "(no title)" } else { &e.name },
                e.runtime.map(|m| format!(" ({m} min)")).unwrap_or_default()
            ),
        }
    }
}

/// TMDB video type -> Plex extras folder. None for types that are not extras.
pub fn video_kind(tmdb_type: &str) -> Option<ExtraKind> {
    Some(match tmdb_type.to_lowercase().as_str() {
        "trailer" | "teaser" => ExtraKind::Trailers,
        "featurette" => ExtraKind::Featurettes,
        "behind the scenes" => ExtraKind::BehindTheScenes,
        "clip" => ExtraKind::Scenes,
        "bloopers" | "opening credits" => ExtraKind::Other,
        _ => return None,
    })
}

/// One left-hand row: a file of the group and the TMDB entry it is paired with.
#[derive(Debug, Clone, PartialEq)]
pub struct Pair {
    pub row: usize,
    /// Index into [`MatchSet::targets`].
    pub target: Option<usize>,
    pub include: bool,
}

/// The side-by-side match: the user's files and the TMDB entries.
#[derive(Debug, Clone, PartialEq)]
pub struct MatchSet {
    pub kind: GroupKind,
    pub tmdb_id: u64,
    pub title: String,
    pub year: Option<u16>,
    pub targets: Vec<Target>,
    pub pairs: Vec<Pair>,
}

fn words(s: &str) -> Vec<String> {
    s.to_lowercase()
        .split(|c: char| !c.is_alphanumeric())
        .filter(|w| w.len() > 2 && !["the", "and", "with", "from", "for"].contains(w))
        .map(String::from)
        .collect()
}

/// Share of the shorter name's words found in the other (0.0 ..= 1.0).
fn similarity(a: &str, b: &str) -> f32 {
    let (wa, wb) = (words(a), words(b));
    if wa.is_empty() || wb.is_empty() {
        return 0.0;
    }
    let common = wa.iter().filter(|w| wb.contains(w)).count();
    common as f32 / wa.len().min(wb.len()) as f32
}

impl MatchSet {
    /// Movie: the main file(s) pair with the movie (longest first), extras
    /// with a TMDB video of a similar name (hints only; unpaired extras keep
    /// their own name and folder).
    pub fn for_movie(group: &Group, rows: &[Row], d: &MovieDetails) -> MatchSet {
        let mut targets = vec![Target::Movie { title: d.title.clone(), year: d.year, runtime: d.runtime }];
        for Video { name, kind } in &d.videos {
            if let Some(k) = video_kind(kind) {
                targets.push(Target::Video { name: name.clone(), kind: k });
            }
        }
        let mut main = group.main.clone();
        main.sort_by_key(|&i| std::cmp::Reverse(rows[i].duration.unwrap_or(0)));
        let mut pairs: Vec<Pair> = vec![];
        let mut plain_seen = false;
        for &i in &main {
            // editions all pair with the movie; of the plain files only the
            // longest (a second one is probably an extra: the user decides)
            let edition = rows[i].analysis.edition.is_some();
            let take = edition || !plain_seen;
            plain_seen |= !edition;
            pairs.push(Pair { row: i, target: take.then_some(0), include: true });
        }
        for &i in &group.extras {
            pairs.push(Pair { row: i, target: None, include: true });
        }
        let mut m =
            MatchSet { kind: GroupKind::Movie, tmdb_id: d.id, title: d.title.clone(), year: d.year, targets, pairs };
        m.auto_match_videos(rows);
        m
    }

    /// Show: every episode file pairs with the TMDB episode of the same
    /// season / number.
    pub fn for_show(group: &Group, rows: &[Row], d: &TvDetails, episodes: &[Episode]) -> MatchSet {
        let targets: Vec<Target> = episodes.iter().cloned().map(Target::Episode).collect();
        let mut eps = group.episodes.clone();
        eps.sort_by_key(|&i| (rows[i].analysis.season, rows[i].analysis.episode));
        let pairs = eps
            .iter()
            .map(|&i| {
                let a = &rows[i].analysis;
                let t = targets.iter().position(
                    |t| matches!(t, Target::Episode(e) if Some(e.season) == a.season && Some(e.episode) == a.episode),
                );
                Pair { row: i, target: t, include: true }
            })
            .chain(group.extras.iter().map(|&i| Pair { row: i, target: None, include: true }))
            .collect();
        MatchSet { kind: GroupKind::Show, tmdb_id: d.id, title: d.name.clone(), year: d.year, targets, pairs }
    }

    fn auto_match_videos(&mut self, rows: &[Row]) {
        for p in 0..self.pairs.len() {
            let r = &rows[self.pairs[p].row];
            if r.analysis.kind != Kind::Extra {
                continue;
            }
            let name = r.analysis.extra_name.clone().unwrap_or_default();
            let own = r.analysis.extra;
            let best = self
                .targets
                .iter()
                .enumerate()
                .filter(|(t, _)| !self.pairs.iter().any(|x| x.target == Some(*t)))
                .filter_map(|(t, tg)| match tg {
                    // same extras type breaks a tie
                    Target::Video { name: n, kind } => {
                        Some((t, similarity(&name, n) + if Some(*kind) == own { 0.05 } else { 0.0 }))
                    }
                    _ => None,
                })
                .filter(|(_, s)| *s >= 0.6)
                .max_by(|a, b| a.1.total_cmp(&b.1));
            if let Some((t, _)) = best {
                self.pairs[p].target = Some(t);
            }
        }
    }

    /// Pair a file with a TMDB entry (None = no TMDB entry). If another file
    /// had that entry, the two swap (an entry is used once; the movie itself
    /// can take several files only for different editions).
    pub fn reassign(&mut self, pair: usize, target: Option<usize>) {
        if pair >= self.pairs.len() || target.is_some_and(|t| t >= self.targets.len()) {
            return;
        }
        let shareable = matches!(target.and_then(|t| self.targets.get(t)), Some(Target::Movie { .. }));
        if let Some(t) = target
            && !shareable
            && let Some(other) = self.pairs.iter().position(|p| p.target == Some(t))
            && other != pair
        {
            self.pairs[other].target = self.pairs[pair].target;
        }
        self.pairs[pair].target = target;
    }

    /// Move a file's pairing to the previous / next TMDB entry (the
    /// up / down buttons): episode 5 -> 4 or 6.
    pub fn step(&mut self, pair: usize, down: bool) {
        let Some(p) = self.pairs.get(pair) else { return };
        let n = self.targets.len();
        if n == 0 {
            return;
        }
        let next = match (p.target, down) {
            (None, true) => 0,
            (None, false) => n - 1,
            (Some(t), true) => (t + 1).min(n - 1),
            (Some(t), false) => t.saturating_sub(1),
        };
        self.reassign(pair, Some(next));
    }

    pub fn toggle(&mut self, pair: usize) {
        if let Some(p) = self.pairs.get_mut(pair) {
            p.include = !p.include;
        }
    }

    /// Ticked rows that have a TMDB entry, plus ticked extras (they get the
    /// confirmed movie / show name even without an entry).
    pub fn applied_count(&self, rows: &[Row]) -> usize {
        self.pairs
            .iter()
            .filter(|p| p.include && (p.target.is_some() || rows[p.row].analysis.kind == Kind::Extra))
            .count()
    }

    /// TMDB episodes no file is paired with ("missing" episodes).
    pub fn unmatched_targets(&self) -> Vec<usize> {
        (0..self.targets.len()).filter(|t| !self.pairs.iter().any(|p| p.target == Some(*t))).collect()
    }
}

/// Write the confirmed names into the rows. `tag` adds the TMDB id to the
/// folder name (`Alien (1979) {tmdb-348}`). Returns the changed rows.
/// Rows stay ordinary suggestions: nothing is moved here.
pub fn apply(rows: &mut [Row], m: &MatchSet, tag: bool) -> Vec<usize> {
    let mut changed = vec![];
    let name = plex::name_with_year(&m.title, m.year);
    let id_note = format!("Confirmed on TMDB: {name} (TMDB id {})", m.tmdb_id);
    for p in m.pairs.iter().filter(|p| p.include) {
        let Some(r) = rows.get_mut(p.row) else { continue };
        let a = &mut r.analysis;
        let target = p.target.and_then(|t| m.targets.get(t));
        match (a.kind, target) {
            (Kind::Movie, Some(Target::Movie { .. }))
            | (Kind::Episode, Some(Target::Episode(_)))
            | (Kind::Extra, _) => {}
            (Kind::Movie, Some(Target::Video { name: n, kind })) => {
                // a second main file paired with a TMDB video: it is an extra
                a.kind = Kind::Extra;
                a.extra = Some(*kind);
                a.extra_name = Some(n.clone());
                a.edition = None;
            }
            _ => continue,
        }
        a.title = m.title.clone();
        a.year = m.year;
        a.tmdb_id = tag.then_some(m.tmdb_id);
        a.from_tmdb = true;
        a.notes.retain(|n| {
            !n.starts_with("No year") && !n.starts_with("Title and year taken") && !n.starts_with("Show name")
        });
        a.why.retain(|w| !w.starts_with("Confirmed on TMDB"));
        match target {
            Some(Target::Episode(e)) => {
                a.season = Some(e.season);
                a.episode = Some(e.episode);
                if !e.name.is_empty() {
                    a.episode_title = Some(e.name.clone());
                }
                a.because(format!("{id_note}, s{:02}e{:02} \"{}\"", e.season, e.episode, e.name));
                a.confidence = Confidence::High;
            }
            Some(Target::Video { name: n, kind }) if a.kind == Kind::Extra => {
                a.extra = Some(*kind);
                a.extra_name = Some(plex::safe_component(n));
                a.extra_of_show = m.kind == GroupKind::Show;
                a.because(format!("{id_note}; name from the TMDB video \"{n}\" -> {}", kind.folder()));
                a.confidence = Confidence::High;
            }
            _ if a.kind == Kind::Extra => {
                a.extra_of_show = m.kind == GroupKind::Show;
                a.because(format!("{id_note}; extras type kept from the file name / folder"));
                a.confidence = a.confidence.max(Confidence::Medium);
            }
            _ => {
                a.because(id_note.clone());
                a.confidence = Confidence::High;
            }
        }
        changed.push(p.row);
    }
    changed
}

/// Whether this episode row is the confirmed show: same TMDB id, same
/// normalised title, or a show folder named after the show.
pub fn episode_belongs_to_show(r: &Row, title: &str, year: Option<u16>, tmdb_id: Option<u64>) -> bool {
    if r.analysis.kind != Kind::Episode || r.subtitle_of.is_some() {
        return false;
    }
    if let (Some(id), Some(rid)) = (tmdb_id, r.analysis.tmdb_id) {
        if id == rid {
            return true;
        }
    }
    if plex::norm(&r.analysis.title) == plex::norm(title) {
        return true;
    }
    let folder = plex::show_folder(&r.source);
    let name = folder.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let (ft, fy, _) = plex::parse_title_folder(&name);
    !ft.is_empty() && plex::norm(&ft) == plex::norm(title) && (year.is_none() || fy.is_none() || fy == year)
}

/// Season numbers of episodes in `rows` that belong to this show.
pub fn needed_episode_seasons(rows: &[Row], title: &str, year: Option<u16>, tmdb_id: Option<u64>) -> Vec<u32> {
    let mut seasons: Vec<u32> = rows
        .iter()
        .filter(|r| episode_belongs_to_show(r, title, year, tmdb_id))
        .filter_map(|r| r.analysis.season)
        .collect();
    // 3.1.16: specials are checked against TMDB season 0 by title
    if rows.iter().any(|r| episode_belongs_to_show(r, title, year, tmdb_id) && r.analysis.season == Some(0)) {
        seasons.push(0);
    }
    seasons.sort_unstable();
    seasons.dedup();
    seasons
}

/// Fill episode titles from already-fetched TMDB season lists. On a failed
/// season fetch, existing titles are kept and a Why note is added.
/// Returns the rows that were updated.
pub fn fill_episode_titles(
    rows: &mut [Row],
    title: &str,
    year: Option<u16>,
    tmdb_id: Option<u64>,
    seasons: &[(u32, Result<Vec<Episode>, String>)],
) -> Vec<usize> {
    let mut changed = vec![];
    for (i, r) in rows.iter_mut().enumerate() {
        if !episode_belongs_to_show(r, title, year, tmdb_id) {
            continue;
        }
        let Some(sn) = r.analysis.season else { continue };
        let Some(en) = r.analysis.episode else { continue };
        let Some((_, data)) = seasons.iter().find(|(s, _)| *s == sn) else { continue };
        match data {
            Ok(eps) => {
                let Some(ep) = eps.iter().find(|e| e.episode == en) else { continue };
                if ep.name.trim().is_empty() {
                    continue;
                }
                let mut name = ep.name.clone();
                if let Some(end) = r.analysis.episode_end.filter(|end| *end > en)
                    && let Some(ep2) = eps.iter().find(|e| e.episode == end)
                    && !ep2.name.trim().is_empty()
                    && ep2.name != ep.name
                {
                    name = format!("{} / {}", ep.name, ep2.name);
                }
                let name = plex::safe_component(&name);
                if name.is_empty() {
                    continue;
                }
                r.analysis.episode_title = Some(name.clone());
                r.analysis.why.retain(|w| {
                    !w.starts_with("Episode title from TMDB season") && !w.starts_with("Episode title not added")
                });
                r.analysis.because(format!("Episode title from TMDB season {sn:02}: \"{name}\""));
                changed.push(i);
            }
            Err(err) => {
                r.analysis.why.retain(|w| !w.starts_with("Episode title not added"));
                r.analysis.because(format!("Episode title not added: could not read TMDB season {sn:02} ({err})"));
                changed.push(i);
            }
        }
    }
    changed
}

#[cfg(test)]
mod tests {
    use super::*;
    use crate::tmdb;
    use std::path::PathBuf;

    fn fixture(name: &str) -> String {
        std::fs::read_to_string(PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tmdb").join(name))
            .unwrap()
    }

    fn scan(files: &[&str]) -> Vec<Row> {
        let root = PathBuf::from("/lib");
        plex::analyze_files(&root, &files.iter().map(|f| root.join(f)).collect::<Vec<_>>())
    }

    fn alien_rows() -> Vec<Row> {
        scan(&[
            "Alien.1979.Directors.Cut.1080p.mkv",
            "Alien 1979.mkv",
            "alien making of.mkv",
            "Alien.1979.Trailer.mp4",
            "Alien (1979) Featurette - The Beast Within.mkv",
            "Alien.1979.en.srt",
            "Alien 1979.de.srt",
        ])
    }

    fn expanse_rows() -> Vec<Row> {
        scan(&[
            "TV/The Expanse/Season2/Expanse - 2x01 - Safe.mkv",
            "TV/The Expanse/Season2/The Expanse S2 E2.mkv",
            "TV/The Expanse/Season2/The.Expanse.S02E05.mkv",
            "TV/The Expanse/Season2/The.Expanse.S02E05.en.srt",
            "TV/The Expanse/Season 3/The Expanse S03E01.mkv",
            "TV/The Expanse/Featurettes/Inside the Expanse.mkv",
        ])
    }

    #[test]
    fn grouping_and_summaries() {
        let rows = alien_rows();
        let g = groups(&rows);
        assert_eq!(g.len(), 1, "{g:#?}");
        assert_eq!(g[0].kind, GroupKind::Movie);
        assert_eq!((g[0].main.len(), g[0].extras.len(), g[0].subtitles.len()), (2, 3, 2));
        assert_eq!(g[0].summary(), "Looks like: Alien (1979) - 2 movies, 3 extras, 2 subtitles");

        let rows = expanse_rows();
        let g = groups(&rows);
        assert_eq!(g.len(), 2, "{g:#?}");
        assert_eq!(g[0].summary(), "Looks like: The Expanse - Season 2, 3 episodes, 1 extra, 1 subtitle");
        assert_eq!(g[1].summary(), "Looks like: The Expanse - Season 3, 1 episode");
        let s3 = rows.iter().position(|r| r.source.ends_with("The Expanse S03E01.mkv")).unwrap();
        assert_eq!(group_of(&g, s3), Some(1));
    }

    #[test]
    fn queries() {
        let g = groups(&alien_rows());
        assert_eq!(g[0].query(), (SearchKind::Movie, "Alien".to_string(), Some(1979)));
        let g = groups(&expanse_rows());
        assert_eq!(g[0].query(), (SearchKind::Tv, "The Expanse".to_string(), None));
        assert_eq!(query_text("Alien Director's Cut"), "Alien");
        assert_eq!(query_text("S.H.I.E.L.D"), "S.H.I.E.L.D");
        let auth = tmdb::Auth::from_key(&"0123456789abcdef".repeat(2)).unwrap();
        let url = tmdb::search_url(SearchKind::Movie, "Alien", Some(1979), "en-US", &auth);
        assert!(url.ends_with("/search/movie?query=Alien&include_adult=false&language=en-US&year=1979&api_key=0123456789abcdef0123456789abcdef"), "{url}");
    }

    #[test]
    fn parses_fixtures() {
        let found = tmdb::parse_search(&fixture("search_movie_alien.json"), 8).unwrap();
        assert_eq!(found[0].id, 348);
        assert_eq!(found[0].title, "Alien");
        assert_eq!(found[0].year, Some(1979));
        assert_eq!(found[0].poster_path.as_deref(), Some("/alien-poster.jpg"));
        assert_eq!(found[1].poster_path, None);
        let tv = tmdb::parse_search(&fixture("search_tv_expanse.json"), 8).unwrap();
        assert_eq!((tv[0].id, tv[0].title.as_str(), tv[0].year), (63639, "The Expanse", Some(2015)));
        let d = tmdb::parse_movie_details(&fixture("movie_348.json")).unwrap();
        assert_eq!((d.title.as_str(), d.year, d.runtime), ("Alien", Some(1979), Some(117)));
        assert_eq!(d.videos.len(), 4);
        assert_eq!(
            d.videos[1],
            Video { name: "The Beast Within: The Making of Alien".into(), kind: "Behind the Scenes".into() }
        );
        let t = tmdb::parse_tv_details(&fixture("tv_63639.json")).unwrap();
        assert_eq!(t.seasons, vec![(0, 2), (1, 10), (2, 13), (3, 13)]);
        let s = tmdb::parse_season(&fixture("tv_63639_season_2.json")).unwrap();
        assert_eq!(s.len(), 13);
        assert_eq!(s[4], Episode { season: 2, episode: 5, name: "Home".into(), runtime: Some(44) });
        assert!(tmdb::parse_season("{\"episodes\": 5}").is_err());
        assert!(tmdb::parse_search("<html>", 8).unwrap_err().contains("Unexpected answer"));
    }

    #[test]
    fn episode_mapping_reassign_and_apply() {
        let mut rows = expanse_rows();
        let g = groups(&rows);
        let t = tmdb::parse_tv_details(&fixture("tv_63639.json")).unwrap();
        let s = tmdb::parse_season(&fixture("tv_63639_season_2.json")).unwrap();
        let mut m = MatchSet::for_show(&g[0], &rows, &t, &s);
        let label = |m: &MatchSet, p: usize| m.pairs[p].target.map(|t| m.targets[t].label()).unwrap_or_default();
        assert_eq!(label(&m, 0), "s02e01 - Safe (45 min)");
        assert_eq!(label(&m, 1), "s02e02 - Doors & Corners (43 min)");
        assert_eq!(label(&m, 2), "s02e05 - Home (44 min)");
        assert_eq!(m.pairs[3].target, None, "the extra has no episode");
        assert_eq!(m.unmatched_targets().len(), 10);
        // the user says file 2 is really episode 4: down / up buttons
        m.step(2, false);
        assert_eq!(label(&m, 2), "s02e04 - Godspeed (42 min)");
        // dropdown onto an entry another file has: they swap
        m.reassign(2, Some(0));
        assert_eq!(label(&m, 2), "s02e01 - Safe (45 min)");
        assert_eq!(label(&m, 0), "s02e04 - Godspeed (42 min)");
        m.reassign(0, Some(0));
        m.reassign(2, Some(4));
        m.toggle(1);
        let changed = apply(&mut rows, &m, true);
        assert_eq!(changed.len(), 3, "2 episodes + the extra (episode 2 unticked)");
        let rel = |r: &Row| plex::relative_path(&r.analysis, ".mkv").unwrap().to_string_lossy().replace('\\', "/");
        let e1 = &rows[m.pairs[0].row];
        assert_eq!(rel(e1), "The Expanse (2015) {tmdb-63639}/Season 02/The Expanse (2015) - s02e01 - Safe.mkv");
        assert!(e1.analysis.from_tmdb && e1.analysis.confidence == Confidence::High);
        assert!(
            e1.analysis.why_text().contains("Confirmed on TMDB: The Expanse (2015) (TMDB id 63639), s02e01 \"Safe\"")
        );
        assert_eq!(
            rel(&rows[m.pairs[2].row]),
            "The Expanse (2015) {tmdb-63639}/Season 02/The Expanse (2015) - s02e05 - Home.mkv"
        );
        assert!(!rows[m.pairs[1].row].analysis.from_tmdb, "unticked rows are not touched");
        assert_eq!(rel(&rows[m.pairs[3].row]), "The Expanse (2015) {tmdb-63639}/Featurettes/Inside the Expanse.mkv");
    }

    #[test]
    fn movie_match_hints_and_apply() {
        let mut rows = alien_rows();
        let g = groups(&rows);
        let d = tmdb::parse_movie_details(&fixture("movie_348.json")).unwrap();
        let m = MatchSet::for_movie(&g[0], &rows, &d);
        assert_eq!(m.targets[0].label(), "Movie: Alien (1979) - 1:57");
        // both main files are paired with the movie: one is an edition
        assert_eq!(m.pairs[0].target, Some(0));
        assert_eq!(m.pairs[1].target, Some(0));
        let featurette =
            m.pairs.iter().find(|p| rows[p.row].source.to_string_lossy().contains("Beast Within")).unwrap();
        assert!(matches!(&m.targets[featurette.target.unwrap()], Target::Video { kind: ExtraKind::Featurettes, .. }));
        let making = m.pairs.iter().find(|p| rows[p.row].source.to_string_lossy().contains("making of")).unwrap();
        // "Making of" and the TMDB "The Beast Within: The Making of Alien" (same type)
        assert!(matches!(&m.targets[making.target.unwrap()], Target::Video { kind: ExtraKind::BehindTheScenes, .. }));
        let trailer = m.pairs.iter().find(|p| rows[p.row].source.to_string_lossy().contains("Trailer")).unwrap();
        assert_eq!(m.targets[trailer.target.unwrap()].label(), "Trailer: Alien Official Trailer");
        let changed = apply(&mut rows, &m, false);
        assert_eq!(changed.len(), 5);
        let rel = |r: &Row| {
            let n = r.source.file_name().unwrap().to_string_lossy().into_owned();
            plex::relative_path(&r.analysis, &n[n.rfind('.').unwrap()..]).unwrap().to_string_lossy().replace('\\', "/")
        };
        let out: Vec<String> = rows.iter().filter(|r| r.subtitle_of.is_none()).map(rel).collect();
        assert!(out.contains(&"Alien (1979)/Alien (1979) {edition-Director's Cut}.mkv".to_string()), "{out:#?}");
        assert!(out.contains(&"Alien (1979)/Alien (1979).mkv".to_string()), "{out:#?}");
        assert!(out.contains(&"Alien (1979)/Featurettes/The Beast Within.mkv".to_string()), "{out:#?}");
        assert!(out.contains(&"Alien (1979)/Trailers/Alien Official Trailer.mp4".to_string()), "{out:#?}");
        assert!(out.iter().any(|o| o.starts_with("Alien (1979)/Behind The Scenes/The Beast Within")), "{out:#?}");
        assert!(rows.iter().filter(|r| r.subtitle_of.is_none()).all(|r| r.analysis.from_tmdb));
    }

    #[test]
    fn tmdb_video_types() {
        assert_eq!(video_kind("Behind the Scenes"), Some(ExtraKind::BehindTheScenes));
        assert_eq!(video_kind("Teaser"), Some(ExtraKind::Trailers));
        assert_eq!(video_kind("Recap"), None);
    }

    #[test]
    fn low_confidence_triggers_the_name_prompt() {
        // "not high" means anything below High (Medium or Low).
        assert!(needs_name_prompt(Confidence::Low));
        assert!(needs_name_prompt(Confidence::Medium));
        assert!(!needs_name_prompt(Confidence::High));
        // well-named Alien files are High: no prompt
        let alien = groups(&alien_rows());
        assert_eq!(group_confidence(&alien_rows(), &alien[0]), Confidence::High);
        assert!(!needs_name_prompt(group_confidence(&alien_rows(), &alien[0])));
        // a messy movie name is not High
        let messy = scan(&["some random film.mkv"]);
        let g = groups(&messy);
        assert_eq!(g.len(), 1);
        assert_eq!(group_confidence(&messy, &g[0]), Confidence::Low);
        assert!(needs_name_prompt(group_confidence(&messy, &g[0])));
        // Arrival (2016)/movie.mkv is Medium (year/title from the folder only)
        let mid = scan(&["Movies/Arrival (2016)/movie.mkv"]);
        let g = groups(&mid);
        assert_eq!(group_confidence(&mid, &g[0]), Confidence::Medium);
        assert!(needs_name_prompt(group_confidence(&mid, &g[0])));
    }

    #[test]
    fn zero_results_trigger_the_name_prompt() {
        let empty: Result<Vec<crate::tmdb::Match>, String> = Ok(vec![]);
        assert!(results_need_name_prompt(&empty));
        let some = tmdb::parse_search(&fixture("search_movie_alien.json"), 8).map_err(|e| e.to_string());
        assert!(!results_need_name_prompt(&some));
        let err: Result<Vec<crate::tmdb::Match>, String> = Err("network".into());
        assert!(!results_need_name_prompt(&err));
    }

    #[test]
    fn override_query_is_sent_with_the_year_and_type() {
        let q = manual_query("The Expanse", "2015", SearchKind::Tv).unwrap();
        assert_eq!(q.search_parts(), (SearchKind::Tv, "The Expanse".into(), Some(2015)));
        let auth = tmdb::Auth::from_key(&"0123456789abcdef".repeat(2)).unwrap();
        let url = tmdb::search_url(q.kind, &q.title, q.year, "en-US", &auth);
        assert!(url.contains("/search/tv?"), "{url}");
        assert!(url.contains("query=The+Expanse") || url.contains("query=The%20Expanse"), "{url}");
        assert!(url.contains("first_air_date_year=2015"), "{url}");
        let movie = manual_query("  Alien  ", "1979", SearchKind::Movie).unwrap();
        let url = tmdb::search_url(movie.kind, &movie.title, movie.year, "en-US", &auth);
        assert!(url.contains("/search/movie?"), "{url}");
        assert!(url.contains("year=1979"), "{url}");
        assert!(!url.contains("first_air_date_year"), "{url}");
    }

    #[test]
    fn invalid_year_is_rejected() {
        let max = max_search_year();
        assert_eq!(parse_manual_year(""), Ok(None));
        assert_eq!(parse_manual_year("  "), Ok(None));
        assert_eq!(parse_manual_year("1979"), Ok(Some(1979)));
        assert_eq!(parse_manual_year(&MIN_SEARCH_YEAR.to_string()), Ok(Some(MIN_SEARCH_YEAR)));
        assert_eq!(parse_manual_year(&max.to_string()), Ok(Some(max)));
        for bad in ["79", "197", "01979", "abcd", "1869", &(max + 1).to_string(), "1979a"] {
            assert!(parse_manual_year(bad).is_err(), "accepted {bad}");
        }
        assert!(manual_query("", "1979", SearchKind::Movie).unwrap_err().contains("Type the movie"));
        assert!(manual_query("Alien", "99", SearchKind::Movie).is_err());
        // a cancelled prompt never writes an override and never changes rows
        let rows = alien_rows();
        let g = groups(&rows);
        let key = override_key(&rows, &g[0]);
        assert!(key.ends_with("/lib") || key == "/lib", "{key}");
        let before: Vec<_> = rows
            .iter()
            .map(|r| (r.source.clone(), r.analysis.title.clone(), r.analysis.from_tmdb, r.analysis.confidence))
            .collect();
        let mut saved = SessionOverrides::default();
        assert!(saved.get(&key).is_none());
        // cancel: do not call remember, and do not call apply, so names stay put
        assert!(saved.get(&key).is_none());
        let after: Vec<_> = rows
            .iter()
            .map(|r| (r.source.clone(), r.analysis.title.clone(), r.analysis.from_tmdb, r.analysis.confidence))
            .collect();
        assert_eq!(before, after, "cancel must leave the preview unchanged");
        saved.remember(key.clone(), manual_query("Alien", "1979", SearchKind::Movie).unwrap());
        assert_eq!(saved.get(&key).unwrap().title, "Alien");
        // a later look-up of the same folder reuses it
        assert_eq!(saved.get(&override_key(&rows, &g[0])).unwrap().year, Some(1979));
    }

    #[test]
    fn fill_episode_titles_covers_the_whole_show() {
        let mut rows = expanse_rows();
        let s2 = tmdb::parse_season(&fixture("tv_63639_season_2.json")).unwrap();
        let s3 = tmdb::parse_season(&fixture("tv_63639_season_3.json")).unwrap();
        assert_eq!(needed_episode_seasons(&rows, "The Expanse", Some(2015), Some(63639)), vec![2, 3]);
        let changed = fill_episode_titles(
            &mut rows,
            "The Expanse",
            Some(2015),
            Some(63639),
            &[(2, Ok(s2.clone())), (3, Ok(s3.clone()))],
        );
        assert!(changed.len() >= 4, "season 2 episodes + season 3: {changed:?}");
        let title_of =
            |end: &str| rows.iter().find(|r| r.source.ends_with(end)).unwrap().analysis.episode_title.clone();
        assert_eq!(title_of("Expanse - 2x01 - Safe.mkv").as_deref(), Some("Safe"));
        assert_eq!(title_of("The Expanse S2 E2.mkv").as_deref(), Some("Doors & Corners"));
        assert_eq!(title_of("The.Expanse.S02E05.mkv").as_deref(), Some("Home"));
        assert_eq!(title_of("The Expanse S03E01.mkv").as_deref(), Some("Fight or Flight"));
        let e2 = rows.iter().find(|r| r.source.ends_with("The Expanse S2 E2.mkv")).unwrap();
        assert!(e2.analysis.why_text().contains("Episode title from TMDB season 02"));
        assert!(e2.analysis.why_text().contains("Doors & Corners"));
        let rel = |end: &str| {
            let r = rows.iter().find(|r| r.source.ends_with(end)).unwrap();
            plex::relative_path(&r.analysis, ".mkv").unwrap().to_string_lossy().replace('\\', "/")
        };
        let s3name = rel("The Expanse S03E01.mkv");
        assert!(s3name.ends_with("The Expanse - s03e01 - Fight or Flight.mkv"), "{s3name}");
        let had = title_of("The Expanse S2 E2.mkv");
        let n = fill_episode_titles(
            &mut rows,
            "The Expanse",
            Some(2015),
            Some(63639),
            &[(2, Err("rate limit reached (429)".into()))],
        );
        assert!(!n.is_empty());
        let after =
            rows.iter().find(|r| r.source.ends_with("The Expanse S2 E2.mkv")).unwrap().analysis.episode_title.clone();
        assert_eq!(after, had, "failure keeps the previous title");
        let e2 = rows.iter().find(|r| r.source.ends_with("The Expanse S2 E2.mkv")).unwrap();
        assert!(e2.analysis.why_text().contains("Episode title not added"));
        assert!(e2.analysis.why_text().contains("rate limit reached (429)"));
        let mut mix = expanse_rows();
        mix.extend(scan(&["TV/Firefly/Season 1/Firefly.S01E01.mkv"]));
        fill_episode_titles(&mut mix, "The Expanse", Some(2015), Some(63639), &[(2, Ok(s2)), (3, Ok(s3))]);
        let ff = mix.iter().find(|r| r.source.ends_with("Firefly.S01E01.mkv")).unwrap();
        assert!(ff.analysis.episode_title.is_none() || !ff.analysis.why_text().contains("Episode title from TMDB"));
    }

    #[test]
    fn names_drop_episode_titles_when_the_option_is_off() {
        let mut rows = expanse_rows();
        let s2 = tmdb::parse_season(&fixture("tv_63639_season_2.json")).unwrap();
        fill_episode_titles(&mut rows, "The Expanse", Some(2015), Some(63639), &[(2, Ok(s2))]);
        let root = PathBuf::from("/lib");
        let on = plex::build_plan(&root, &rows, &plex::Destination::default());
        let off =
            plex::build_plan_opts(&root, &rows, &plex::Destination::default(), plex::PlexMode::FullSort, &[], false, true);
        let dest = |p: &crate::plan::Plan, end: &str| {
            p.items
                .iter()
                .find(|i| i.source.ends_with(end))
                .map(|i| i.dest_path.to_string_lossy().replace('\\', "/"))
                .unwrap()
        };
        let e1_on = dest(&on, "Expanse - 2x01 - Safe.mkv");
        let e1_off = dest(&off, "Expanse - 2x01 - Safe.mkv");
        assert!(e1_on.ends_with("The Expanse - s02e01 - Safe.mkv"), "{e1_on}");
        assert!(e1_off.ends_with("The Expanse - s02e01.mkv") && !e1_off.contains(" - Safe."), "{e1_off}");
        let sub_on = dest(&on, "The.Expanse.S02E05.en.srt");
        let sub_off = dest(&off, "The.Expanse.S02E05.en.srt");
        assert!(sub_on.ends_with("The Expanse - s02e05 - Home.en.srt"), "{sub_on}");
        assert!(sub_off.ends_with("The Expanse - s02e05.en.srt") && !sub_off.contains(" - Home."), "{sub_off}");
        let parsed_off = dest(&off, "Expanse - 2x01 - Safe.mkv");
        assert!(!parsed_off.contains(" - Safe."), "{parsed_off}");
    }
}

/// 3.1.16: specials (Season 00) checked against TMDB season 0 by title.
///
/// * A special without a number (a show-name + episode-title file, or
///   `SxxE00`) gets the TMDB season 0 number when exactly one season 0
///   episode has its title. It stays Medium ("needs a look") until the
///   user checks it; nothing is moved before Apply.
/// * A numbered special whose title belongs to a different TMDB season 0
///   number gets a note in the Why column with the TMDB number. The
///   proposed name is not changed.
///
/// Returns the rows that got a note or a number.
pub fn check_specials_with_tmdb(
    rows: &mut [Row],
    title: &str,
    year: Option<u16>,
    tmdb_id: Option<u64>,
    season0: &[Episode],
) -> Vec<usize> {
    let mut changed = vec![];
    for (i, r) in rows.iter_mut().enumerate() {
        if !episode_belongs_to_show(r, title, year, tmdb_id) || r.analysis.season != Some(0) {
            continue;
        }
        let Some(et) = r.analysis.episode_title.clone().filter(|t| !t.trim().is_empty()) else { continue };
        let key = title_key(&et);
        if key.is_empty() {
            continue;
        }
        let hits: Vec<&Episode> = season0.iter().filter(|e| title_key(&e.name) == key).collect();
        let a = &mut r.analysis;
        a.why.retain(|w| !w.starts_with("TMDB season 0"));
        a.notes.retain(|n| !n.starts_with("TMDB season 0"));
        match (a.episode, hits.len()) {
            (None, 1) => {
                let e = hits[0];
                a.episode = Some(e.episode);
                a.notes.retain(|n| !n.starts_with(plex::SPECIAL_NUMBER_NOTE));
                a.notes.push(format!("TMDB season 0 match: s00e{:02} \"{}\" - please check", e.episode, e.name));
                a.because(format!("TMDB season 0: \"{}\" is s00e{:02}", e.name, e.episode));
                a.confidence = Confidence::Medium;
                changed.push(i);
            }
            (None, n) => {
                a.notes.push(if n == 0 {
                    format!("TMDB season 0 has no episode titled \"{et}\": enter the special number")
                } else {
                    format!("TMDB season 0 has {n} episodes titled \"{et}\": enter the special number")
                });
                changed.push(i);
            }
            (Some(cur), 1) if hits[0].episode != cur => {
                let e = hits[0];
                a.notes.push(format!(
                    "TMDB season 0 lists \"{}\" as s00e{:02}, the file name says s00e{:02}: please check",
                    e.name, e.episode, cur
                ));
                changed.push(i);
            }
            (Some(cur), 0) => {
                if let Some(e) = season0.iter().find(|e| e.episode == cur)
                    && !e.name.trim().is_empty()
                {
                    a.notes.push(format!(
                        "TMDB season 0 s00e{cur:02} is \"{}\", the file says \"{et}\": please check",
                        e.name
                    ));
                    changed.push(i);
                }
            }
            _ => {}
        }
    }
    changed
}

/// Compare episode titles loosely: letters and digits only, "Part One" =
/// "Part 1" = "(1)".
fn title_key(s: &str) -> String {
    let mut t = s.to_lowercase();
    for (a, b) in [
        ("part one", "1"),
        ("part two", "2"),
        ("part three", "3"),
        ("part 1", "1"),
        ("part 2", "2"),
        ("part 3", "3"),
        ("part i)", "1)"),
        ("part ii)", "2)"),
    ] {
        t = t.replace(a, b);
    }
    plex::norm(&t)
}

#[cfg(test)]
mod doctor_who_tmdb_tests {
    use crate::tmdb;
    use super::*;
    use std::path::PathBuf;

    fn season0() -> Vec<Episode> {
        let json = std::fs::read_to_string(
            PathBuf::from(env!("CARGO_MANIFEST_DIR")).join("tests/fixtures/tmdb/tv_57243_season_0.json"),
        )
        .unwrap();
        tmdb::parse_season(&json).unwrap()
    }

    fn scan() -> Vec<Row> {
        let root = PathBuf::from("/lib/Specials");
        let names = [
            "Doctor Who (2005) - S00E05 - The Infinite Quest (480p DVD).mkv",
            "Doctor Who (2005) - S00E148 - The Husbands of River Song.mkv",
            "Doctor Who (2005) - S00E16 - The End of Time Part One.mkv",
            "Doctor Who (2005) - S00E83 - The Day of the Doctor (1080p BluRay).mkv",
            "Doctor.Who.2005.S00E163.Wild.Blue.Yonder.1080p.DSNP.WEB-DL.mkv",
            "Doctor.Who.2005.S13E00.The.Power.Of.The.Doctor.1080p.mkv",
            "Doctor.Who.The.Time.Of.The.Doctor.2013.1080p.BluRay.x264.mkv",
        ];
        plex::analyze_files_mode(&root, &names.iter().map(|n| root.join(n)).collect::<Vec<_>>(), plex::PlexMode::FullSort)
    }

    fn row<'a>(rows: &'a [Row], needle: &str) -> &'a Row {
        rows.iter().find(|r| r.source.to_string_lossy().contains(needle)).unwrap()
    }

    #[test]
    fn season0_fixture_matches_specials_by_title() {
        let mut rows = scan();
        assert!(needed_episode_seasons(&rows, "Doctor Who", Some(2005), Some(57243)).contains(&0));
        check_specials_with_tmdb(&mut rows, "Doctor Who", Some(2005), Some(57243), &season0());
        let t = row(&rows, "The.Time.Of.The.Doctor");
        assert_eq!((t.analysis.season, t.analysis.episode), (Some(0), Some(84)));
        assert!(t.analysis.confidence < Confidence::High, "suggest and preview only");
        let p = row(&rows, "S13E00");
        assert_eq!((p.analysis.season, p.analysis.episode), (Some(0), Some(199)));
        // matching numbers stay quiet
        assert!(!row(&rows, "S00E05").analysis.notes.iter().any(|n| n.starts_with("TMDB season 0")));
        assert!(!row(&rows, "S00E83").analysis.notes.iter().any(|n| n.starts_with("TMDB season 0")));
        // "Part One" matches TMDB "The End of Time (1)"
        assert!(!row(&rows, "S00E16").analysis.notes.iter().any(|n| n.starts_with("TMDB season 0")), "{:?}", row(&rows, "S00E16").analysis.notes);
    }

    #[test]
    fn season0_mismatch_is_shown_and_not_changed() {
        let mut rows = scan();
        check_specials_with_tmdb(&mut rows, "Doctor Who", Some(2005), Some(57243), &season0());
        let h = row(&rows, "S00E148");
        assert_eq!(h.analysis.episode, Some(148), "proposed number not changed silently");
        assert!(
            h.analysis.notes.iter().any(|n| n.contains("s00e137") && n.contains("s00e148")),
            "{:?}",
            h.analysis.notes
        );
        let w = row(&rows, "S00E163");
        assert_eq!(w.analysis.episode, Some(163));
        assert!(w.analysis.notes.iter().any(|n| n.contains("Series 2 Outtakes")), "{:?}", w.analysis.notes);
    }
}

// ---------------------------------------------------------------------------
// 3.1.17: blind files (DVD rips such as "VIDEO TS-1.mp4"): assign files to
// the episodes of one TMDB season in natural file-name order.
// ---------------------------------------------------------------------------

/// Compare names the way a person reads them: digit runs as numbers, so
/// "VIDEO TS-2" < "VIDEO TS-11". Case is ignored.
pub fn natural_cmp(a: &str, b: &str) -> std::cmp::Ordering {
    let (a, b) = (a.to_lowercase(), b.to_lowercase());
    let (mut x, mut y) = (a.chars().peekable(), b.chars().peekable());
    loop {
        match (x.peek().copied(), y.peek().copied()) {
            (None, None) => return std::cmp::Ordering::Equal,
            (None, Some(_)) => return std::cmp::Ordering::Less,
            (Some(_), None) => return std::cmp::Ordering::Greater,
            (Some(ca), Some(cb)) if ca.is_ascii_digit() && cb.is_ascii_digit() => {
                let mut na = String::new();
                while let Some(c) = x.peek().copied().filter(|c| c.is_ascii_digit()) {
                    na.push(c);
                    x.next();
                }
                let mut nb = String::new();
                while let Some(c) = y.peek().copied().filter(|c| c.is_ascii_digit()) {
                    nb.push(c);
                    y.next();
                }
                let (ta, tb) = (na.trim_start_matches('0'), nb.trim_start_matches('0'));
                let ord = ta.len().cmp(&tb.len()).then_with(|| ta.cmp(tb)).then_with(|| na.len().cmp(&nb.len()));
                if ord != std::cmp::Ordering::Equal {
                    return ord;
                }
            }
            (Some(ca), Some(cb)) => {
                x.next();
                y.next();
                if ca != cb {
                    return ca.cmp(&cb);
                }
            }
        }
    }
}

/// Rows `files` (video rows) in natural order of their file names.
pub fn natural_order(rows: &[Row], files: &[usize]) -> Vec<usize> {
    let name = |i: usize| rows[i].source.file_name().map(|n| n.to_string_lossy().into_owned()).unwrap_or_default();
    let mut v: Vec<usize> = files.iter().copied().filter(|&i| i < rows.len() && rows[i].subtitle_of.is_none()).collect();
    v.sort_by(|&a, &b| natural_cmp(&name(a), &name(b)).then_with(|| rows[a].source.cmp(&rows[b].source)));
    v
}

/// A match set that pairs `ordered` files (already in the wanted order)
/// with the season's episodes, starting at episode number `start`.
/// Files beyond the last episode get no TMDB entry.
pub fn assign_in_order(
    rows: &[Row],
    ordered: &[usize],
    d: &TvDetails,
    episodes: &[Episode],
    season: u32,
    start: u32,
) -> MatchSet {
    let _ = rows;
    let targets: Vec<Target> = episodes.iter().cloned().map(Target::Episode).collect();
    let pairs = ordered
        .iter()
        .enumerate()
        .map(|(k, &row)| {
            let want = start + k as u32;
            let t = targets
                .iter()
                .position(|t| matches!(t, Target::Episode(e) if e.season == season && e.episode == want));
            Pair { row, target: t, include: true }
        })
        .collect();
    MatchSet { kind: GroupKind::Show, tmdb_id: d.id, title: d.name.clone(), year: d.year, targets, pairs }
}

/// Warning when the ticked files do not fill the season from `start`.
pub fn count_warning(set: &MatchSet, start: u32) -> Option<String> {
    let files = set.pairs.iter().filter(|p| p.include).count();
    let eps = set
        .targets
        .iter()
        .filter(|t| matches!(t, Target::Episode(e) if e.episode >= start))
        .count();
    if files == eps {
        return None;
    }
    Some(if files > eps {
        format!(
            "{files} files but only {eps} episodes from episode {start}: DVD rips often have a play-all title or extras. Untick those files, or give them another episode."
        )
    } else {
        format!("{files} files for {eps} episodes from episode {start}: some episodes have no file.")
    })
}

/// Move the file at position `pos` in the assignment one step up or down
/// (changes the file order; the episodes stay in order).
pub fn move_file(ordered: &mut Vec<usize>, pos: usize, down: bool) {
    if pos >= ordered.len() {
        return;
    }
    let to = if down { pos + 1 } else { pos.wrapping_sub(1) };
    if to < ordered.len() {
        ordered.swap(pos, to);
    }
}

/// Before a manual TV assignment is written: the chosen files become
/// episodes, so [`apply`] accepts them.
pub fn prepare_tv_rows(rows: &mut [Row], files: &[usize]) {
    for &i in files {
        if let Some(r) = rows.get_mut(i)
            && r.subtitle_of.is_none()
            && r.analysis.kind != Kind::Skip
        {
            r.analysis.kind = Kind::Episode;
            r.analysis.extra = None;
        }
    }
}

/// Before a manual movie assignment: the chosen files become movies.
pub fn prepare_movie_rows(rows: &mut [Row], files: &[usize]) {
    for &i in files {
        if let Some(r) = rows.get_mut(i)
            && r.subtitle_of.is_none()
            && r.analysis.kind != Kind::Skip
        {
            r.analysis.kind = Kind::Movie;
        }
    }
}

/// Movie match for blind files: every chosen file is the movie (parts of
/// one film), not only the longest one.
pub fn movie_for_files(rows: &[Row], files: &[usize], d: &crate::tmdb::MovieDetails) -> MatchSet {
    let _ = rows;
    let targets = vec![Target::Movie { title: d.title.clone(), year: d.year, runtime: d.runtime }];
    let pairs = files
        .iter()
        .copied()
        .filter(|&i| rows.get(i).is_some_and(|r| r.subtitle_of.is_none()))
        .map(|row| Pair { row, target: Some(0), include: true })
        .collect();
    MatchSet { kind: GroupKind::Movie, tmdb_id: d.id, title: d.title.clone(), year: d.year, targets, pairs }
}

#[cfg(test)]
mod assign_317_tests {
    use super::*;
    use crate::plex::{analyze_files_mode, PlexMode};
    use std::path::PathBuf;

    fn dvd_rows(n: &[u32]) -> (tempfile::TempDir, Vec<Row>) {
        let d = tempfile::tempdir().unwrap();
        for k in n {
            std::fs::write(d.path().join(format!("VIDEO TS-{k}.mp4")), b"").unwrap();
        }
        let mut files: Vec<PathBuf> = std::fs::read_dir(d.path()).unwrap().map(|e| e.unwrap().path()).collect();
        files.sort();
        let rows = analyze_files_mode(d.path(), &files, PlexMode::RenameOnly);
        (d, rows)
    }

    fn show() -> (TvDetails, Vec<Episode>) {
        let d = TvDetails { id: 100, name: "Test Show".into(), year: Some(2005), seasons: vec![(1, 4), (2, 4)] };
        let eps = (1..=4)
            .map(|e| Episode { season: 2, episode: e, name: format!("Ep {e}"), runtime: Some(42) })
            .collect();
        (d, eps)
    }

    fn name(r: &Row) -> String {
        r.source.file_name().unwrap().to_string_lossy().into_owned()
    }

    #[test]
    fn natural_order_puts_2_before_11() {
        assert_eq!(natural_cmp("VIDEO TS-2.mp4", "VIDEO TS-11.mp4"), std::cmp::Ordering::Less);
        assert_eq!(natural_cmp("a10", "a10"), std::cmp::Ordering::Equal);
        assert_eq!(natural_cmp("video ts-9", "VIDEO TS-10"), std::cmp::Ordering::Less);
        let (_d, rows) = dvd_rows(&[1, 2, 3, 10, 11, 12]);
        let all: Vec<usize> = (0..rows.len()).collect();
        let order: Vec<String> = natural_order(&rows, &all).iter().map(|&i| name(&rows[i])).collect();
        assert_eq!(order, ["VIDEO TS-1.mp4", "VIDEO TS-2.mp4", "VIDEO TS-3.mp4", "VIDEO TS-10.mp4", "VIDEO TS-11.mp4", "VIDEO TS-12.mp4"]);
    }

    #[test]
    fn assign_in_order_pairs_files_with_season_episodes_and_applies() {
        let (_d, mut rows) = dvd_rows(&[1, 2, 3, 4]);
        assert!(rows.iter().all(|r| r.analysis.kind == Kind::Movie), "blind files are detected as movies");
        let all: Vec<usize> = (0..rows.len()).collect();
        let ordered = natural_order(&rows, &all);
        let (d, eps) = show();
        let set = assign_in_order(&rows, &ordered, &d, &eps, 2, 1);
        assert_eq!(count_warning(&set, 1), None, "4 files, 4 episodes");
        prepare_tv_rows(&mut rows, &ordered);
        let changed = apply(&mut rows, &set, false);
        assert_eq!(changed.len(), 4);
        for (k, &i) in ordered.iter().enumerate() {
            assert_eq!(rows[i].analysis.kind, Kind::Episode);
            assert_eq!(rows[i].analysis.season, Some(2));
            assert_eq!(rows[i].analysis.episode, Some(k as u32 + 1));
            assert_eq!(rows[i].analysis.episode_title.as_deref(), Some(format!("Ep {}", k + 1).as_str()));
            assert_eq!(rows[i].analysis.title, "Test Show");
        }
    }

    #[test]
    fn start_episode_untick_shift_and_count_warning() {
        let (_d, rows) = dvd_rows(&[1, 2, 11]);
        let all: Vec<usize> = (0..rows.len()).collect();
        let mut ordered = natural_order(&rows, &all);
        let (d, eps) = show();
        let set = assign_in_order(&rows, &ordered, &d, &eps, 2, 3);
        let got: Vec<Option<u32>> = set
            .pairs
            .iter()
            .map(|p| p.target.and_then(|t| match &set.targets[t] { Target::Episode(e) => Some(e.episode), _ => None }))
            .collect();
        assert_eq!(got, [Some(3), Some(4), None]);
        assert!(count_warning(&set, 3).unwrap().contains("3 files but only 2 episodes"));
        // shift: move the last file up
        move_file(&mut ordered, 2, false);
        assert_eq!(name(&rows[ordered[1]]), "VIDEO TS-11.mp4");
        let mut set = assign_in_order(&rows, &ordered, &d, &eps, 2, 1);
        set.toggle(2);
        assert!(!set.pairs[2].include);
        assert!(count_warning(&set, 1).unwrap().contains("2 files for 4 episodes"));
    }

    #[test]
    fn movie_assignment_names_every_chosen_file() {
        let (_d, mut rows) = dvd_rows(&[1, 2]);
        let all: Vec<usize> = (0..rows.len()).collect();
        let md = crate::tmdb::MovieDetails { id: 7, title: "Some Film".into(), year: Some(1999), runtime: Some(100), videos: vec![] };
        let set = movie_for_files(&rows, &all, &md);
        assert_eq!(set.pairs.len(), 2);
        prepare_movie_rows(&mut rows, &all);
        let changed = apply(&mut rows, &set, false);
        assert_eq!(changed.len(), 2);
        assert!(rows.iter().all(|r| r.analysis.kind == Kind::Movie && r.analysis.title == "Some Film" && r.analysis.year == Some(1999)));
    }
}

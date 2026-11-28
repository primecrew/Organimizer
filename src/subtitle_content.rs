//! Inspect subtitle file text when the file name has no SDH / forced flag:
//! count cues, count sound-description cues, and classify SDH.
//!
//! The file is read at most [`SUBTITLE_READ_MAX`] bytes. Encoding is
//! accepted as UTF-8 (with or without BOM), UTF-16 LE/BE (BOM or a
//! NUL-heavy guess), or Windows-1252 as a last resort.

use std::fs::File;
use std::io::Read;
use std::path::Path;

/// Cap on how much of a subtitle file we read (2 MiB).
pub const SUBTITLE_READ_MAX: u64 = 2 * 1024 * 1024;
/// A track is SDH only when it has at least this many sound-description cues.
pub const SDH_MIN_CUES: usize = 10;
/// …and those cues are at least this percentage of all cues.
pub const SDH_MIN_PERCENT: usize = 3;
/// A same-language sibling is forced when it has fewer than this percentage
/// of the longest sibling's cue count.
pub const FORCED_MAX_PERCENT: usize = 25;

/// Cue counts from a subtitle file (or from its decoded text).
#[derive(Debug, Clone, PartialEq, Eq, Default)]
pub struct SubtitleContent {
    pub cues: usize,
    pub sdh_cues: usize,
}

impl SubtitleContent {
    /// Enough sound-description cues to treat the file as SDH.
    pub fn is_sdh(&self) -> bool {
        self.sdh_cues >= SDH_MIN_CUES
            && self.cues > 0
            && self.sdh_cues.saturating_mul(100) >= self.cues.saturating_mul(SDH_MIN_PERCENT)
    }

    /// Far fewer cues than the longest same-language sibling (`< 25%`).
    pub fn is_forced_vs(&self, largest_sibling_cues: usize) -> bool {
        largest_sibling_cues > 0
            && self.cues.saturating_mul(100) < largest_sibling_cues.saturating_mul(FORCED_MAX_PERCENT)
    }
}

/// Read and classify a subtitle file. `None` if the path cannot be read.
pub fn read_subtitle_file(path: &Path) -> Option<SubtitleContent> {
    let ext = path.extension()?.to_string_lossy().to_ascii_lowercase();
    let mut file = File::open(path).ok()?;
    let mut buf = Vec::new();
    file.take(SUBTITLE_READ_MAX).read_to_end(&mut buf).ok()?;
    let text = decode_subtitle_bytes(&buf);
    Some(analyze_subtitle_text(&text, &ext))
}

/// Decode subtitle bytes: UTF-8 BOM, UTF-16 BOM, UTF-8, UTF-16 (guessed),
/// or Windows-1252.
pub fn decode_subtitle_bytes(bytes: &[u8]) -> String {
    if bytes.starts_with(&[0xEF, 0xBB, 0xBF]) {
        return String::from_utf8_lossy(&bytes[3..]).into_owned();
    }
    if bytes.starts_with(&[0xFF, 0xFE]) {
        return decode_utf16(&bytes[2..], false);
    }
    if bytes.starts_with(&[0xFE, 0xFF]) {
        return decode_utf16(&bytes[2..], true);
    }
    if let Ok(s) = std::str::from_utf8(bytes) {
        return s.to_string();
    }
    if looks_like_utf16(bytes, false) {
        return decode_utf16(bytes, false);
    }
    if looks_like_utf16(bytes, true) {
        return decode_utf16(bytes, true);
    }
    decode_cp1252(bytes)
}

fn decode_utf16(bytes: &[u8], big_endian: bool) -> String {
    let mut units = Vec::with_capacity(bytes.len() / 2);
    let mut i = 0;
    while i + 1 < bytes.len() {
        let u = if big_endian {
            u16::from_be_bytes([bytes[i], bytes[i + 1]])
        } else {
            u16::from_le_bytes([bytes[i], bytes[i + 1]])
        };
        units.push(u);
        i += 2;
    }
    String::from_utf16_lossy(&units)
}

fn looks_like_utf16(bytes: &[u8], big_endian: bool) -> bool {
    if bytes.len() < 8 {
        return false;
    }
    let nuls = bytes.chunks_exact(2).filter(|c| c[if big_endian { 0 } else { 1 }] == 0).count();
    nuls * 10 >= (bytes.len() / 2) * 3
}

fn decode_cp1252(bytes: &[u8]) -> String {
    const C1: [char; 32] = [
        '\u{20AC}', '\u{0081}', '\u{201A}', '\u{0192}', '\u{201E}', '\u{2026}', '\u{2020}', '\u{2021}', '\u{02C6}',
        '\u{2030}', '\u{0160}', '\u{2039}', '\u{0152}', '\u{008D}', '\u{017D}', '\u{008F}', '\u{0090}', '\u{2018}',
        '\u{2019}', '\u{201C}', '\u{201D}', '\u{2022}', '\u{2013}', '\u{2014}', '\u{02DC}', '\u{2122}', '\u{0161}',
        '\u{203A}', '\u{0153}', '\u{009D}', '\u{017E}', '\u{0178}',
    ];
    bytes
        .iter()
        .map(|&b| {
            if b < 0x80 {
                b as char
            } else if b < 0xA0 {
                C1[(b - 0x80) as usize]
            } else {
                char::from_u32(b as u32).unwrap_or('\u{FFFD}')
            }
        })
        .collect()
}

/// Parse cues from already-decoded text. `ext` is the lower-case extension
/// without a dot (`srt`, `vtt`, `ass`, `ssa`). Other extensions use the
/// SRT/VTT timing-line rules when they apply.
pub fn analyze_subtitle_text(text: &str, ext: &str) -> SubtitleContent {
    let bodies = match ext {
        "ass" | "ssa" => ass_cues(text),
        "vtt" => vtt_cues(text),
        _ => srt_cues(text),
    };
    let sdh_cues = bodies.iter().filter(|b| is_sdh_cue(b)).count();
    SubtitleContent { cues: bodies.len(), sdh_cues }
}

/// A cue is a sound description when it has `[…]` or letter-starting `(…)`
/// (years like `(1995)` do not count) or a music note (♪/♫/♬).
pub fn is_sdh_cue(text: &str) -> bool {
    if text.contains('♪') || text.contains('♫') || text.contains('♬') {
        return true;
    }
    if spans_have_letter(text, '[', ']') {
        return true;
    }
    if paren_sound_descriptions(text) {
        return true;
    }
    false
}

fn spans_have_letter(text: &str, open: char, close: char) -> bool {
    let mut rest = text;
    while let Some(start) = rest.find(open) {
        let after = &rest[start + open.len_utf8()..];
        match after.find(close) {
            Some(end) => {
                let inner = &after[..end];
                if inner.chars().any(|c| c.is_alphabetic()) {
                    return true;
                }
                rest = &after[end + close.len_utf8()..];
            }
            None => break,
        }
    }
    false
}

fn paren_sound_descriptions(text: &str) -> bool {
    let mut rest = text;
    while let Some(start) = rest.find('(') {
        let after = &rest[start + 1..];
        match after.find(')') {
            Some(end) => {
                let inner = after[..end].trim();
                if !is_year(inner) && inner.chars().any(|c| c.is_alphabetic()) {
                    return true;
                }
                rest = &after[end + 1..];
            }
            None => break,
        }
    }
    false
}

fn is_year(s: &str) -> bool {
    s.len() == 4 && s.bytes().all(|b| b.is_ascii_digit()) && (s.starts_with("19") || s.starts_with("20"))
}

fn normalize_newlines(text: &str) -> String {
    text.replace("\r\n", "\n").replace('\r', "\n")
}

fn srt_cues(text: &str) -> Vec<String> {
    timing_cues(&normalize_newlines(text), false)
}

fn vtt_cues(text: &str) -> Vec<String> {
    timing_cues(&normalize_newlines(text), true)
}

/// Split on blank lines; a block is a cue when it has a `-->` timing line.
fn timing_cues(text: &str, skip_vtt_headers: bool) -> Vec<String> {
    let mut cues = Vec::new();
    for block in text.split("\n\n") {
        let block = block.trim();
        if block.is_empty() {
            continue;
        }
        if skip_vtt_headers {
            let first = block.lines().next().unwrap_or("");
            let head = first.trim();
            if head.eq_ignore_ascii_case("WEBVTT")
                || head.starts_with("WEBVTT")
                || head.starts_with("NOTE")
                || head.eq_ignore_ascii_case("STYLE")
                || head.eq_ignore_ascii_case("REGION")
            {
                continue;
            }
        }
        let mut lines = block.lines();
        let mut found = false;
        for line in lines.by_ref() {
            if line.contains("-->") {
                found = true;
                break;
            }
        }
        if !found {
            continue;
        }
        let body: String = lines.map(str::trim).filter(|l| !l.is_empty()).collect::<Vec<_>>().join("\n");
        if !body.is_empty() {
            cues.push(body);
        }
    }
    cues
}

fn ass_cues(text: &str) -> Vec<String> {
    let mut cues = Vec::new();
    for line in normalize_newlines(text).lines() {
        let trimmed = line.trim();
        let rest = if let Some(r) = stripped_prefix_ci(trimmed, "Dialogue:") {
            r
        } else {
            continue;
        };
        let Some(text) = after_nth_comma(rest, 9) else {
            continue;
        };
        let body = strip_ass_tags(text);
        if !body.is_empty() {
            cues.push(body);
        }
    }
    cues
}

fn stripped_prefix_ci<'a>(s: &'a str, prefix: &str) -> Option<&'a str> {
    if s.len() >= prefix.len() && s.as_bytes()[..prefix.len()].eq_ignore_ascii_case(prefix.as_bytes()) {
        Some(&s[prefix.len()..])
    } else {
        None
    }
}

fn after_nth_comma(s: &str, n: usize) -> Option<&str> {
    let mut seen = 0;
    for (i, c) in s.char_indices() {
        if c == ',' {
            seen += 1;
            if seen == n {
                return Some(&s[i + 1..]);
            }
        }
    }
    None
}

fn strip_ass_tags(text: &str) -> String {
    let mut out = String::with_capacity(text.len());
    let mut chars = text.chars().peekable();
    while let Some(c) = chars.next() {
        if c == '{' {
            for d in chars.by_ref() {
                if d == '}' {
                    break;
                }
            }
            continue;
        }
        if c == '\\' {
            if let Some(&n) = chars.peek() {
                if n == 'N' || n == 'n' || n == 'h' {
                    chars.next();
                    out.push(' ');
                    continue;
                }
            }
        }
        out.push(c);
    }
    out.split_whitespace().collect::<Vec<_>>().join(" ").trim().to_string()
}

#[cfg(test)]
mod tests {
    use super::*;

    fn srt(bodies: &[&str]) -> String {
        bodies
            .iter()
            .enumerate()
            .map(|(i, t)| format!("{}\n00:00:{:02},000 --> 00:00:{:02},400\n{t}\n\n", i + 1, i % 50, i % 50))
            .collect()
    }

    fn many(dialogue: &str, n: usize) -> Vec<String> {
        vec![dialogue.to_string(); n]
    }

    #[test]
    fn plain_dialogue_is_not_sdh() {
        let bodies: Vec<String> = many("Hello, boys.", 584);
        let refs: Vec<&str> = bodies.iter().map(String::as_str).collect();
        let st = analyze_subtitle_text(&srt(&refs), "srt");
        assert_eq!(st, SubtitleContent { cues: 584, sdh_cues: 0 });
        assert!(!st.is_sdh());
    }

    #[test]
    fn user_like_sdh_pack_is_detected() {
        // Matches the user's 4_English.srt stats: 619 cues, 59 with [..].
        let mut bodies: Vec<String> = many("Hello, boys.", 560);
        let sounds = [
            "[Chattering and laughter over intercom]",
            "Woman [over intercom]:",
            "- [Mouths] Boys?",
            "[Explosion over intercom]",
            "[Sighs]",
        ];
        for i in 0..59 {
            bodies.push(sounds[i % sounds.len()].to_string());
        }
        let refs: Vec<&str> = bodies.iter().map(String::as_str).collect();
        let st = analyze_subtitle_text(&srt(&refs), "srt");
        assert_eq!(st.cues, 619);
        assert_eq!(st.sdh_cues, 59);
        assert!(st.is_sdh());
        assert!((st.sdh_cues as f64) / (st.cues as f64) > 0.09);
    }

    #[test]
    fn sdh_needs_both_count_and_percentage() {
        let nine: Vec<String> = many("[laughter]", 9);
        let refs: Vec<&str> = nine.iter().map(String::as_str).collect();
        let st = analyze_subtitle_text(&srt(&refs), "srt");
        assert_eq!(st.sdh_cues, 9);
        assert!(!st.is_sdh(), "9 sound cues is below the floor of 10");

        // 10 of 400 = 2.5% — not enough.
        let mut bodies = many("Hello.", 390);
        bodies.extend(many("[door closes]", 10));
        let refs: Vec<&str> = bodies.iter().map(String::as_str).collect();
        let st = analyze_subtitle_text(&srt(&refs), "srt");
        assert_eq!(st.sdh_cues, 10);
        assert!(!st.is_sdh());

        // 10 of 333 ≈ 3.00% — just enough.
        let mut bodies = many("Hello.", 323);
        bodies.extend(many("[door closes]", 10));
        let refs: Vec<&str> = bodies.iter().map(String::as_str).collect();
        let st = analyze_subtitle_text(&srt(&refs), "srt");
        assert_eq!(st, SubtitleContent { cues: 333, sdh_cues: 10 });
        assert!(st.is_sdh());
    }

    #[test]
    fn years_in_parens_are_not_sound_cues() {
        let st = analyze_subtitle_text(&srt(&["Born in (1995), not long after (2001)."]), "srt");
        assert_eq!(st, SubtitleContent { cues: 1, sdh_cues: 0 });
        assert!(!is_sdh_cue("Born in (1995)."));
        assert!(is_sdh_cue("(sighs)"));
        assert!(is_sdh_cue("♪ a tune ♪"));
        assert!(is_sdh_cue("Woman [over intercom]: Hello"));
    }

    #[test]
    fn forced_is_a_much_smaller_sibling() {
        let small = SubtitleContent { cues: 40, sdh_cues: 0 };
        let large = SubtitleContent { cues: 619, sdh_cues: 59 };
        let plain = SubtitleContent { cues: 584, sdh_cues: 0 };
        assert!(small.is_forced_vs(large.cues));
        assert!(!plain.is_forced_vs(large.cues));
        assert!(!large.is_forced_vs(large.cues));
        assert!(!small.is_forced_vs(0));
    }

    #[test]
    fn decodes_utf8_bom_utf16_and_cp1252() {
        let text = "1\n00:00:00,000 --> 00:00:01,000\n[laughter]\n";
        let mut utf8_bom = vec![0xEF, 0xBB, 0xBF];
        utf8_bom.extend(text.as_bytes());
        assert_eq!(analyze_subtitle_text(&decode_subtitle_bytes(&utf8_bom), "srt").sdh_cues, 1);

        let mut utf16le = vec![0xFF, 0xFE];
        for c in text.encode_utf16() {
            utf16le.extend(c.to_le_bytes());
        }
        assert_eq!(analyze_subtitle_text(&decode_subtitle_bytes(&utf16le), "srt").sdh_cues, 1);

        let mut utf16be = vec![0xFE, 0xFF];
        for c in text.encode_utf16() {
            utf16be.extend(c.to_be_bytes());
        }
        assert_eq!(analyze_subtitle_text(&decode_subtitle_bytes(&utf16be), "srt").sdh_cues, 1);

        // "café [sighs]" in cp1252 (é = 0xE9) — not valid UTF-8.
        let mut cp = b"1\n00:00:00,000 --> 00:00:01,000\ncaf".to_vec();
        cp.push(0xE9);
        cp.extend(b" [sighs]\n");
        let decoded = decode_subtitle_bytes(&cp);
        assert!(decoded.contains("café"), "{decoded:?}");
        assert_eq!(analyze_subtitle_text(&decoded, "srt").sdh_cues, 1);
    }

    #[test]
    fn vtt_and_ass_cues_are_counted() {
        let vtt = "WEBVTT\n\nNOTE comment\n\n00:00:01.000 --> 00:00:02.000\nHello\n\n00:00:03.000 --> 00:00:04.000\n[door slams]\n";
        let st = analyze_subtitle_text(vtt, "vtt");
        assert_eq!(st, SubtitleContent { cues: 2, sdh_cues: 1 });

        let ass = "[Events]\nFormat: Layer,Start,End,Style,Name,MarginL,MarginR,MarginV,Effect,Text\n\
Dialogue: 0,0:00:01.00,0:00:02.00,Default,,0,0,0,,Hello boys\n\
Dialogue: 0,0:00:02.00,0:00:03.00,Default,,0,0,0,,{\\i1}[laughter]{\\i0}\\NNext line\n";
        let st = analyze_subtitle_text(ass, "ass");
        assert_eq!(st.cues, 2);
        assert_eq!(st.sdh_cues, 1);
        assert!(is_sdh_cue(&ass_cues(ass)[1]));
    }

    #[test]
    fn read_cap_and_missing_file() {
        assert!(read_subtitle_file(Path::new("/no/such/file.srt")).is_none());
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("a.srt");
        std::fs::write(&p, srt(&["Hello.", "[sighs]"])).unwrap();
        let st = read_subtitle_file(&p).unwrap();
        assert_eq!(st, SubtitleContent { cues: 2, sdh_cues: 1 });
    }
}

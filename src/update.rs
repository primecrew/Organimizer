//! Check GitHub for a newer Organimizer and apply an in-place update.
//!
//! The automatic check (when enabled) runs at most once a day in the
//! background and fails silently. Help › Check for updates… always reports
//! the result. Nothing is installed until the user clicks **Update now**.
//!
//! A published release is used only when its tag is a stable semver (`v3.0.9`
//! style) *newer* than this build, it is not a draft or prerelease, and it
//! ships the official `Organimizer-vX.Y.Z-setup.exe`, `-win64.zip` and
//! `SHA256SUMS` assets. An older tag (for example PhotoSorter `v2.0.5`) or a
//! different product name never triggers a downgrade.
//!
//! Checksums from the release's SHA256SUMS asset are verified before the
//! setup is run or the portable exe is swapped. The installer is started
//! only as the verified official `setup.exe` (`/S /D=<current dir>`). The
//! portable path extracts known shipped files beside the exe, renaming the
//! running `Organimizer.exe` to `Organimizer.exe.old` (cleaned up on the
//! next launch). `Organimizer.ini` and other user files are never deleted.

use sha2::{Digest, Sha256};
use std::collections::HashMap;
use std::path::{Path, PathBuf};

use crate::about;
use crate::settings::{INSTALLED_MARKER, PORTABLE_MARKER};

/// GitHub "latest release" API (unauthenticated).
pub const LATEST_RELEASE_URL: &str = "https://api.github.com/repos/primecrew/Organimizer/releases/latest";
/// Required by GitHub; also identifies this client.
pub const USER_AGENT: &str =
    concat!("Organimizer/", env!("CARGO_PKG_VERSION"), " (+https://github.com/primecrew/Organimizer)");

/// Leftover from a portable swap; removed on the next start.
pub const OLD_EXE_NAME: &str = "Organimizer.exe.old";
pub const EXE_NAME: &str = "Organimizer.exe";

/// major.minor.patch, as in `v3.0.9`.
#[derive(Debug, Clone, Copy, PartialEq, Eq, PartialOrd, Ord)]
pub struct Version {
    pub major: u64,
    pub minor: u64,
    pub patch: u64,
}

impl Version {
    pub fn new(major: u64, minor: u64, patch: u64) -> Self {
        Version { major, minor, patch }
    }

    /// This build (`CARGO_PKG_VERSION`).
    pub fn current() -> Option<Self> {
        parse_tag(about::VERSION)
    }
}

impl std::fmt::Display for Version {
    fn fmt(&self, f: &mut std::fmt::Formatter<'_>) -> std::fmt::Result {
        write!(f, "{}.{}.{}", self.major, self.minor, self.patch)
    }
}

/// Parse a GitHub tag or a dotted version: `v3.0.9`, `3.0.9`. Pre-release
/// suffixes (`v3.0.9-rc1`) and other text are rejected.
pub fn parse_tag(tag: &str) -> Option<Version> {
    let t = tag.trim().trim_start_matches(['v', 'V']);
    let mut parts = t.split('.');
    let major = parts.next()?.parse().ok()?;
    let minor = parts.next()?.parse().ok()?;
    let patch = parts.next()?.parse().ok()?;
    if parts.next().is_some() {
        return None;
    }
    Some(Version { major, minor, patch })
}

/// True when `remote` is a newer stable version than `current`.
pub fn is_newer(remote: Version, current: Version) -> bool {
    remote > current
}

/// How this copy was installed. The marker files written by setup / the
/// portable zip are the same ones [`settings::choose_ini_path`] uses.
#[derive(Debug, Clone, Copy, PartialEq, Eq)]
pub enum InstallKind {
    /// `Organimizer.installed` beside the exe (setup). Settings live in AppData.
    Installed,
    /// Portable zip (or a copy with `Organimizer.portable`). Settings live next to the exe.
    Portable,
}

/// Detect setup vs portable from the folder that holds `Organimizer.exe`.
/// A portable marker wins; otherwise an installed marker means setup;
/// everything else is treated as portable (a zip, or a hand-copied exe).
pub fn install_kind(exe_dir: &Path) -> InstallKind {
    if is_regular_file(&exe_dir.join(PORTABLE_MARKER)) {
        return InstallKind::Portable;
    }
    if is_regular_file(&exe_dir.join(INSTALLED_MARKER)) {
        return InstallKind::Installed;
    }
    InstallKind::Portable
}

/// True when the installed copy lives under Program Files (all-users).
pub fn is_all_users_install(exe_dir: &Path) -> bool {
    let s = exe_dir.to_string_lossy();
    let lower = s.to_ascii_lowercase();
    lower.contains("program files")
}

fn is_regular_file(p: &Path) -> bool {
    std::fs::symlink_metadata(p).map(|m| m.is_file()).unwrap_or(false)
}

/// A usable GitHub release and the official assets we know how to install.
#[derive(Debug, Clone, PartialEq, Eq)]
pub struct Release {
    pub tag: String,
    pub version: Version,
    pub name: String,
    pub body: String,
    pub draft: bool,
    pub prerelease: bool,
    pub setup_name: Option<String>,
    pub setup_url: Option<String>,
    pub zip_name: Option<String>,
    pub zip_url: Option<String>,
    pub sums_name: Option<String>,
    pub sums_url: Option<String>,
}

impl Release {
    pub fn has_install_assets(&self) -> bool {
        self.sums_url.is_some()
            && ((self.setup_url.is_some() && self.setup_name.is_some())
                || (self.zip_url.is_some() && self.zip_name.is_some()))
    }

    /// Short notes for the dialog (blank line collapsed, trimmed).
    pub fn notes_preview(&self) -> String {
        let t = self.body.replace('\r', "");
        let mut out = String::new();
        let mut blank = false;
        for line in t.lines() {
            if line.trim().is_empty() {
                if !out.is_empty() {
                    blank = true;
                }
                continue;
            }
            if blank {
                out.push('\n');
                blank = false;
            }
            if !out.is_empty() {
                out.push('\n');
            }
            out.push_str(line.trim_end());
        }
        out
    }
}

/// Result of comparing a GitHub release to this build.
#[derive(Debug, Clone, PartialEq, Eq)]
pub enum CheckOutcome {
    /// No newer stable Organimizer release (includes older tags such as v2.0.5).
    UpToDate { current: Version, latest: Option<Version> },
    /// A newer stable release is available.
    Available(Release),
}

/// Parse the `/releases/latest` JSON body.
pub fn parse_latest_release(json: &str) -> Result<Release, String> {
    let v: serde_json::Value =
        serde_json::from_str(json).map_err(|e| format!("The GitHub reply was not valid JSON: {e}"))?;
    if let Some(msg) = v.get("message").and_then(|m| m.as_str()) {
        return Err(format!("GitHub: {msg}"));
    }
    let tag = v.get("tag_name").and_then(|t| t.as_str()).unwrap_or("").trim().to_string();
    let version = parse_tag(&tag).ok_or_else(|| {
        format!("The latest release tag “{tag}” is not a stable Organimizer version (expected v3.0.9 style).")
    })?;
    let draft = v.get("draft").and_then(|d| d.as_bool()).unwrap_or(false);
    let prerelease = v.get("prerelease").and_then(|d| d.as_bool()).unwrap_or(false);
    let name = v.get("name").and_then(|n| n.as_str()).unwrap_or(&tag).trim().to_string();
    let body = v.get("body").and_then(|b| b.as_str()).unwrap_or("").to_string();
    let mut rel = Release {
        tag,
        version,
        name,
        body,
        draft,
        prerelease,
        setup_name: None,
        setup_url: None,
        zip_name: None,
        zip_url: None,
        sums_name: None,
        sums_url: None,
    };
    if let Some(arr) = v.get("assets").and_then(|a| a.as_array()) {
        for a in arr {
            let n = a.get("name").and_then(|n| n.as_str()).unwrap_or("");
            let url = a.get("browser_download_url").and_then(|u| u.as_str()).unwrap_or("");
            if n.is_empty() || url.is_empty() {
                continue;
            }
            match classify_asset(n) {
                AssetKind::Setup => {
                    rel.setup_name = Some(n.to_string());
                    rel.setup_url = Some(url.to_string());
                }
                AssetKind::Zip => {
                    rel.zip_name = Some(n.to_string());
                    rel.zip_url = Some(url.to_string());
                }
                AssetKind::Sums => {
                    rel.sums_name = Some(n.to_string());
                    rel.sums_url = Some(url.to_string());
                }
                AssetKind::Other => {}
            }
        }
    }
    Ok(rel)
}

#[derive(Debug, Clone, Copy, PartialEq, Eq)]
enum AssetKind {
    Setup,
    Zip,
    Sums,
    Other,
}

/// Official Organimizer assets only (never PhotoSorter-*.exe, etc.).
fn classify_asset(name: &str) -> AssetKind {
    let lower = name.to_ascii_lowercase();
    if !lower.starts_with("organimizer-") && !lower.starts_with("organimizer") {
        // SHA256SUMS.txt without the product prefix is still accepted
        if lower.contains("sha256sums") {
            return AssetKind::Sums;
        }
        return AssetKind::Other;
    }
    if lower.contains("sha256sums") {
        return AssetKind::Sums;
    }
    if lower.ends_with("-setup.exe") || lower.ends_with("setup.exe") {
        return AssetKind::Setup;
    }
    if lower.ends_with("-win64.zip") || lower.ends_with(".zip") {
        return AssetKind::Zip;
    }
    AssetKind::Other
}

/// Compare a parsed release to this build. Drafts, prereleases, unparsable
/// tags and older versions are all "up to date" (never a downgrade).
pub fn evaluate_release(rel: Release, current: Version) -> CheckOutcome {
    if rel.draft || rel.prerelease || !is_newer(rel.version, current) {
        return CheckOutcome::UpToDate { current, latest: Some(rel.version) };
    }
    CheckOutcome::Available(rel)
}

/// Parse a GNU `sha256sum` file: `<hex>  filename` or `<hex> *filename`.
pub fn parse_sha256sums(text: &str) -> HashMap<String, String> {
    let mut out = HashMap::new();
    for line in text.lines() {
        let line = line.trim();
        if line.is_empty() || line.starts_with('#') {
            continue;
        }
        let (hex, name) = if let Some((h, n)) = line.split_once("  ") {
            (h, n)
        } else if let Some((h, n)) = line.split_once(" *") {
            (h, n)
        } else if let Some((h, n)) = line.split_once('\t') {
            (h, n)
        } else {
            continue;
        };
        let hex = hex.trim().to_ascii_lowercase();
        if !is_sha256_hex(&hex) {
            continue;
        }
        let name = name.trim().trim_start_matches('*').replace('\\', "/");
        if name.is_empty() {
            continue;
        }
        out.insert(name.clone(), hex.clone());
        if let Some(base) = name.rsplit('/').next() {
            if base != name {
                out.entry(base.to_string()).or_insert(hex);
            }
        }
    }
    out
}

fn is_sha256_hex(s: &str) -> bool {
    s.len() == 64 && s.chars().all(|c| c.is_ascii_hexdigit())
}

pub fn sha256_hex(data: &[u8]) -> String {
    let mut h = Sha256::new();
    h.update(data);
    h.finalize().iter().map(|b| format!("{b:02x}")).collect()
}

/// Verify `data` against the expected lowercase (or mixed-case) hex digest.
pub fn verify_sha256(data: &[u8], expected_hex: &str) -> Result<(), String> {
    let got = sha256_hex(data);
    let want = expected_hex.trim().to_ascii_lowercase();
    if !is_sha256_hex(&want) {
        return Err("The SHA-256 in SHA256SUMS is not a valid hex digest.".into());
    }
    if got != want {
        return Err(format!("SHA-256 mismatch: expected {want}, got {got}. The download was not used."));
    }
    Ok(())
}

/// Look up the digest for `file_name` (basename or the path as listed).
pub fn digest_for<'a>(sums: &'a HashMap<String, String>, file_name: &str) -> Option<&'a str> {
    let n = file_name.replace('\\', "/");
    sums.get(&n).map(String::as_str).or_else(|| n.rsplit('/').next().and_then(|b| sums.get(b).map(String::as_str)))
}

/// Today's local date as `YYYY-MM-DD`.
pub fn today_local() -> String {
    chrono::Local::now().format("%Y-%m-%d").to_string()
}

pub fn should_auto_check(enabled: bool, last_check: &str, today: &str) -> bool {
    enabled && last_check.trim() != today
}

/// Remove `Organimizer.exe.old` left by a previous portable update.
pub fn cleanup_previous_exe(exe_dir: &Path) -> bool {
    let p = exe_dir.join(OLD_EXE_NAME);
    if !is_regular_file(&p) {
        return false;
    }
    std::fs::remove_file(&p).is_ok()
}

/// Files from a portable zip that may replace copies next to the exe.
/// Anything else in the zip is ignored; user files in the folder stay.
fn is_shipped_portable_path(rel: &str) -> bool {
    let rel = rel.replace('\\', "/");
    let rel = rel.trim_start_matches("./");
    let lower = rel.to_ascii_lowercase();
    if lower.ends_with('/') || lower.is_empty() {
        return false;
    }
    // never overwrite settings, markers, undo logs, or leftover exe
    if lower == "organimizer.ini"
        || lower.ends_with("/organimizer.ini")
        || lower == "organimizer.ini.bak"
        || lower == "organimizer.portable"
        || lower == "organimizer.installed"
        || lower == "organimizer.exe.old"
        || lower.starts_with("organimizer-undo-")
        || lower.contains("/organimizer-undo-")
    {
        return false;
    }
    matches!(lower.as_str(), "organimizer.exe" | "readme.txt" | "license" | "copyright" | "third-party-notices.txt")
        || lower.starts_with("docs/")
}

/// Extract shipped files from a verified portable zip into `dest` (the
/// folder that already holds the running exe). The running exe is renamed
/// to `Organimizer.exe.old` first, then the new exe is written. User files
/// and `Organimizer.ini` are not deleted. Returns the path of the new exe.
pub fn apply_portable_zip(zip_bytes: &[u8], dest: &Path) -> Result<PathBuf, String> {
    let reader = std::io::Cursor::new(zip_bytes);
    let mut archive = zip::ZipArchive::new(reader).map_err(|e| format!("The zip could not be read: {e}"))?;
    // Collect entries first so we can swap the exe last.
    let mut entries: Vec<(String, usize)> = Vec::new();
    for i in 0..archive.len() {
        let f = archive.by_index(i).map_err(|e| format!("The zip could not be read: {e}"))?;
        if f.is_dir() {
            continue;
        }
        let name = f.name().replace('\\', "/");
        if !is_shipped_portable_path(&name) {
            continue;
        }
        entries.push((name, i));
    }
    if !entries.iter().any(|(n, _)| n.rsplit('/').next() == Some(EXE_NAME) || n.eq_ignore_ascii_case(EXE_NAME)) {
        return Err("The zip does not contain Organimizer.exe.".into());
    }

    let exe_path = dest.join(EXE_NAME);
    let old_path = dest.join(OLD_EXE_NAME);
    if exe_path.exists() {
        // drop a previous leftover so the rename can proceed
        let _ = std::fs::remove_file(&old_path);
        std::fs::rename(&exe_path, &old_path)
            .map_err(|e| format!("Could not set aside the current {EXE_NAME}: {e}"))?;
    }

    let mut wrote_exe = false;
    for (name, idx) in entries {
        let mut f = archive.by_index(idx).map_err(|e| format!("The zip could not be read: {e}"))?;
        let rel = name.trim_start_matches("./");
        let out = dest.join(Path::new(rel));
        if let Some(parent) = out.parent() {
            std::fs::create_dir_all(parent).map_err(|e| format!("Cannot create folder {}: {e}", parent.display()))?;
        }
        let mut w = std::fs::File::create(&out).map_err(|e| format!("Cannot write {}: {e}", out.display()))?;
        std::io::copy(&mut f, &mut w).map_err(|e| format!("Cannot write {}: {e}", out.display()))?;
        if rel.eq_ignore_ascii_case(EXE_NAME) || rel.rsplit('/').next() == Some(EXE_NAME) {
            wrote_exe = true;
        }
    }
    if !wrote_exe {
        // try to put the old exe back
        if old_path.exists() {
            let _ = std::fs::rename(&old_path, &exe_path);
        }
        return Err("The new Organimizer.exe could not be written.".into());
    }
    Ok(exe_path)
}

/// Command line for the verified official setup: `/S` and `/D=<dir>` last
/// (NSIS does not accept quotes around `/D=`). `/ALLUSERS` when the current
/// install is in Program Files.
pub fn setup_args(install_dir: &Path, all_users: bool) -> Vec<String> {
    let mut args = Vec::new();
    if all_users {
        args.push("/ALLUSERS".into());
    }
    args.push("/S".into());
    // NSIS: /D must be last and unquoted, even when the path has spaces.
    let dir = install_dir.to_string_lossy().trim_end_matches(['\\', '/']).to_string();
    args.push(format!("/D={dir}"));
    args
}

/// Start the verified official setup, then the caller should close the app
/// so the installer can replace the running exe (the silent installer waits).
#[cfg(windows)]
pub fn start_silent_setup(setup_exe: &Path, install_dir: &Path, all_users: bool) -> Result<(), String> {
    let args = setup_args(install_dir, all_users);
    let mut cmd = std::process::Command::new(setup_exe);
    cmd.args(&args);
    // still only launching the verified official setup; /ALLUSERS may prompt for elevation
    use std::os::windows::process::CommandExt;
    const CREATE_NO_WINDOW: u32 = 0x0800_0000;
    cmd.creation_flags(CREATE_NO_WINDOW);
    cmd.spawn().map_err(|e| format!("Could not start the installer: {e}"))?;
    Ok(())
}

#[cfg(not(windows))]
pub fn start_silent_setup(_setup_exe: &Path, _install_dir: &Path, _all_users: bool) -> Result<(), String> {
    Err("The installer can only be run on Windows.".into())
}

/// Relaunch `exe` and return; the caller should then exit.
pub fn restart_exe(exe: &Path) -> Result<(), String> {
    std::process::Command::new(exe).spawn().map_err(|e| format!("Could not start the new Organimizer: {e}"))?;
    Ok(())
}

// ---------------------------------------------------------------------------
// Network (optional `net` feature; the official build has it)
// ---------------------------------------------------------------------------

#[cfg(feature = "net")]
fn agent() -> ureq::Agent {
    ureq::AgentBuilder::new()
        .timeout_connect(std::time::Duration::from_secs(10))
        .timeout(std::time::Duration::from_secs(60))
        .user_agent(USER_AGENT)
        .build()
}

#[cfg(feature = "net")]
fn http_get(url: &str) -> Result<Vec<u8>, String> {
    let resp = agent()
        .get(url)
        .set("Accept", "application/vnd.github+json, application/octet-stream, */*")
        .call()
        .map_err(|e| format!("Could not reach GitHub: {e}"))?;
    if resp.status() == 404 {
        return Err("No GitHub release was found.".into());
    }
    if resp.status() < 200 || resp.status() >= 300 {
        return Err(format!("GitHub returned HTTP {}.", resp.status()));
    }
    let mut buf = Vec::new();
    resp.into_reader().read_to_end(&mut buf).map_err(|e| format!("The download was cut short: {e}"))?;
    Ok(buf)
}

#[cfg(feature = "net")]
pub fn fetch_latest_release() -> Result<Release, String> {
    let bytes = http_get(LATEST_RELEASE_URL)?;
    let text = String::from_utf8_lossy(&bytes);
    parse_latest_release(&text)
}

#[cfg(feature = "net")]
pub fn check_for_update() -> Result<CheckOutcome, String> {
    let current = Version::current().ok_or_else(|| "This build has no version number.".to_string())?;
    let rel = fetch_latest_release()?;
    Ok(evaluate_release(rel, current))
}

#[cfg(not(feature = "net"))]
pub fn check_for_update() -> Result<CheckOutcome, String> {
    Err("This build has no network support (update checks unavailable).".into())
}

#[cfg(feature = "net")]
pub fn download_url(url: &str) -> Result<Vec<u8>, String> {
    http_get(url)
}

#[cfg(not(feature = "net"))]
pub fn download_url(_url: &str) -> Result<Vec<u8>, String> {
    Err("This build has no network support (update checks unavailable).".into())
}

/// Download SHA256SUMS and the needed asset, verify the digest, then either
/// start the silent setup or extract the portable zip. `kind` selects the asset.
pub fn apply_verified_update(rel: &Release, kind: InstallKind, exe_dir: &Path) -> Result<ApplyResult, String> {
    let sums_url = rel.sums_url.as_deref().ok_or("This release has no SHA256SUMS asset.")?;
    let sums_bytes = download_url(sums_url)?;
    let sums_text = String::from_utf8_lossy(&sums_bytes);
    let sums = parse_sha256sums(&sums_text);
    if sums.is_empty() {
        return Err("The SHA256SUMS file from the release was empty or not understood.".into());
    }
    match kind {
        InstallKind::Installed => {
            let name = rel.setup_name.as_deref().ok_or("This release has no Organimizer setup.exe.")?;
            let url = rel.setup_url.as_deref().ok_or("This release has no Organimizer setup.exe.")?;
            let want = digest_for(&sums, name)
                .ok_or_else(|| format!("SHA256SUMS does not list {name}. The installer was not run."))?;
            let bytes = download_url(url)?;
            verify_sha256(&bytes, want)?;
            let dir = std::env::temp_dir().join("Organimizer-update");
            std::fs::create_dir_all(&dir).map_err(|e| format!("Cannot create a temp folder: {e}"))?;
            let setup = dir.join(name);
            std::fs::write(&setup, &bytes).map_err(|e| format!("Cannot write the installer: {e}"))?;
            let all_users = is_all_users_install(exe_dir);
            start_silent_setup(&setup, exe_dir, all_users)?;
            Ok(ApplyResult::StartedSetup)
        }
        InstallKind::Portable => {
            let name = rel.zip_name.as_deref().ok_or("This release has no Organimizer portable zip.")?;
            let url = rel.zip_url.as_deref().ok_or("This release has no Organimizer portable zip.")?;
            let want = digest_for(&sums, name)
                .ok_or_else(|| format!("SHA256SUMS does not list {name}. The zip was not used."))?;
            let bytes = download_url(url)?;
            verify_sha256(&bytes, want)?;
            // If the sums also list the exe, check the copy inside the zip.
            if let Some(exe_want) = digest_for(&sums, EXE_NAME).or_else(|| {
                sums.iter().find(|(k, _)| k.replace('\\', "/").ends_with("/Organimizer.exe")).map(|(_, v)| v.as_str())
            }) {
                if let Ok(exe_bytes) = exe_bytes_from_zip(&bytes) {
                    verify_sha256(&exe_bytes, exe_want)?;
                }
            }
            let new_exe = apply_portable_zip(&bytes, exe_dir)?;
            restart_exe(&new_exe)?;
            Ok(ApplyResult::ReplacedPortable { new_exe })
        }
    }
}

fn exe_bytes_from_zip(zip_bytes: &[u8]) -> Result<Vec<u8>, String> {
    let mut archive =
        zip::ZipArchive::new(std::io::Cursor::new(zip_bytes)).map_err(|e| format!("The zip could not be read: {e}"))?;
    for i in 0..archive.len() {
        let mut f = archive.by_index(i).map_err(|e| format!("The zip could not be read: {e}"))?;
        let n = f.name().replace('\\', "/");
        if n.rsplit('/').next() == Some(EXE_NAME) {
            let mut buf = Vec::new();
            std::io::copy(&mut f, &mut buf).map_err(|e| format!("The zip could not be read: {e}"))?;
            return Ok(buf);
        }
    }
    Err("The zip does not contain Organimizer.exe.".into())
}

#[derive(Debug, Clone, PartialEq, Eq)]
pub enum ApplyResult {
    StartedSetup,
    ReplacedPortable { new_exe: PathBuf },
}

// ---------------------------------------------------------------------------
// Tests
// ---------------------------------------------------------------------------

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn parse_semver_tags() {
        assert_eq!(parse_tag("v3.0.9"), Some(Version::new(3, 0, 9)));
        assert_eq!(parse_tag("3.0.9"), Some(Version::new(3, 0, 9)));
        assert_eq!(parse_tag("V2.0.5"), Some(Version::new(2, 0, 5)));
        assert_eq!(parse_tag("v3.0.9-rc1"), None);
        assert_eq!(parse_tag("latest"), None);
        assert_eq!(parse_tag(""), None);
        assert_eq!(parse_tag("v3.0"), None);
        assert_eq!(parse_tag("3.0.9.1"), None);
    }

    #[test]
    fn older_or_same_tag_is_never_a_downgrade() {
        let cur = Version::new(3, 0, 9);
        assert!(!is_newer(Version::new(2, 0, 5), cur));
        assert!(!is_newer(Version::new(3, 0, 9), cur));
        assert!(is_newer(Version::new(3, 0, 10), cur));
        assert!(is_newer(Version::new(3, 1, 0), cur));
        assert!(is_newer(Version::new(4, 0, 0), cur));
        // Numeric, not string: 3.1.10 is newer than 3.1.9 (not "10" < "9").
        assert!(is_newer(Version::new(3, 1, 10), Version::new(3, 1, 9)));
        assert!(!is_newer(Version::new(3, 1, 9), Version::new(3, 1, 10)));
        assert_eq!(parse_tag("v3.1.10"), Some(Version::new(3, 1, 10)));
        assert_eq!(parse_tag("v3.1.9"), Some(Version::new(3, 1, 9)));
        let photosorter = parse_latest_release(
            r#"{"tag_name":"v2.0.5","name":"PhotoSorter 2.0.5","draft":false,"prerelease":false,"assets":[]}"#,
        )
        .unwrap();
        assert_eq!(
            evaluate_release(photosorter, cur),
            CheckOutcome::UpToDate { current: cur, latest: Some(Version::new(2, 0, 5)) }
        );
    }

    #[test]
    fn drafts_and_prereleases_are_ignored() {
        let cur = Version::new(3, 0, 8);
        let draft =
            parse_latest_release(r#"{"tag_name":"v3.0.9","draft":true,"prerelease":false,"assets":[]}"#).unwrap();
        assert!(matches!(evaluate_release(draft, cur), CheckOutcome::UpToDate { .. }));
        let pre = parse_latest_release(r#"{"tag_name":"v3.0.9","draft":false,"prerelease":true,"assets":[]}"#).unwrap();
        assert!(matches!(evaluate_release(pre, cur), CheckOutcome::UpToDate { .. }));
    }

    #[test]
    fn parses_official_assets_and_skips_other_names() {
        let json = r#"{
            "tag_name": "v3.0.9",
            "name": "Organimizer 3.0.9",
            "body": "What's new.\n\n- updater",
            "draft": false,
            "prerelease": false,
            "assets": [
                {"name":"PhotoSorter-v2.0.5-setup.exe","browser_download_url":"https://example/old.exe"},
                {"name":"Organimizer-v3.0.9-setup.exe","browser_download_url":"https://example/setup.exe"},
                {"name":"Organimizer-v3.0.9-win64.zip","browser_download_url":"https://example/app.zip"},
                {"name":"Organimizer-v3.0.9-SHA256SUMS.txt","browser_download_url":"https://example/sums"}
            ]
        }"#;
        let r = parse_latest_release(json).unwrap();
        assert_eq!(r.version, Version::new(3, 0, 9));
        assert_eq!(r.setup_name.as_deref(), Some("Organimizer-v3.0.9-setup.exe"));
        assert_eq!(r.zip_name.as_deref(), Some("Organimizer-v3.0.9-win64.zip"));
        assert_eq!(r.sums_name.as_deref(), Some("Organimizer-v3.0.9-SHA256SUMS.txt"));
        assert!(r.has_install_assets());
        assert_eq!(r.notes_preview(), "What's new.\n\n- updater");
        let cur = Version::new(3, 0, 8);
        assert!(matches!(evaluate_release(r, cur), CheckOutcome::Available(_)));
    }

    #[test]
    fn sha256sums_parse_and_verify() {
        let data = b"hello Organimizer";
        let hex = sha256_hex(data);
        assert_eq!(hex.len(), 64);
        verify_sha256(data, &hex).unwrap();
        verify_sha256(data, &hex.to_uppercase()).unwrap();
        assert!(verify_sha256(data, "0".repeat(64).as_str()).is_err());
        let text = format!(
            "{hex}  Organimizer-v3.0.9-win64.zip\n\
             {hex}  Organimizer-v3.0.9-setup.exe\n\
             {hex}  v3.0.9/Organimizer.exe\n\
             # comment\n\
             not-a-line\n"
        );
        let map = parse_sha256sums(&text);
        assert_eq!(digest_for(&map, "Organimizer-v3.0.9-setup.exe"), Some(hex.as_str()));
        assert_eq!(digest_for(&map, "Organimizer.exe"), Some(hex.as_str()));
        assert_eq!(digest_for(&map, r"v3.0.9\Organimizer.exe"), Some(hex.as_str()));
        assert!(digest_for(&map, "missing.bin").is_none());
    }

    #[test]
    fn auto_check_at_most_once_a_day() {
        assert!(should_auto_check(true, "", "2026-11-29"));
        assert!(should_auto_check(true, "2026-11-28", "2026-11-29"));
        assert!(!should_auto_check(true, "2026-11-29", "2026-11-29"));
        assert!(!should_auto_check(false, "", "2026-11-29"));
        assert!(!should_auto_check(false, "2026-11-28", "2026-11-29"));
    }

    #[test]
    fn install_kind_uses_markers() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path();
        assert_eq!(install_kind(p), InstallKind::Portable);
        std::fs::write(p.join(INSTALLED_MARKER), b"x").unwrap();
        assert_eq!(install_kind(p), InstallKind::Installed);
        std::fs::write(p.join(PORTABLE_MARKER), b"x").unwrap();
        assert_eq!(install_kind(p), InstallKind::Portable);
        assert!(is_all_users_install(Path::new(r"C:\Program Files\Organimizer")));
        assert!(is_all_users_install(Path::new(r"C:\Program Files (x86)\Organimizer")));
        assert!(!is_all_users_install(Path::new(r"C:\Users\sam\AppData\Local\Programs\Organimizer")));
    }

    #[test]
    fn setup_args_put_dir_last_and_unquoted() {
        let args = setup_args(Path::new(r"C:\Program Files\Organimizer"), true);
        assert_eq!(
            args,
            vec!["/ALLUSERS".to_string(), "/S".to_string(), r"/D=C:\Program Files\Organimizer".to_string()]
        );
        let args = setup_args(Path::new(r"C:\Users\sam\AppData\Local\Programs\Organimizer\"), false);
        assert_eq!(args.last().unwrap(), r"/D=C:\Users\sam\AppData\Local\Programs\Organimizer");
        assert_eq!(args, vec!["/S".to_string(), r"/D=C:\Users\sam\AppData\Local\Programs\Organimizer".to_string()]);
    }

    #[test]
    fn portable_zip_swaps_exe_keeps_ini_and_verifies() {
        let d = tempfile::tempdir().unwrap();
        let dest = d.path();
        std::fs::write(dest.join(EXE_NAME), b"OLD-EXE").unwrap();
        std::fs::write(dest.join("Organimizer.ini"), b"check_for_updates = false").unwrap();
        std::fs::create_dir_all(dest.join("docs")).unwrap();
        std::fs::write(dest.join("docs/old.html"), b"stale").unwrap();
        std::fs::write(dest.join("my-photos.txt"), b"keep me").unwrap();

        let new_exe = b"NEW-EXE-BYTES";
        let exe_hex = sha256_hex(new_exe);
        let mut zip_buf = Vec::new();
        {
            let mut z = zip::ZipWriter::new(std::io::Cursor::new(&mut zip_buf));
            let opts = zip::write::SimpleFileOptions::default().compression_method(zip::CompressionMethod::Deflated);
            z.start_file("Organimizer.exe", opts).unwrap();
            use std::io::Write;
            z.write_all(new_exe).unwrap();
            z.start_file("docs/index.html", opts).unwrap();
            z.write_all(b"<html>guide</html>").unwrap();
            z.start_file("README.txt", opts).unwrap();
            z.write_all(b"readme").unwrap();
            z.start_file("Organimizer.ini", opts).unwrap();
            z.write_all(b"should-not-overwrite").unwrap();
            z.finish().unwrap();
        }
        let zip_hex = sha256_hex(&zip_buf);
        verify_sha256(&zip_buf, &zip_hex).unwrap();
        verify_sha256(new_exe, &exe_hex).unwrap();

        let path = apply_portable_zip(&zip_buf, dest).unwrap();
        assert_eq!(path, dest.join(EXE_NAME));
        assert_eq!(std::fs::read(dest.join(EXE_NAME)).unwrap(), b"NEW-EXE-BYTES");
        assert_eq!(std::fs::read(dest.join(OLD_EXE_NAME)).unwrap(), b"OLD-EXE");
        assert_eq!(std::fs::read(dest.join("Organimizer.ini")).unwrap(), b"check_for_updates = false");
        assert_eq!(std::fs::read(dest.join("docs/index.html")).unwrap(), b"<html>guide</html>");
        assert_eq!(std::fs::read(dest.join("my-photos.txt")).unwrap(), b"keep me");
        assert!(cleanup_previous_exe(dest));
        assert!(!dest.join(OLD_EXE_NAME).exists());
        assert!(!cleanup_previous_exe(dest));
    }

    #[test]
    fn current_version_parses() {
        let v = Version::current().expect("CARGO_PKG_VERSION is semver");
        assert_eq!(v, parse_tag(about::VERSION).unwrap());
    }
}

//! Opening the user guide / folders with the default Windows app, safely.
//!
//! Only paths Organimizer builds itself are opened: the offline user guide
//! (`docs\\index.html` next to the exe, or a specific page under `docs\\`),
//! an older `HELP.md` / `README.txt` if that guide is missing, the exe's
//! folder, or the folder that holds an undo log. On Windows the path goes to
//! `ShellExecuteW(…, "open", path, NULL, …)`, which opens it with the
//! registered default app (the browser for `.html`, Notepad for `.txt`,
//! Explorer for folders) - no `cmd /c start`, no command string, no
//! parameters - and only after checking it is an existing absolute file /
//! folder. Fallback for `.md` / `.txt`: `notepad.exe <file>`; for folders:
//! `explorer.exe <folder>`.
//!
//! [`open_known_url`] opens one of the fixed addresses in [`KNOWN_URLS`]
//! (TMDB pages and the online user guide on GitHub; never a URL from a file
//! or the network) in the default browser.
//!
//! [`monitor_work_areas`] lists the monitors (read-only) so a remembered
//! window position can be checked before the window is created.

use std::io;
use std::path::{Path, PathBuf};
use std::process::Command;

pub const README_NAME: &str = "README.txt";
/// Older help file, still opened when an old zip has no `docs\\index.html`.
pub const HELP_NAME: &str = "HELP.md";
/// Folder next to the exe that holds the offline user guide.
pub const GUIDE_DIR: &str = "docs";
/// Offline user guide (Help › User Guide / F1) when it shipped with the app.
pub const GUIDE_INDEX: &str = "index.html";
/// Online user guide, used when the offline copy is not next to the exe.
pub const USER_GUIDE_URL: &str = "https://github.com/primecrew/Organimizer/blob/v3-organimizer/docs/guide/README.md";

fn regular_file(p: PathBuf) -> Result<PathBuf, PathBuf> {
    match std::fs::symlink_metadata(&p) {
        Ok(m) if m.is_file() => Ok(p),
        _ => Err(p),
    }
}

/// Path of the offline user guide (`<exe_dir>\\docs\\index.html`).
pub fn guide_index_path(exe_dir: &Path) -> PathBuf {
    exe_dir.join(GUIDE_DIR).join(GUIDE_INDEX)
}

/// Path of one offline guide page (`<exe_dir>\\docs\\<page>.html`).
pub fn guide_page_path(exe_dir: &Path, page: &str) -> PathBuf {
    exe_dir.join(GUIDE_DIR).join(format!("{page}.html"))
}

/// What Help › User Guide (F1) opens: `docs\\index.html` next to the exe
/// when it is there, otherwise an older `HELP.md` or `README.txt`.
/// `Err(docs\\index.html path)` when none of those exist as a regular file.
pub fn find_help(exe_dir: &Path) -> Result<PathBuf, PathBuf> {
    let index = guide_index_path(exe_dir);
    regular_file(index.clone())
        .or_else(|_| regular_file(exe_dir.join(HELP_NAME)))
        .or_else(|_| find_readme(exe_dir).map_err(|_| index))
}

/// One page of the guide (for example `movies-and-tv` or `lookup`): the
/// offline `docs\\<page>.html` when it is there, otherwise [`find_help`].
pub fn find_guide_page(exe_dir: &Path, page: &str) -> Result<PathBuf, PathBuf> {
    regular_file(guide_page_path(exe_dir, page)).or_else(|_| find_help(exe_dir))
}

/// `README.txt` beside the exe if it exists as a regular file, otherwise
/// `Err(expected_path)`.
pub fn find_readme(exe_dir: &Path) -> Result<PathBuf, PathBuf> {
    regular_file(exe_dir.join(README_NAME))
}

#[cfg(windows)]
fn shell_open(path: &Path) -> bool {
    use std::os::windows::ffi::OsStrExt;
    use windows_sys::Win32::UI::Shell::ShellExecuteW;
    use windows_sys::Win32::UI::WindowsAndMessaging::SW_SHOWNORMAL;
    let wide = |s: &std::ffi::OsStr| s.encode_wide().chain(std::iter::once(0)).collect::<Vec<u16>>();
    let verb = wide(std::ffi::OsStr::new("open"));
    let file = wide(path.as_os_str());
    // SAFETY: both strings are NUL-terminated UTF-16 buffers that outlive the
    // call; null HWND / parameters / directory are allowed by the API.
    let r = unsafe {
        ShellExecuteW(
            std::ptr::null_mut(),
            verb.as_ptr(),
            file.as_ptr(),
            std::ptr::null(),
            std::ptr::null(),
            SW_SHOWNORMAL,
        )
    };
    r as usize > 32
}

#[cfg(windows)]
fn explorer() -> PathBuf {
    std::env::var_os("SystemRoot")
        .map(|r| PathBuf::from(r).join("explorer.exe"))
        .filter(|p| p.is_file())
        .unwrap_or_else(|| PathBuf::from("explorer.exe"))
}

/// Open an existing file with its default app. For `.html` that is the
/// browser. For `.md` / `.txt`, Notepad is the fallback when no app is
/// registered.
pub fn open_text_file(path: &Path) -> io::Result<()> {
    if !path.is_absolute() || !path.is_file() {
        return Err(io::Error::new(io::ErrorKind::NotFound, format!("{} not found", path.display())));
    }
    #[cfg(windows)]
    {
        if shell_open(path) {
            return Ok(());
        }
        let ext = path.extension().and_then(|e| e.to_str()).unwrap_or("").to_ascii_lowercase();
        if ext == "html" || ext == "htm" {
            return Err(io::Error::other(format!(
                "Could not open {} - open it in your browser by hand",
                path.display()
            )));
        }
        Command::new("notepad.exe").arg(path).spawn().map(|_| ())
    }
    #[cfg(not(windows))]
    {
        Command::new("xdg-open").arg(path).spawn().map(|_| ())
    }
}

/// Open an existing folder in Explorer.
pub fn open_folder(dir: &Path) -> io::Result<()> {
    if !dir.is_absolute() || !dir.is_dir() {
        return Err(io::Error::new(io::ErrorKind::NotFound, format!("{} not found", dir.display())));
    }
    #[cfg(windows)]
    {
        if shell_open(dir) {
            return Ok(());
        }
        Command::new(explorer()).arg(dir).spawn().map(|_| ())
    }
    #[cfg(not(windows))]
    {
        Command::new("xdg-open").arg(dir).spawn().map(|_| ())
    }
}

/// Reveal a file in Explorer (`explorer /select,path`). If the file is
/// missing, open its parent folder when that folder exists. `path` must be
/// absolute (Organimizer-managed locations only — the caller supplies
/// `steam-games.json` beside Organimizer.ini, for example).
pub fn reveal_file(path: &Path) -> io::Result<()> {
    if !path.is_absolute() {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, format!("{} is not an absolute path", path.display())));
    }
    #[cfg(windows)]
    {
        if path.is_file() {
            let arg = format!("/select,{}", path.display());
            return Command::new(explorer()).arg(arg).spawn().map(|_| ());
        }
        if let Some(dir) = path.parent() {
            return open_folder(dir);
        }
        Err(io::Error::new(io::ErrorKind::NotFound, format!("{} not found", path.display())))
    }
    #[cfg(not(windows))]
    {
        if let Some(dir) = path.parent()
            && dir.is_dir()
        {
            return open_folder(dir);
        }
        Err(io::Error::new(io::ErrorKind::NotFound, format!("{} not found", path.display())))
    }
}

/// Web pages Organimizer may open: TMDB and OpenSubtitles pages used by
/// Tools > Options, and the online user guide on GitHub. Anything else
/// is refused.
pub const KNOWN_URLS: &[&str] = &[
    crate::tmdb::WEBSITE,
    crate::tmdb::API_SETTINGS_URL,
    crate::tmdb::SIGNUP_URL,
    crate::opensubtitles::WEBSITE,
    crate::opensubtitles::CONSUMERS_URL,
    crate::opensubtitles::SIGNUP_URL,
    USER_GUIDE_URL,
];

/// Open one of [`KNOWN_URLS`] in the default browser.
pub fn open_known_url(url: &str) -> io::Result<()> {
    if !KNOWN_URLS.contains(&url) {
        return Err(io::Error::new(io::ErrorKind::InvalidInput, "not an allowed address"));
    }
    #[cfg(windows)]
    {
        if shell_open(Path::new(url)) {
            return Ok(());
        }
        Err(io::Error::other(format!("Could not open {url} - open it in your browser by hand")))
    }
    #[cfg(not(windows))]
    {
        Command::new("xdg-open").arg(url).spawn().map(|_| ())
    }
}

/// Work areas of all connected monitors in logical pixels (physical / the
/// monitor's DPI scale), primary first. Empty if unknown (non-Windows).
pub fn monitor_work_areas() -> Vec<crate::window_state::MonitorRect> {
    #[cfg(windows)]
    {
        use crate::window_state::MonitorRect;
        use windows_sys::Win32::Foundation::{LPARAM, RECT};
        use windows_sys::Win32::Graphics::Gdi::{EnumDisplayMonitors, GetMonitorInfoW, HDC, HMONITOR, MONITORINFO};
        use windows_sys::Win32::UI::HiDpi::{GetDpiForMonitor, MDT_EFFECTIVE_DPI};
        const MONITORINFOF_PRIMARY: u32 = 1;

        unsafe extern "system" fn cb(m: HMONITOR, _: HDC, _: *mut RECT, data: LPARAM) -> windows_sys::core::BOOL {
            // SAFETY: `data` is the &mut Vec passed to EnumDisplayMonitors
            // below, alive for the whole (synchronous) enumeration.
            let out = unsafe { &mut *(data as *mut Vec<(bool, MonitorRect)>) };
            let mut info: MONITORINFO = unsafe { std::mem::zeroed() };
            info.cbSize = std::mem::size_of::<MONITORINFO>() as u32;
            // SAFETY: valid monitor handle from the enumeration, sized struct.
            if unsafe { GetMonitorInfoW(m, &mut info) } != 0 {
                let (mut dx, mut dy) = (96u32, 96u32);
                // SAFETY: plain out-parameters.
                let ok = unsafe { GetDpiForMonitor(m, MDT_EFFECTIVE_DPI, &mut dx, &mut dy) } == 0;
                let scale = if ok && dx >= 48 { dx as f32 / 96.0 } else { 1.0 };
                let r = info.rcWork;
                out.push((
                    info.dwFlags & MONITORINFOF_PRIMARY != 0,
                    MonitorRect {
                        x: r.left as f32 / scale,
                        y: r.top as f32 / scale,
                        w: (r.right - r.left) as f32 / scale,
                        h: (r.bottom - r.top) as f32 / scale,
                    },
                ));
            }
            1
        }

        let mut list: Vec<(bool, MonitorRect)> = Vec::new();
        // SAFETY: null HDC / clip rect enumerate every monitor; the callback
        // only writes into `list`, which outlives the call.
        unsafe {
            EnumDisplayMonitors(std::ptr::null_mut(), std::ptr::null(), Some(cb), &mut list as *mut _ as LPARAM);
        }
        list.sort_by_key(|(primary, _)| !*primary);
        list.into_iter().map(|(_, r)| r).collect()
    }
    #[cfg(not(windows))]
    {
        Vec::new()
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn readme_is_found_only_next_to_exe() {
        let d = tempfile::tempdir().unwrap();
        assert_eq!(find_readme(d.path()), Err(d.path().join("README.txt")));
        std::fs::create_dir(d.path().join("README.txt")).unwrap(); // a folder is not a README
        assert!(find_readme(d.path()).is_err());
        std::fs::remove_dir(d.path().join("README.txt")).unwrap();
        std::fs::write(d.path().join("README.txt"), b"hi").unwrap();
        assert_eq!(find_readme(d.path()), Ok(d.path().join("README.txt")));
        // never opens relative or missing paths
        assert!(open_text_file(Path::new("README.txt")).is_err());
        assert!(open_text_file(&d.path().join("missing.txt")).is_err());
        assert!(open_folder(&d.path().join("nope")).is_err());
        assert!(reveal_file(Path::new("steam-games.json")).is_err());
    }

    #[test]
    fn help_prefers_the_offline_guide_then_help_md_then_readme() {
        let d = tempfile::tempdir().unwrap();
        let index = d.path().join("docs").join("index.html");
        // none of the help files: the error names the offline guide we ship
        assert_eq!(find_help(d.path()), Err(index.clone()));
        // only README.txt (e.g. an older zip): fall back to it
        std::fs::write(d.path().join("README.txt"), b"readme").unwrap();
        assert_eq!(find_help(d.path()), Ok(d.path().join("README.txt")));
        // a folder named HELP.md is ignored
        std::fs::create_dir(d.path().join("HELP.md")).unwrap();
        assert_eq!(find_help(d.path()), Ok(d.path().join("README.txt")));
        std::fs::remove_dir(d.path().join("HELP.md")).unwrap();
        // HELP.md wins over README.txt (3.0.0–3.0.7 zips)
        std::fs::write(d.path().join("HELP.md"), b"# Help").unwrap();
        assert_eq!(find_help(d.path()), Ok(d.path().join("HELP.md")));
        // docs/index.html wins over both
        std::fs::create_dir(d.path().join("docs")).unwrap();
        std::fs::write(&index, b"<html>").unwrap();
        assert_eq!(find_help(d.path()), Ok(index.clone()));
        assert_eq!(find_guide_page(d.path(), "movies-and-tv"), Ok(index.clone()));
        std::fs::write(d.path().join("docs").join("movies-and-tv.html"), b"<html>").unwrap();
        assert_eq!(find_guide_page(d.path(), "movies-and-tv"), Ok(d.path().join("docs").join("movies-and-tv.html")));
        assert!(KNOWN_URLS.contains(&USER_GUIDE_URL));
    }
}

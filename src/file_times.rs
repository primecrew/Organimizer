//! Capture and restore a file's Created, Modified and Accessed times.
//!
//! Used when **Keep original dates** is on, so a rename or a copy-across-drives
//! leaves those timestamps as they were. Folders Organimizer creates are not
//! stamped.

use std::fs::{self, FileTimes};
use std::io;
use std::path::Path;
use std::time::{Duration, SystemTime};

/// Created, modified and accessed times captured before a move or rename.
#[derive(Debug, Clone, Copy, PartialEq, Eq, Default)]
pub struct FileStamp {
    pub created: Option<SystemTime>,
    pub modified: Option<SystemTime>,
    pub accessed: Option<SystemTime>,
}

impl FileStamp {
    /// Read the three timestamps. A platform that cannot provide one of them
    /// leaves that field `None` (for example creation time on some Unix
    /// filesystems).
    pub fn capture(path: &Path) -> io::Result<Self> {
        let meta = fs::metadata(path)?;
        Ok(Self { created: meta.created().ok(), modified: meta.modified().ok(), accessed: meta.accessed().ok() })
    }

    pub fn is_empty(&self) -> bool {
        self.created.is_none() && self.modified.is_none() && self.accessed.is_none()
    }

    /// Write the captured times back. On Windows this includes Creation via
    /// [`std::os::windows::fs::FileTimesExt::set_created`] (SetFileTime). On
    /// other platforms only modified and accessed are written; birth/creation
    /// time is not settable through `std`. An empty stamp is a no-op.
    pub fn restore(&self, path: &Path) -> Result<(), String> {
        if self.is_empty() {
            return Ok(());
        }
        let file = fs::OpenOptions::new()
            .write(true)
            .open(path)
            .map_err(|e| format!("Could not restore original dates (open failed): {e}"))?;
        let mut times = FileTimes::new();
        let mut any = false;
        if let Some(m) = self.modified {
            times = times.set_modified(m);
            any = true;
        }
        if let Some(a) = self.accessed {
            times = times.set_accessed(a);
            any = true;
        }
        #[cfg(windows)]
        {
            if let Some(c) = self.created {
                use std::os::windows::fs::FileTimesExt;
                times = times.set_created(c);
                any = true;
            }
        }
        if !any {
            return Ok(());
        }
        file.set_times(times).map_err(|e| format!("Could not restore original dates: {e}"))
    }
}

/// Whether two timestamps are within `slack` (FAT last-write is 2 seconds).
pub fn times_close(a: SystemTime, b: SystemTime, slack: Duration) -> bool {
    let (later, earlier) = if a >= b { (a, b) } else { (b, a) };
    later.duration_since(earlier).map(|d| d <= slack).unwrap_or(false)
}

/// Apply known timestamps for tests. Creation is set on Windows only.
pub fn set_known(path: &Path, t: SystemTime) -> io::Result<()> {
    let file = fs::OpenOptions::new().write(true).open(path)?;
    #[cfg_attr(not(windows), allow(unused_mut))]
    let mut times = FileTimes::new().set_modified(t).set_accessed(t);
    #[cfg(windows)]
    {
        use std::os::windows::fs::FileTimesExt;
        times = times.set_created(t);
    }
    file.set_times(times)
}

#[cfg(test)]
mod tests {
    use super::*;
    use std::time::UNIX_EPOCH;

    const T: u64 = 1_709_251_200; // 2024-03-01 00:00:00 UTC
    const SLACK: Duration = Duration::from_secs(2);

    fn sample() -> SystemTime {
        UNIX_EPOCH + Duration::from_secs(T)
    }

    #[test]
    fn capture_and_restore_roundtrip() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("shot.jpg");
        fs::write(&p, b"abc").unwrap();
        let t = sample();
        set_known(&p, t).unwrap();
        let stamp = FileStamp::capture(&p).unwrap();
        assert!(stamp.modified.is_some());
        assert!(times_close(stamp.modified.unwrap(), t, SLACK));
        if let Some(a) = stamp.accessed {
            assert!(times_close(a, t, SLACK));
        }
        #[cfg(windows)]
        {
            assert!(stamp.created.is_some(), "Windows should report a creation time");
            assert!(times_close(stamp.created.unwrap(), t, SLACK));
        }
        // Change the times, then restore.
        let later = UNIX_EPOCH + Duration::from_secs(T + 86_400);
        set_known(&p, later).unwrap();
        stamp.restore(&p).unwrap();
        let back = FileStamp::capture(&p).unwrap();
        assert!(times_close(back.modified.unwrap(), t, SLACK));
        if let (Some(a), Some(want)) = (back.accessed, stamp.accessed) {
            assert!(times_close(a, want, SLACK));
        }
        #[cfg(windows)]
        {
            assert!(times_close(back.created.unwrap(), t, SLACK));
        }
    }

    #[test]
    fn restore_after_copy_matches_source() {
        // Cross-volume moves copy then delete; this is that copy step.
        let d = tempfile::tempdir().unwrap();
        let src = d.path().join("src.jpg");
        let dst = d.path().join("dst.jpg");
        fs::write(&src, b"data").unwrap();
        let t = sample();
        set_known(&src, t).unwrap();
        let stamp = FileStamp::capture(&src).unwrap();
        fs::copy(&src, &dst).unwrap();
        // The copy typically has "now" as its timestamps until we restore.
        stamp.restore(&dst).unwrap();
        let back = FileStamp::capture(&dst).unwrap();
        assert!(times_close(back.modified.unwrap(), stamp.modified.unwrap(), SLACK));
        if let (Some(a), Some(want)) = (back.accessed, stamp.accessed) {
            assert!(times_close(a, want, SLACK));
        }
        #[cfg(windows)]
        {
            assert!(times_close(back.created.unwrap(), stamp.created.unwrap(), SLACK));
        }
    }

    #[test]
    fn restore_missing_file_is_an_error_not_a_panic() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("gone.jpg");
        fs::write(&p, b"x").unwrap();
        let stamp = FileStamp::capture(&p).unwrap();
        fs::remove_file(&p).unwrap();
        let err = stamp.restore(&p).unwrap_err();
        assert!(err.contains("Could not restore original dates"), "{err}");
    }

    #[test]
    fn empty_stamp_is_a_noop() {
        let d = tempfile::tempdir().unwrap();
        let p = d.path().join("x.jpg");
        fs::write(&p, b"x").unwrap();
        FileStamp::default().restore(&p).unwrap();
    }
}

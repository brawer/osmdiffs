//! Disk usage of the filesystem that holds the workdir, for sizing the
//! production scratch volume.
//!
//! [`snapshot`] is logged with each step's start and end, next to
//! `memstats`. Step boundaries alone would miss the largest spills,
//! which happen inside a step (the external sorts in `import_osm`), so
//! [`watch`] also starts a thread that samples the usage every few
//! seconds and keeps the highest value seen.
//!
//! The numbers are for the whole filesystem, not just the workdir. In
//! production the workdir is a volume of its own, so they are the same;
//! on a development machine they include everything else on that disk.
//! Like `memstats`, this never fails: an unavailable value is `None`.

use std::path::{Path, PathBuf};
use std::sync::OnceLock;
use std::sync::atomic::{AtomicU64, Ordering};
use std::time::Duration;

/// How often the background thread samples the disk usage.
const SAMPLE_INTERVAL: Duration = Duration::from_secs(5);

static WORKDIR: OnceLock<PathBuf> = OnceLock::new();
static PEAK_USED_BYTES: AtomicU64 = AtomicU64::new(0);

/// Disk usage of the workdir's filesystem, taken by [`snapshot`].
#[derive(Debug, Clone, Copy, Default, PartialEq, Eq)]
pub struct DiskStats {
    /// Bytes in use on the filesystem.
    pub used_bytes: Option<u64>,

    /// Size of the filesystem, in bytes.
    pub total_bytes: Option<u64>,

    /// Highest `used_bytes` seen since [`watch`] was called, sampled
    /// every few seconds and at each snapshot.
    pub used_peak_bytes: Option<u64>,
}

/// Starts watching the filesystem that holds `workdir`. Later calls
/// do nothing.
pub fn watch(workdir: &Path) {
    if WORKDIR.set(workdir.to_path_buf()).is_err() {
        return;
    }
    let spawned = std::thread::Builder::new()
        .name("diskstats".to_string())
        .spawn(|| {
            loop {
                snapshot();
                std::thread::sleep(SAMPLE_INTERVAL);
            }
        });
    if let Err(e) = spawned {
        log::warn!("diskstats: could not start sampling thread: {e}");
    }
}

/// Takes a snapshot of the disk usage, and updates the peak. All
/// fields are `None` before [`watch`] was called.
pub fn snapshot() -> DiskStats {
    let Some(workdir) = WORKDIR.get() else {
        return DiskStats::default();
    };
    let Some((used, total)) = usage(workdir) else {
        return DiskStats::default();
    };
    let peak = PEAK_USED_BYTES.fetch_max(used, Ordering::Relaxed).max(used);
    DiskStats {
        used_bytes: Some(used),
        total_bytes: Some(total),
        used_peak_bytes: Some(peak),
    }
}

/// Returns (used, total) bytes of the filesystem that holds `path`.
#[cfg(unix)]
fn usage(path: &Path) -> Option<(u64, u64)> {
    use std::os::unix::ffi::OsStrExt;
    let c_path = std::ffi::CString::new(path.as_os_str().as_bytes()).ok()?;
    // SAFETY: `c_path` is a valid NUL-terminated string, and `stat` is
    // a plain struct that `statvfs` fills in on success.
    let stat = unsafe {
        let mut stat: libc::statvfs = std::mem::zeroed();
        if libc::statvfs(c_path.as_ptr(), &mut stat) != 0 {
            return None;
        }
        stat
    };
    #[allow(clippy::unnecessary_cast, clippy::useless_conversion)]
    let (blocks, free, frsize) = (
        u64::from(stat.f_blocks),
        u64::from(stat.f_bfree),
        stat.f_frsize as u64,
    );
    let total = blocks.checked_mul(frsize)?;
    let used = blocks.saturating_sub(free).checked_mul(frsize)?;
    Some((used, total))
}

#[cfg(not(unix))]
fn usage(_path: &Path) -> Option<(u64, u64)> {
    None
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn test_usage_of_temp_dir() {
        let dir = tempfile::tempdir().unwrap();
        let (used, total) = usage(dir.path()).expect("statvfs");
        assert!(total > 0);
        assert!(used <= total);
    }

    #[test]
    fn test_usage_of_missing_path() {
        assert_eq!(usage(Path::new("/no/such/path-7f3a2c")), None);
    }
}

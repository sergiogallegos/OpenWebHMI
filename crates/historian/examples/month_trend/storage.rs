//! Sample file lengths and volume availability independently of SQLite.
use std::fs;
use std::io::ErrorKind;
use std::path::Path;
use std::sync::mpsc::{self, RecvTimeoutError};
use std::thread;
use std::time::Duration;

use anyhow::{Context, Result};
use serde_json::json;

const INTERVAL: Duration = Duration::from_millis(50);

#[derive(Default)]
struct Peaks {
    samples: u64,
    database: u64,
    wal: u64,
    shared: u64,
    backup: u64,
    total: u64,
    free: Option<u64>,
}

fn length(path: &Path) -> Result<u64> {
    match fs::metadata(path) {
        Ok(metadata) => Ok(metadata.len()),
        // SQLite creates and unlinks sidecars during a measurement.
        Err(error) if error.kind() == ErrorKind::NotFound => Ok(0),
        Err(error) => Err(error.into()),
    }
}

impl Peaks {
    fn sample(&mut self, path: &Path, backup: &Path) -> Result<()> {
        let database = fs::metadata(path)?.len();
        let wal = length(&path.with_extension("sqlite-wal"))?;
        let shared = length(&path.with_extension("sqlite-shm"))?;
        let copy = length(backup)?
            + length(&backup.with_extension("sqlite-wal"))?
            + length(&backup.with_extension("sqlite-shm"))?
            + length(&backup.with_extension("sqlite-journal"))?;
        let free = fs2::available_space(path.parent().context("missing directory")?)?;
        self.samples += 1;
        self.database = self.database.max(database);
        self.wal = self.wal.max(wal);
        self.shared = self.shared.max(shared);
        self.backup = self.backup.max(copy);
        // File maxima can occur at different times. Sum within each observation.
        self.total = self.total.max(database + wal + shared + copy);
        self.free = Some(self.free.unwrap_or(free).min(free));
        Ok(())
    }
}

pub(super) fn track<T>(
    phase: &str,
    path: &Path,
    backup: &Path,
    operation: impl FnOnce() -> Result<T>,
) -> Result<T> {
    thread::scope(|scope| {
        let mut peaks = Peaks::default();
        peaks.sample(path, backup)?;
        let (stop, signal) = mpsc::channel::<()>();
        let monitor = scope.spawn(move || -> Result<Peaks> {
            loop {
                let status = signal.recv_timeout(INTERVAL);
                peaks.sample(path, backup)?;
                if status != Err(RecvTimeoutError::Timeout) {
                    return Ok(peaks);
                }
            }
        });
        let result = operation();
        drop(stop);
        let peaks = monitor
            .join()
            .map_err(|_| anyhow::anyhow!("storage monitor panicked"))??;
        println!(
            "{}",
            json!({
                "storage":phase, "samples":peaks.samples, "sample_interval_ms":INTERVAL.as_millis(),
                "peak_db_bytes":peaks.database, "peak_wal_bytes":peaks.wal,
                "peak_shm_bytes":peaks.shared, "peak_backup_bytes":peaks.backup,
                "peak_total_bytes":peaks.total, "min_free_bytes":peaks.free,
            })
        );
        result
    })
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn totals_use_concurrent_lengths_and_keep_disappearing_sidecars() {
        let directory = tempfile::tempdir().unwrap();
        let path = directory.path().join("live.sqlite");
        let backup = directory.path().join("snapshot.sqlite");
        let wal = path.with_extension("sqlite-wal");
        fs::write(&path, [0; 30]).unwrap();
        fs::write(&wal, [0; 20]).unwrap();
        let mut peaks = Peaks::default();
        peaks.sample(&path, &backup).unwrap();
        fs::remove_file(wal).unwrap();
        fs::write(path.with_extension("sqlite-shm"), [0; 3]).unwrap();
        fs::write(&backup, [0; 30]).unwrap();
        peaks.sample(&path, &backup).unwrap();
        assert_eq!(peaks.samples, 2);
        assert_eq!(peaks.wal, 20);
        assert_eq!(peaks.shared, 3);
        assert_eq!(peaks.backup, 30);
        assert_eq!(peaks.total, 63);
        assert!(peaks.free.is_some());
    }
}

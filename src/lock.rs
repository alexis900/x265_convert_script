//! Non-blocking per-file locks to avoid concurrent conversion of the same input.

use std::fs::{self, File, OpenOptions};
use std::os::unix::io::AsRawFd;
use std::path::{Path, PathBuf};

const LOCK_EX: i32 = 2;
const LOCK_NB: i32 = 4;
const LOCK_UN: i32 = 8;

unsafe extern "C" {
    fn flock(fd: i32, operation: i32) -> i32;
}

/// Held lock; releasing the file descriptor releases the flock.
pub struct FileLock {
    _file: File,
}

impl Drop for FileLock {
    fn drop(&mut self) {
        unsafe {
            flock(self._file.as_raw_fd(), LOCK_UN);
        }
    }
}

fn lock_dir() -> PathBuf {
    std::env::var_os("TMPDIR")
        .map(PathBuf::from)
        .unwrap_or_else(|| PathBuf::from("/tmp"))
        .join("x265_convert_locks")
}

fn path_hash(path: &Path) -> u64 {
    let mut hash: u64 = 0xcbf29ce484222325;
    for byte in path.as_os_str().as_encoded_bytes() {
        hash ^= u64::from(*byte);
        hash = hash.wrapping_mul(0x100000001b3);
    }
    hash
}

/// Try to lock an input file. Returns `Ok(None)` if another process holds it.
pub fn acquire(path: &Path) -> Result<Option<FileLock>, String> {
    let dir = lock_dir();
    fs::create_dir_all(&dir)
        .map_err(|error| format!("Could not create lock directory {}: {error}", dir.display()))?;
    let lock_path = dir.join(format!("{:016x}.lock", path_hash(path)));
    let file = OpenOptions::new()
        .create(true)
        .read(true)
        .write(true)
        .truncate(false)
        .open(&lock_path)
        .map_err(|error| format!("Could not open lock file {}: {error}", lock_path.display()))?;
    let result = unsafe { flock(file.as_raw_fd(), LOCK_EX | LOCK_NB) };
    if result == 0 {
        Ok(Some(FileLock { _file: file }))
    } else {
        let error = std::io::Error::last_os_error();
        if error.kind() == std::io::ErrorKind::WouldBlock {
            Ok(None)
        } else {
            Err(format!(
                "Could not lock {} ({}): {error}",
                path.display(),
                lock_path.display()
            ))
        }
    }
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn blocks_second_holder_until_released() {
        let path = std::env::temp_dir().join(format!(
            "x265-lock-test-{}-{}.mkv",
            std::process::id(),
            std::time::SystemTime::now()
                .duration_since(std::time::UNIX_EPOCH)
                .unwrap()
                .as_nanos()
        ));
        let first = acquire(&path).unwrap();
        assert!(first.is_some());
        assert!(acquire(&path).unwrap().is_none());
        drop(first);
        let second = acquire(&path).unwrap();
        assert!(second.is_some());
        drop(second);
    }
}

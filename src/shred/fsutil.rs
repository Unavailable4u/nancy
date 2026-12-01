// SPDX-License-Identifier: AGPL-3.0-or-later
//! File helpers for key and payload files: private creation and best-effort secure removal.
//!
//! Nothing here can promise that bytes are gone from the physical medium. See
//! `docs/security/shredding-limits.md` for what overwriting does and does not achieve. The
//! guarantee Nancy relies on is that the **key** is destroyed; overwriting the files is
//! belt and braces for the copies of wrapped keys that a filesystem may leave behind.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;

/// Zeros written per `write` call when overwriting a file.
const OVERWRITE_CHUNK: usize = 8192;

/// Create a directory that only the owner can use (mode 0700 on Unix). Fails if it exists, so an
/// existing store is never reused by mistake.
pub(crate) fn create_private_dir(path: &Path) -> io::Result<()> {
    let mut builder = fs::DirBuilder::new();
    #[cfg(unix)]
    {
        use std::os::unix::fs::DirBuilderExt;
        builder.mode(0o700);
    }
    builder.create(path)?;
    sync_parent(path);
    Ok(())
}

/// Create a new file (mode 0600 on Unix), write `bytes` and sync it. Fails with `AlreadyExists`
/// if the file is there, so nothing is ever overwritten. A partly written file is removed.
pub(crate) fn write_new_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let mut options = OpenOptions::new();
    options.write(true).create_new(true);
    #[cfg(unix)]
    {
        use std::os::unix::fs::OpenOptionsExt;
        options.mode(0o600);
    }
    let mut file = options.open(path)?;
    if let Err(err) = file.write_all(bytes).and_then(|()| file.sync_all()) {
        drop(file);
        let _ = fs::remove_file(path);
        return Err(err);
    }
    drop(file);
    sync_parent(path);
    Ok(())
}

/// Read a whole file, refusing one longer than `max` bytes. The limit stops a hostile or
/// mistaken path (a device file, a huge file) from being read into memory.
pub(crate) fn read_limited(path: &Path, max: usize) -> io::Result<Vec<u8>> {
    let file = File::open(path)?;
    let mut raw = Vec::new();
    let limit = u64::try_from(max).unwrap_or(u64::MAX).saturating_add(1);
    file.take(limit).read_to_end(&mut raw)?;
    if raw.len() > max {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "file is larger than any file of this kind should be",
        ));
    }
    Ok(raw)
}

/// Overwrite a file with zeros, sync, then unlink it. Returns `Ok(false)` if there was no such
/// file. Overwrites in place, so on a plain filesystem the same blocks are reused; on a
/// journaling, copy-on-write or flash-translated medium old blocks may survive (see the limits
/// document), which is why destroying the key, not this, is the deletion.
pub(crate) fn secure_remove(path: &Path) -> io::Result<bool> {
    let mut file = match OpenOptions::new().write(true).open(path) {
        Ok(file) => file,
        Err(err) if err.kind() == io::ErrorKind::NotFound => return Ok(false),
        Err(err) => return Err(err),
    };
    let mut remaining = file.metadata()?.len();
    let zeros = [0u8; OVERWRITE_CHUNK];
    while remaining > 0 {
        let step =
            usize::try_from(remaining.min(OVERWRITE_CHUNK as u64)).unwrap_or(OVERWRITE_CHUNK);
        file.write_all(&zeros[..step])?;
        remaining -= step as u64;
    }
    file.sync_all()?;
    drop(file);
    fs::remove_file(path)?;
    sync_parent(path);
    Ok(true)
}

/// Make a directory entry change durable. Best effort: not every platform allows it.
pub(crate) fn sync_parent(path: &Path) {
    #[cfg(unix)]
    if let Some(parent) = path.parent() {
        let dir = if parent.as_os_str().is_empty() {
            Path::new(".")
        } else {
            parent
        };
        if let Ok(handle) = File::open(dir) {
            let _ = handle.sync_all();
        }
    }
    #[cfg(not(unix))]
    let _ = path;
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn write_new_refuses_to_overwrite_and_is_private() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f");
        write_new_private(&path, b"one").unwrap();
        let err = write_new_private(&path, b"two").unwrap_err();
        assert_eq!(err.kind(), io::ErrorKind::AlreadyExists);
        assert_eq!(fs::read(&path).unwrap(), b"one");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            let mode = fs::metadata(&path).unwrap().permissions().mode();
            assert_eq!(mode & 0o777, 0o600);
        }
    }

    #[test]
    fn secure_remove_overwrites_then_unlinks() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f");
        write_new_private(&path, &[0xAB; 20_000]).unwrap();
        // Keep a second name for the same inode to see what the overwrite left behind.
        let alias = dir.path().join("alias");
        fs::hard_link(&path, &alias).unwrap();
        assert!(secure_remove(&path).unwrap());
        assert!(!path.exists());
        let left = fs::read(&alias).unwrap();
        assert_eq!(left.len(), 20_000);
        assert!(
            left.iter().all(|&b| b == 0),
            "the old bytes were not zeroed"
        );
    }

    #[test]
    fn secure_remove_of_a_missing_file_is_not_an_error() {
        let dir = tempfile::tempdir().unwrap();
        assert!(!secure_remove(&dir.path().join("nothing")).unwrap());
    }

    #[test]
    fn read_limited_stops_at_the_limit() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f");
        write_new_private(&path, &[1u8; 11]).unwrap();
        assert_eq!(read_limited(&path, 11).unwrap().len(), 11);
        assert!(read_limited(&path, 10).is_err());
    }
}

// SPDX-License-Identifier: AGPL-3.0-or-later
//! The few file operations receipts and anchors need: bounded reads, private creation, and an
//! atomic replacement. Files are mode 0600 and directories 0700 on Unix, like the ledger's: a
//! receipt names no content, but a person's evidence hashes and a ledger's head are theirs to
//! hand out, not Nancy's to leave readable by everyone on the machine.

use std::fs::{self, File, OpenOptions};
use std::io::{self, Read, Write};
use std::path::Path;

/// Read a whole file, refusing one longer than `max` bytes, so a mistaken path (a device, a huge
/// file) is not read into memory.
pub fn read_limited(path: &Path, max: usize) -> io::Result<Vec<u8>> {
    let file = File::open(path)?;
    let limit = u64::try_from(max).unwrap_or(u64::MAX).saturating_add(1);
    let mut raw = Vec::new();
    file.take(limit).read_to_end(&mut raw)?;
    if raw.len() > max {
        return Err(io::Error::new(
            io::ErrorKind::InvalidData,
            "the file is larger than any file of this kind should be",
        ));
    }
    Ok(raw)
}

/// Create a directory (mode 0700 on Unix) unless it is already there.
pub fn ensure_private_dir(path: &Path) -> io::Result<()> {
    if path.is_dir() {
        return Ok(());
    }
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

/// Create a new file (mode 0600 on Unix), write `bytes` and sync. Fails with `AlreadyExists` if
/// the file is there, so nothing is ever overwritten. A partly written file is removed.
pub fn write_new_private(path: &Path, bytes: &[u8]) -> io::Result<()> {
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

/// Replace `path` with `bytes` in one step: write a new file beside it, then rename it over. A
/// reader sees the old content or the new, never half of either.
pub fn write_replacing(path: &Path, bytes: &[u8]) -> io::Result<()> {
    let name = path
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "no file name"))?;
    let mut temporary = std::ffi::OsString::from(".");
    temporary.push(name);
    temporary.push(format!(".tmp-{}", std::process::id()));
    let temporary = path.with_file_name(temporary);
    // A leftover from a crashed run of this same process id is ours to clear.
    let _ = fs::remove_file(&temporary);
    write_new_private(&temporary, bytes)?;
    if let Err(err) = fs::rename(&temporary, path) {
        let _ = fs::remove_file(&temporary);
        return Err(err);
    }
    sync_parent(path);
    Ok(())
}

/// Make a directory entry change durable. Best effort: not every platform allows it.
fn sync_parent(path: &Path) {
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
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }

    #[test]
    fn write_replacing_swaps_the_content_and_leaves_no_temporary_file() {
        let dir = tempfile::tempdir().unwrap();
        let path = dir.path().join("f");
        write_new_private(&path, b"one").unwrap();
        write_replacing(&path, b"two").unwrap();
        assert_eq!(fs::read(&path).unwrap(), b"two");
        let names: Vec<_> = fs::read_dir(dir.path()).unwrap().collect();
        assert_eq!(names.len(), 1, "{names:?}");
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&path).unwrap().permissions().mode() & 0o777,
                0o600
            );
        }
    }

    #[test]
    fn the_private_directory_is_created_once_and_reused() {
        let dir = tempfile::tempdir().unwrap();
        let sub = dir.path().join("anchors");
        ensure_private_dir(&sub).unwrap();
        ensure_private_dir(&sub).unwrap();
        #[cfg(unix)]
        {
            use std::os::unix::fs::PermissionsExt;
            assert_eq!(
                fs::metadata(&sub).unwrap().permissions().mode() & 0o777,
                0o700
            );
        }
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

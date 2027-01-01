//! Replace a source file atomically with a private, same-directory staging file.

use std::fs::{self, File, Metadata, OpenOptions};
use std::io::{self, Write};
use std::os::unix::fs::{MetadataExt, OpenOptionsExt};
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

static NEXT_STAGE: AtomicU64 = AtomicU64::new(0);

/// Removes the staging name unless it has already been published.
struct Staged(Option<PathBuf>);

impl Drop for Staged {
    fn drop(&mut self) {
        if let Some(path) = &self.0 {
            let _ = fs::remove_file(path);
        }
    }
}

pub(super) fn write(path: &Path, original: &Metadata, output: &[u8]) -> io::Result<()> {
    // Renaming a file only checks the directory; ask for write access to the file itself.
    OpenOptions::new().write(true).open(path)?;
    let (mut staged, mut file) = stage(path)?;
    file.write_all(output)?;
    file.set_permissions(original.permissions())?;
    file.sync_all()?;
    drop(file);

    // Refuse a replacement or edit that became visible while formatting.
    let now = fs::symlink_metadata(path)?;
    if !now.is_file() || identity(&now) != identity(original) {
        return Err(io::Error::other(
            "the file changed while it was being formatted",
        ));
    }
    fs::rename(staged.0.as_ref().expect("unpublished staging file"), path)?;
    staged.0 = None;
    Ok(())
}

fn identity(metadata: &Metadata) -> (u64, u64, i64, i64) {
    (
        metadata.dev(),
        metadata.ino(),
        metadata.ctime(),
        metadata.ctime_nsec(),
    )
}

fn stage(path: &Path) -> io::Result<(Staged, File)> {
    for _ in 0..128 {
        let id = NEXT_STAGE.fetch_add(1, Ordering::Relaxed);
        let staged = path.with_file_name(format!(".medusa-fmt-{}-{id}", std::process::id()));
        match OpenOptions::new()
            .write(true)
            .create_new(true)
            .mode(0o600)
            .open(&staged)
        {
            Ok(file) => return Ok((Staged(Some(staged)), file)),
            Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
            Err(error) => return Err(error),
        }
    }
    Err(io::Error::new(
        io::ErrorKind::AlreadyExists,
        "cannot find a free staging name",
    ))
}

//! Give each case its own scratch folder without following fixture or output symlinks.

use std::fs::{self, DirBuilder};
use std::io;
use std::os::unix::fs::DirBuilderExt;
use std::path::{Path, PathBuf};
use std::sync::atomic::{AtomicU64, Ordering};

/// Private scratch storage for the working copy and its captured I/O.
pub(crate) struct Scratch(PathBuf);

impl Scratch {
    pub fn new() -> io::Result<Self> {
        static NEXT: AtomicU64 = AtomicU64::new(0);
        let base = fs::canonicalize(std::env::temp_dir())?;
        for _ in 0..128 {
            let id = NEXT.fetch_add(1, Ordering::Relaxed);
            let folder = base.join(format!("medusa-case-{}-{id}", std::process::id()));
            match DirBuilder::new().mode(0o700).create(&folder) {
                Ok(()) => return Ok(Self(folder)),
                Err(error) if error.kind() == io::ErrorKind::AlreadyExists => continue,
                Err(error) => return Err(error),
            }
        }
        Err(io::Error::new(
            io::ErrorKind::AlreadyExists,
            "cannot find a free case directory",
        ))
    }

    pub fn path(&self) -> &Path {
        &self.0
    }
}

impl Drop for Scratch {
    fn drop(&mut self) {
        let _ = fs::remove_dir_all(&self.0);
    }
}

pub(crate) fn copy(source: &Path, dest: &Path) -> io::Result<()> {
    copy_entries(source, dest, true)
}

fn copy_entries(source: &Path, dest: &Path, top: bool) -> io::Result<()> {
    fs::create_dir(dest)?;
    for entry in fs::read_dir(source)? {
        let entry = entry?;
        let name = entry.file_name();
        if top && name == "case.toml" {
            continue;
        }
        let kind = entry.file_type()?;
        if kind.is_dir() {
            copy_entries(&entry.path(), &dest.join(name), false)?;
        } else if kind.is_file() {
            fs::copy(entry.path(), dest.join(name))?;
        } else {
            return Err(io::Error::other(format!(
                "{} is not a regular fixture",
                entry.path().display()
            )));
        }
    }
    Ok(())
}

/// Resolve a validated relative path without allowing symlinks created by a previous run.
pub(crate) fn local(work: &Path, name: &str) -> io::Result<PathBuf> {
    let mut path = work.to_path_buf();
    for part in Path::new(name).components() {
        path.push(part);
        match fs::symlink_metadata(&path) {
            Ok(metadata) if metadata.is_symlink() => {
                return Err(io::Error::other(format!(
                    "{name:?} traverses a symbolic link"
                )));
            }
            Err(error) if error.kind() != io::ErrorKind::NotFound => return Err(error),
            _ => {}
        }
    }
    Ok(path)
}

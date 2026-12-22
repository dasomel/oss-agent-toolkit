//! Bounded, non-blocking reads of files that someone else controls.

use rustix::fs::{Mode, OFlags};
use std::{
    fs,
    io::{self, Read},
    path::{Path, PathBuf},
};

pub(crate) enum ReadError {
    Missing,
    Escapes,
    NotFile,
    TooLarge,
    Io(io::Error),
}

// NONBLOCK keeps opening a FIFO from waiting for a writer.
const FILE: OFlags = OFlags::RDONLY
    .union(OFlags::NONBLOCK)
    .union(OFlags::CLOEXEC);
const DIRECTORY: OFlags = OFlags::RDONLY
    .union(OFlags::DIRECTORY)
    .union(OFlags::CLOEXEC);

/// Type and size are checked on the open handle, so they describe the bytes that are read.
fn slurp(file: fs::File, limit: u64) -> Result<Vec<u8>, ReadError> {
    if !file.metadata().map_err(ReadError::Io)?.is_file() {
        return Err(ReadError::NotFile);
    }
    let mut bytes = Vec::new();
    file.take(limit + 1)
        .read_to_end(&mut bytes)
        .map_err(ReadError::Io)?;
    if bytes.len() as u64 > limit {
        return Err(ReadError::TooLarge);
    }
    Ok(bytes)
}

pub(crate) fn read_regular(path: &Path, limit: u64) -> Result<Vec<u8>, ReadError> {
    let handle =
        rustix::fs::open(path, FILE, Mode::empty()).map_err(|e| ReadError::Io(e.into()))?;
    slurp(handle.into(), limit)
}

/// Read `relative` only if it resolves to a file inside the canonical `root`.
///
/// The resolved path is opened one component at a time without following symlinks, so a link
/// swapped in after resolution is refused. Not covered: the parents of `root` itself being
/// replaced, and hard links or mounts that place outside content inside the root.
pub(crate) fn read_beneath(root: &Path, relative: &str, limit: u64) -> Result<Vec<u8>, ReadError> {
    let canonical: PathBuf =
        fs::canonicalize(root.join(relative)).map_err(|_| ReadError::Missing)?;
    let inside = canonical
        .strip_prefix(root)
        .map_err(|_| ReadError::Escapes)?;
    let failed = |e: rustix::io::Errno| ReadError::Io(e.into());
    let mut handle = rustix::fs::open(root, DIRECTORY, Mode::empty()).map_err(failed)?;
    let mut parts = inside.components().peekable();
    while let Some(part) = parts.next() {
        let flags = if parts.peek().is_some() {
            DIRECTORY
        } else {
            FILE
        };
        handle = rustix::fs::openat(
            &handle,
            part.as_os_str(),
            flags | OFlags::NOFOLLOW,
            Mode::empty(),
        )
        .map_err(failed)?;
    }
    slurp(handle.into(), limit)
}

use crate::adapters::snapshot::replace_file;
use crate::tracker::Error;
use serde::Serialize;
use serde::de::DeserializeOwned;
use std::ffi::OsString;
use std::fs::OpenOptions;
use std::io::{self, Write};
use std::path::Path;

pub(super) fn read<T: Default + DeserializeOwned>(file: &Path, what: &str) -> Result<T, Error> {
    match std::fs::read_to_string(file) {
        Ok(text) => toml::from_str(&text).map_err(|e| Error::malformed(what, e.to_string())),
        Err(e) if e.kind() == io::ErrorKind::NotFound => Ok(T::default()),
        Err(e) => Err(Error::unreadable(what, e.to_string())),
    }
}

pub(super) fn change<S: Serialize, T>(
    file: &Path,
    what: &str,
    next: impl FnOnce() -> Result<(S, T), Error>,
) -> Result<T, Error> {
    let unwritten = |e: io::Error| Error::Refused(format!("cannot write {what}: {e}"));
    locked(file, || {
        let (next, out) = next()?;
        let text = toml::to_string(&next).map_err(|e| Error::malformed(what, e.to_string()))?;
        replace_file(file, |f| f.write_all(text.as_bytes())).map_err(unwritten)?;
        Ok(out)
    })
    .map_err(unwritten)?
}

fn locked<T>(file: &Path, change: impl FnOnce() -> T) -> io::Result<T> {
    let name = file
        .file_name()
        .ok_or_else(|| io::Error::new(io::ErrorKind::InvalidInput, "not a file name"))?;
    if let Some(dir) = file.parent() {
        std::fs::create_dir_all(dir)?;
    }
    let mut beside = OsString::from(name);
    beside.push(".lock");
    let lock = OpenOptions::new()
        .create(true)
        .truncate(false)
        .write(true)
        .open(file.with_file_name(beside))?;
    match lock.lock() {
        Err(e) if !no_locks_here(&e) => return Err(e),
        _ => {}
    }
    Ok(change())
}

// ENOLCK, which NFS with no lock service answers (flock(2)) and std gives no `ErrorKind`.
#[cfg(target_os = "linux")]
const NO_LOCKS: Option<i32> = Some(37);
#[cfg(target_os = "macos")]
const NO_LOCKS: Option<i32> = Some(77);
#[cfg(not(any(target_os = "linux", target_os = "macos")))]
const NO_LOCKS: Option<i32> = None;

fn no_locks_here(e: &io::Error) -> bool {
    e.kind() == io::ErrorKind::Unsupported || NO_LOCKS.is_some() && e.raw_os_error() == NO_LOCKS
}

#[cfg(test)]
mod tests {
    use super::*;

    #[test]
    fn a_file_system_that_keeps_no_locks_is_told_from_a_lock_that_failed() {
        assert!(no_locks_here(&io::ErrorKind::Unsupported.into()));
        assert!(!no_locks_here(&io::ErrorKind::PermissionDenied.into()));
        #[cfg(any(target_os = "linux", target_os = "macos"))]
        {
            let enolck = if cfg!(target_os = "macos") { 77 } else { 37 };
            assert!(no_locks_here(&io::Error::from_raw_os_error(enolck)));
            assert!(!no_locks_here(&io::Error::from_raw_os_error(5)));
        }
    }
}

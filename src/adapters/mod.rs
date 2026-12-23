//! What sits outside the core: the trackers behind the port and the files gltree reads.

pub mod config;
pub mod gitlab;
mod lock;
pub mod repos;
pub mod settings;
pub mod snapshot;

#[cfg(test)]
mod scratch;
#[cfg(test)]
use scratch::scratch;

#[cfg(test)]
mod tests {
    use super::scratch;

    #[test]
    fn a_scratch_folder_goes_when_its_value_is_dropped() {
        let dir = scratch("scratch", "dropped");
        let path = dir.to_path_buf();
        std::fs::write(path.join("inside"), "x").unwrap();
        drop(dir);
        assert!(!path.exists(), "{} is left", path.display());
    }

    #[test]
    fn a_scratch_folder_stays_when_its_test_panics() {
        let mut path = std::path::PathBuf::new();
        let ended = std::panic::catch_unwind(std::panic::AssertUnwindSafe(|| {
            let dir = scratch("scratch", "panicked");
            path = dir.to_path_buf();
            std::fs::write(path.join("inside"), "x").unwrap();
            panic!("a failing test");
        }));
        assert!(ended.is_err());
        assert!(path.join("inside").is_file(), "{} is gone", path.display());
        std::fs::remove_dir_all(&path).unwrap();
    }
}
